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
use std::collections::BTreeSet;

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

/// The ranges a block or a page can cover: rolling ones that end now, and
/// calendar ones from the start of today, this month, quarter or year.
pub const RANGES: [&str; 9] = ["today", "7d", "30d", "90d", "12m", "mtd", "qtd", "ytd", "all"];
/// What a page's range control offers when the page does not say.
pub const PAGE_RANGES: [&str; 5] = ["7d", "30d", "90d", "12m", "all"];
pub const FORMATS: [&str; 3] = ["number", "money", "percent"];
pub const TONES: [&str; 4] = ["info", "success", "warning", "danger"];
pub const CHARTS: [&str; 4] = ["bar", "line", "area", "share"];
pub const VIEWS: [&str; 3] = ["list", "create", "record"];
const DATES: &[&str] = &["date", "datetime"];
/// The kinds of field a table filters by.
const FILTERED: &[&str] = &["enum", "boolean", "belongs_to", "date", "datetime", "text", "email", "integer", "decimal", "money", "tags"];
/// The kinds of field that hold a number.
pub const NUMERIC: &[&str] = &["integer", "decimal", "money"];
/// The kinds of field a table groups its rows by.
pub const GROUPED: &[&str] = &["enum", "boolean", "belongs_to"];
/// How often a table can read its rows again.
pub const POLLS: [&str; 4] = ["10s", "30s", "1m", "5m"];
/// How a table's column can show its value, and the kinds of field each takes. None: any.
pub const SHOWN_AS: [(&str, &[&str]); 16] = [
    ("text", &[]),
    ("badge", &["enum", "boolean", "text"]),
    ("icon", &["boolean"]),
    ("number", &["integer", "decimal", "money"]),
    ("money", &["integer", "decimal", "money"]),
    ("percent", &["integer", "decimal"]),
    ("progress", &["integer", "decimal"]),
    ("date", &["date", "datetime"]),
    ("datetime", &["datetime"]),
    ("since", &["date", "datetime"]),
    ("email", &["email", "text"]),
    ("url", &["text"]),
    ("image", &["text", "image"]),
    ("file", &["file", "image"]),
    ("tags", &["tags"]),
    ("pairs", &["keyvalue"]),
];
/// What a column can sum up, over every record that matches.
pub const SUMMARIES: [&str; 5] = ["sum", "avg", "min", "max", "count"];
/// What a column object can say.
pub const COLUMN_KEYS: [&str; 13] = ["field", "label", "as", "description", "limit", "wrap", "copyable", "hidden", "toggleable", "align", "summary", "sortable", "editable"];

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
        // The new kinds are asked for with a control of their own.
        "richtext" => "richtext",
        "tags" => "tags",
        "keyvalue" => "keyvalue",
        "file" => "file",
        "image" => "image",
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
            let own = f["widget"].as_str().map(str::to_string);
            f["widget"] = json!(chosen.map(str::to_string).or(own).unwrap_or_else(|| widget_for(&kind, values).to_string()));
            f
        })
        .collect()
}
const ENUMS: &[&str] = &["enum"];

const WHERE: Prop = p("where", "where", said!("Only the records that meet these conditions, written as a step's `where`. `$record` is the record of a record's page."));
const MODEL: Prop = p("model", "model", said!("The model whose records it reads. On a model's own pages, that model."));
const MEASURE: Prop = p("measure", "measure", said!("count, or sum, avg, min or max of a number field: `sum:total`.")).or("count");
const RANGE: Prop = p("range", "choice", said!("The dates it covers, by the date field: the last 7, 30 or 90 days or 12 months, `today`, this month (`mtd`), quarter (`qtd`) or year (`ytd`), or `all`. `page`: the range the page's control is set to.")).of(&["page", "today", "7d", "30d", "90d", "12m", "mtd", "qtd", "ytd", "all"]);
const OWN_RANGES: Prop = p("ranges", "ranges", said!("Ranges the user can switch it to, from a menu on the block: `[\"7d\", \"30d\", \"90d\"]`. It starts at `range`, or the first of them. Not with `\"range\": \"page\"`."));
const POLL: Prop = p("poll", "choice", said!("Read it again every so often, while the page is in view.")).of(&POLLS);
const DATE: Prop = p("date", "field", said!("The date field the range is over.")).kinds(DATES).or("created_at");
const FORMAT: Prop = p("format", "choice", said!("How the number is written. Money when the measure is of a money field.")).of(&FORMATS);
const SORT: Prop = p("sort", "sort", said!("The order, by field; a minus sign sorts downwards: `-created_at`.")).or("-created_at");
const LINK: Prop = p("link", "boolean", said!("Each record links to its page, when it has one and the user may see it.")).or("true");
const WIDGET_PROP: Prop = p("widgets", "widgets", said!("How a field is asked for, by name: `{\"status\": \"radio\"}`. combobox, select, radio, toggle, switch, checkbox, textarea. A switch for yes or no, a toggle for up to three values, radio buttons for up to six, and a combobox otherwise, by default."));
const TITLE: Prop = p("title", "text", said!("A heading above it."));
const ICON: Prop = p("icon", "icon", said!("An icon beside its title: lucide's, by name (`Receipt`), or one of the app's own."));

pub const CATALOG: &[Component] = &[
    // Layout.
    Component {
        name: "header",
        group: "layout",
        server: false,
        about: said!("The page's title, what it is for, and its buttons. `{field}` in the title reads the record on a record's page."),
        views: &[],
        props: &[
            p("title", "template", said!("The title. The page's title when it is left out.")),
            p("description", "template", said!("A line under the title.")),
            p("buttons", "buttons", said!("`create`, `delete`, an endpoint by name (`pay`, or `Order.pay` for another model's), or a link: `{\"label\": \"Help\", \"to\": \"/help\"}`. A button the user may not use is not shown.")),
        ],
    },
    Component {
        name: "text",
        group: "layout",
        server: false,
        about: said!("Paragraphs of text. A blank line starts a new one; `{field}` reads the record on a record's page."),
        views: &[],
        props: &[p("body", "template", said!("The text.")).req()],
    },
    Component {
        name: "callout",
        group: "layout",
        server: false,
        about: said!("A note set apart from the page, with an icon for its tone."),
        views: &[],
        props: &[p("tone", "choice", said!("What kind of note it is.")).of(&TONES).or("info"), p("title", "text", said!("What it says, in a line.")).req(), p("icon", "icon", said!("An icon in place of its tone's.")), p("body", "template", said!("More, under it."))],
    },
    Component {
        name: "grid",
        group: "layout",
        server: false,
        about: said!("Blocks side by side, in columns that stack on a narrow screen."),
        views: &[],
        props: &[p("columns", "number", said!("How many columns: 1 to 4.")).or("2"), p("blocks", "blocks", said!("What is in it.")).req()],
    },
    Component {
        name: "section",
        group: "layout",
        server: false,
        about: said!("Blocks under a heading of their own, set apart by space."),
        views: &[],
        props: &[p("title", "text", said!("The heading.")).req(), ICON, p("description", "text", said!("A line under the heading.")), p("blocks", "blocks", said!("What is in it.")).req()],
    },
    Component {
        name: "tabs",
        group: "layout",
        server: false,
        about: said!("Blocks on tabs, one tab shown at a time."),
        views: &[],
        props: &[p("tabs", "tabs", said!("The tabs: `[{\"label\": \"Open\", \"blocks\": […]}]`.")).req()],
    },
    Component { name: "divider", group: "layout", server: false, about: said!("A hairline between what is above and below."), views: &[], props: &[] },
    // Your own.
    Component {
        name: "custom",
        group: "custom",
        server: false,
        about: said!("A React component of your own, in resources/js/components/custom/. Highlevel writes it once as a stub, and the page draws it with `props`; it reads the page's record and range with `usePageState()`."),
        views: &[],
        props: &[
            p("component", "component", said!("Its name, which is its file's: `RevenueMap` is resources/js/components/custom/RevenueMap.tsx.")).req(),
            p("props", "props", said!("What it is given, as JSON: `{\"region\": \"emea\"}`.")),
        ],
    },
    // Data: these read records.
    Component {
        name: "stat",
        group: "data",
        server: true,
        about: said!("One number: how many records there are, or a sum or an average of a field. With `compare`, the change from the range before; with `trend`, a sparkline of it."),
        views: &[],
        props: &[
            p("label", "text", said!("What the number is, in a few words.")).req(),
            ICON,
            MODEL,
            MEASURE,
            WHERE,
            RANGE.or("all"),
            DATE,
            FORMAT,
            p("compare", "boolean", said!("Show the change from the range before this one. Needs a range.")).or("false"),
            p("trend", "boolean", said!("Draw how it went over the range, as a sparkline.")).or("false"),
            p("up", "choice", said!("Whether a rise is good news, for the colour of the change.")).of(&["good", "bad"]).or("good"),
            OWN_RANGES,
            POLL,
        ],
    },
    Component {
        name: "chart",
        group: "data",
        server: true,
        about: said!("Records counted or summed by date or by a field: bars, a line, an area, or one bar split into its shares."),
        views: &[],
        props: &[
            TITLE.req(),
            ICON,
            MODEL,
            p("kind", "choice", said!("How it is drawn. `share`: one bar split into parts, for a whole of six parts or fewer.")).of(&CHARTS).or("bar"),
            p("x", "field", said!("What it is broken down by: a date field, by day, week or month; or an enum, a yes/no or a relation.")).req(),
            MEASURE,
            p("series", "field", said!("Split each bar or point by an enum or a yes/no field, one colour each. Only with a date `x`.")).kinds(&["enum", "boolean"]),
            WHERE,
            RANGE,
            OWN_RANGES,
            FORMAT,
            POLL,
        ],
    },
    Component {
        name: "table",
        group: "data",
        server: true,
        about: said!("Records in rows: searched, filtered, sorted, grouped and paged on the server. Rows can be chosen and acted on, one at a time or many at once, and a yes/no or an enum can be changed in its cell."),
        views: &[],
        props: &[
            TITLE,
            ICON,
            MODEL,
            p("columns", "columns", said!("The fields it shows: a name, or an object that says how: `{\"field\": \"total\", \"summary\": \"sum\"}`. `customer.email` reaches into a relation. What the API shows when left out, a relation by what its record is called. A relation shown so links to its record's page.")),
            WHERE,
            p("views", "views", said!("Tabs above the rows, each a `where` of its own, with how many records each holds: `[{\"label\": \"Paid\", \"where\": {\"status\": \"paid\"}}]`. A tab for all of them comes first.")),
            SORT,
            p("sortable", "fields", said!("The columns a user may sort by. Every shown field of its own when left out.")),
            p("search", "search", said!("A search box: over the model's searchable fields; `false` for none; or the fields, which may reach into a relation: `[\"number\", \"customer.name\"]`.")).or("true"),
            p("filters", "fields", said!("Fields to filter by: an enum or a yes/no, with how many records have each value; a relation; a date, from and to; a number, from and to; text.")).kinds(FILTERED),
            p("group", "field", said!("Rows in groups by an enum, a yes/no or a relation, each under a heading with how many and its column summaries.")).kinds(GROUPED),
            p("groupable", "fields", said!("Fields the user may group the rows by, from the table's menu.")).kinds(GROUPED),
            p("actions", "actions", said!("What a row's menu offers: `delete`, and the model's endpoints on a record, by name. One the user may not do to a row is not there. Each the model has when left out; `false` for none.")),
            p("bulk", "actions", said!("What can be done to the rows chosen, or to every row that matches. The same as `actions` when left out; `false` for none.")),
            p("per_page", "number", said!("Rows on a page at first: 5 to 100.")).or("25"),
            p("page_sizes", "numbers", said!("The rows on a page the user may choose from: 5 to 100 each.")).or("[10, 25, 50, 100]"),
            p("poll", "choice", said!("Read the rows again every so often, while the page is in view and no rows are chosen.")).of(&POLLS),
            p("empty", "text", said!("What it says when there are no records at all.")),
            p("import", "boolean", said!("Records can be made from the rows of a CSV file: the user matches its columns to the fields, and each row is checked as the form for a new one checks it, the rows that break a rule given back. On the model's own list when left out; needs a form for a new one.")).or("on its model's list"),
            p("export", "boolean", said!("The rows can be downloaded as a CSV or an Excel file: every one that matches, or the ones chosen, with the columns the user picks. Whoever may list the records may download them.")).or("true"),
            LINK,
        ],
    },
    Component {
        name: "list",
        group: "data",
        server: true,
        about: said!("A few records, newest first: a line for each, with what else matters about it in quieter text."),
        views: &[],
        props: &[
            TITLE,
            ICON,
            MODEL,
            p("show", "field", said!("The field each line is named by. The model's first text field when left out.")),
            p("description", "field", said!("A second line.")),
            p("meta", "field", said!("A value at the end of the line, such as a total or a date.")),
            p("badge", "field", said!("An enum or a yes/no shown as a badge.")).kinds(&["enum", "boolean"]),
            WHERE,
            SORT,
            p("limit", "number", said!("How many: 1 to 50.")).or("5"),
            LINK,
            POLL,
        ],
    },
    Component {
        name: "kanban",
        group: "data",
        server: true,
        about: said!("Records in a column for each value of an enum. A user who may update a record moves it to another column, and the field is saved."),
        views: &[],
        props: &[
            TITLE,
            ICON,
            MODEL,
            p("group", "field", said!("The enum the columns are.")).kinds(ENUMS).req(),
            p("card", "fields", said!("What each card shows. The model's first text field when left out.")),
            WHERE,
            SORT,
            p("limit", "number", said!("Cards in a column at most: 1 to 100.")).or("20"),
            p("movable", "boolean", said!("Cards can be moved, when the model's update form takes the field.")).or("true"),
            LINK,
            POLL,
        ],
    },
    Component {
        name: "timeline",
        group: "data",
        server: true,
        about: said!("Records along their dates, newest first: what happened and when."),
        views: &[],
        props: &[
            TITLE,
            ICON,
            MODEL,
            DATE,
            p("show", "field", said!("The field each entry is named by. The model's first text field when left out.")),
            p("description", "field", said!("A line under it.")),
            WHERE,
            p("limit", "number", said!("How many: 1 to 50.")).or("10"),
            LINK,
            POLL,
        ],
    },
    Component {
        name: "progress",
        group: "data",
        server: true,
        about: said!("A number against a target, as a meter."),
        views: &[],
        props: &[
            p("label", "text", said!("What is measured.")).req(),
            ICON,
            MODEL,
            MEASURE,
            p("target", "number", said!("The number it is measured against.")).req(),
            WHERE,
            RANGE.or("all"),
            OWN_RANGES,
            DATE,
            FORMAT,
            POLL,
        ],
    },
    // A record and input.
    Component {
        name: "details",
        group: "record",
        server: false,
        about: said!("The record of a record's page, as labels and values."),
        views: &["record"],
        props: &[TITLE, ICON, p("columns", "fields", said!("The fields it shows. What the API shows when left out, a relation by what its record is called. A relation shown so links to its record's page."))],
    },
    Component {
        name: "form",
        group: "record",
        server: false,
        about: said!("A form for a new record of a model, or, on a record's page, to change the record. It is sent to the model's controller, with its request's rules and its policy."),
        views: &[],
        props: &[
            TITLE,
            ICON,
            MODEL,
            p("mode", "choice", said!("`create` a record, or `update` the record of the page.")).of(&["create", "update"]),
            p("fields", "fields", said!("The fields it asks for, from the request, in this order. The model's form, in its order and sections, when left out.")),
            WIDGET_PROP,
            p("submit", "text", said!("What its button says.")),
        ],
    },
    Component {
        name: "action",
        group: "record",
        server: false,
        about: said!("An endpoint's form, open on the page instead of behind a button: what its action takes, and a button to run it."),
        views: &[],
        props: &[
            p("endpoint", "endpoint", said!("The endpoint, by name: `pay`, or `Order.pay` for another model's.")).req(),
            TITLE,
            ICON,
            p("description", "text", said!("A line under the title.")),
            WIDGET_PROP,
            p("submit", "text", said!("What its button says.")),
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
                    if p.ty == "columns" {
                        // How a column can be shown, by the kinds of field it suits.
                        prop["shown_as"] = SHOWN_AS.iter().map(|(name, kinds)| (name.to_string(), json!(kinds))).collect::<serde_json::Map<String, Value>>().into();
                        prop["summaries"] = json!(SUMMARIES);
                    }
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
    /// The ranges the control offers, when not the usual five.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ranges: Vec<String>,
    pub blocks: Vec<Value>,
}

impl PageInfo {
    pub fn is_custom(&self) -> bool {
        self.view == "custom"
    }

    /// Anyone may open it, signed in or not: it is served outside the
    /// signed-in pages, in a layout of its own.
    pub fn is_public(&self) -> bool {
        self.allow.contains(&Allow::Public)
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

/// What a table or a record's details show when they are not told: what the
/// API shows, but a relation by what its record is called, not by its id.
/// `customer.id` is shown as `customer`, which reads `customer.name`, and is
/// given back beside it, as what a download of the rows keeps; when the API
/// shows the relation otherwise (`customer.name`), its id is left out.
pub fn shown_by_default(app: &AppManifest, model: &str) -> Vec<(String, Option<String>)> {
    let shown = shown_of(app, model);
    let entity = app.entity(model);
    shown
        .iter()
        .filter_map(|path| {
            let Some(relation) = path.strip_suffix(".id") else { return Some((path.clone(), None)) };
            if !entity.and_then(|e| e.field(relation)).is_some_and(|f| f.kind == "belongs_to") {
                return Some((path.clone(), None));
            }
            let otherwise = shown.iter().any(|p| p != path && p.split('.').next() == Some(relation));
            (!otherwise).then(|| (relation.to_string(), Some(path.clone())))
        })
        .collect()
}

/// The fields a model's request for `op` takes.
pub fn request_fields<'a>(app: &'a AppManifest, model: &str, op: &str) -> Vec<&'a FieldInfo> {
    let Some(c) = controller_of(app, model) else { return Vec::new() };
    let Some(name) = c.requests.get(op) else { return Vec::new() };
    let Some(entity) = app.entity(model) else { return Vec::new() };
    let Some(request) = app.requests.iter().find(|r| r.api == c.api && &r.name == name) else { return Vec::new() };
    request.fields.iter().filter_map(|f| entity.field(f)).filter(|f| f.column.is_some()).collect()
}

/// A model's form for an operation, as its `form` entry lays it out: the
/// fields the request takes, each with what the entry says beside it (its
/// glossary term, unless the entry gives `help`), and the sections they
/// sit in. A field the request takes that the entry leaves out follows the
/// rest, so a field added to a request is never lost from the pages.
/// `only` narrows it to the fields a block names, in that order and
/// without sections; `skip` leaves out the field the page fills in itself.
pub fn form_of(app: &AppManifest, model: &str, op: &str, only: Option<&[String]>, skip: Option<&str>) -> Map<String, Value> {
    let all: Vec<&FieldInfo> = request_fields(app, model, op).into_iter().filter(|f| Some(f.name.as_str()) != skip).collect();
    let layout = app.forms.get(model);
    let list = |v: Option<&Value>| v.and_then(Value::as_array).cloned().unwrap_or_default();
    let flat = list(layout.and_then(|l| l.get("fields")));
    let sections = list(layout.and_then(|l| l.get("sections")));
    // Every field the entry names, with what it says of it, and its section.
    let mut placed: Vec<(Option<usize>, String, Option<Map<String, Value>>)> = Vec::new();
    let mut name_of = |item: &Value, section: Option<usize>| match item {
        Value::String(name) => placed.push((section, name.clone(), None)),
        Value::Object(map) => {
            if let Some(name) = map.get("field").and_then(Value::as_str) {
                placed.push((section, name.to_string(), Some(map.clone())));
            }
        }
        _ => {}
    };
    flat.iter().for_each(|item| name_of(item, None));
    for (i, s) in sections.iter().enumerate() {
        list(s.get("fields")).iter().for_each(|item| name_of(item, Some(i)));
    }
    let said = |name: &str| placed.iter().find(|(_, n, _)| n == name).and_then(|(_, _, m)| m.as_ref());
    let field = |f: &FieldInfo| -> Option<Value> {
        let mut v = form_field(f)?;
        if let Some(icons) = value_icons(app, model, &f.name) {
            v["icons"] = icons;
        }
        if let Some(term) = app.glossary.get(&format!("{model}.{}", f.name)) {
            v["help"] = json!(term);
        }
        if let Some(item) = said(&f.name) {
            for key in ["label", "help", "placeholder", "prefix", "suffix", "widget", "span"] {
                if let Some(x) = item.get(key) {
                    v[key] = x.clone();
                }
            }
            if let Some(when) = item.get("when").and_then(Value::as_object) {
                let when: Map<String, Value> = when
                    .iter()
                    .map(|(k, x)| (column_of(app, model, k), if x.is_array() { x.clone() } else { json!([x]) }))
                    .collect();
                v["when"] = Value::Object(when);
            }
        }
        Some(v)
    };
    let mut out = Map::new();
    if let Some(only) = only {
        let fields: Vec<Value> = only.iter().filter_map(|n| all.iter().find(|f| &f.name == n)).filter_map(|f| field(f)).collect();
        out.insert("fields".into(), Value::Array(fields));
        return out;
    }
    let mut fields: Vec<Value> = Vec::new();
    let mut groups: Vec<Vec<Value>> = vec![Vec::new(); sections.len()];
    for (section, name, _) in &placed {
        let Some(f) = all.iter().find(|f| &f.name == name) else { continue };
        let Some(v) = field(f) else { continue };
        if let Some(i) = section {
            groups[*i].push(v["name"].clone());
        }
        fields.push(v);
    }
    let rest: Vec<Value> = all.iter().filter(|f| !placed.iter().any(|(_, n, _)| n == &f.name)).filter_map(|f| field(f)).collect();
    let mut shown: Vec<Value> = sections
        .iter()
        .zip(groups)
        .filter(|(_, names)| !names.is_empty())
        .map(|(s, names)| {
            let mut section = Map::new();
            for key in ["title", "description", "columns", "collapsed"] {
                if let Some(x) = s.get(key) {
                    section.insert(key.into(), x.clone());
                }
            }
            section.insert("fields".into(), Value::Array(names));
            Value::Object(section)
        })
        .collect();
    if !shown.is_empty() && !rest.is_empty() {
        shown.push(json!({ "fields": rest.iter().map(|f| f["name"].clone()).collect::<Vec<_>>() }));
    }
    fields.extend(rest);
    out.insert("fields".into(), Value::Array(fields));
    if !shown.is_empty() {
        out.insert("sections".into(), Value::Array(shown));
    }
    if let Some(columns) = layout.and_then(|l| l.get("columns")).filter(|c| !c.is_null()) {
        out.insert("columns".into(), columns.clone());
    }
    if op == "create" {
        let another = layout.and_then(|l| l.get("another")).and_then(Value::as_bool).unwrap_or(true);
        out.insert("another".into(), json!(another));
    }
    out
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
    if let Some(icons) = value_icons_at(app, model, path) {
        col["icons"] = icons;
    }
    if let Some(relation) = linked(app, model, &key) {
        col["link"] = json!(relation);
    }
    col
}

/// The relation a column shows by what its record is called, when that
/// record has a page: `customer` for `customer.name`. The column links to
/// the page, where the user may open it.
pub fn linked(app: &AppManifest, model: &str, key: &str) -> Option<String> {
    let (relation, shown) = key.split_once('.')?;
    let f = app.entity(model)?.field(relation).filter(|f| f.kind == "belongs_to")?;
    let target = f.target.as_deref()?;
    let called = label_column(app, target).unwrap_or_else(|| "id".into());
    (shown == called && has_record_page(app, target)).then(|| relation.to_string())
}

// --------------------------------------------------------------- icons

/// The icons of an enum field's values, by value, where they have one: on
/// its badges, its filter, its groups and its choices in a form. None when
/// no value has one.
pub fn value_icons(app: &AppManifest, model: &str, field: &str) -> Option<Value> {
    let ui = app.ui.as_ref()?;
    let f = app.entity(model)?.field(field)?;
    let icons: Map<String, Value> = f
        .values
        .iter()
        .filter_map(|v| ui.icon(&format!("{model}.{}={v}", f.name)).map(|i| (v.clone(), json!(i.name))))
        .collect();
    (!icons.is_empty()).then_some(Value::Object(icons))
}

/// The icons of the values a shown path holds, through a relation too:
/// `customer.tier` has the values of Customer's `tier`.
fn value_icons_at(app: &AppManifest, model: &str, path: &str) -> Option<Value> {
    match path.split_once('.') {
        None => value_icons(app, model, path),
        Some((relation, rest)) => {
            let target = app.entity(model)?.field(relation)?.target.clone()?;
            value_icons_at(app, &target, rest)
        }
    }
}

/// The icon of an endpoint of a model's own, on its buttons, when it has one.
pub fn endpoint_icon(app: &AppManifest, model: &str, endpoint: &str) -> Option<String> {
    app.ui.as_ref()?.icon(&format!("{model}.{endpoint}")).map(|i| i.name.clone())
}

/// The icons a block draws, by name: its own beside its title, the one its
/// header or its empty table shows of its model or its page, its endpoints'
/// on their buttons, and its values' wherever an enum is shown or chosen.
/// The standard actions are not here: the library draws each with its own.
pub fn block_icons(b: &Value) -> BTreeSet<String> {
    /// What one thing names: its `icon`, and its values' `icons`.
    fn marks(item: &Value, out: &mut BTreeSet<String>) {
        let values = item["icons"].as_object().into_iter().flat_map(|m| m.values());
        out.extend(std::iter::once(&item["icon"]).chain(values).filter_map(Value::as_str).map(str::to_string));
    }
    let mut out = BTreeSet::new();
    // A component of the developer's own draws what it likes from its props.
    if ty(b) == "custom" {
        return out;
    }
    // A block's own icon is drawn beside its title, so one with no title
    // draws none. A header always has its title, a stat and a meter their
    // label, and a callout draws its icon in place of its tone's.
    let titled = matches!(ty(b), "header" | "callout" | "stat" | "progress") || b["title"].as_str().is_some_and(|t| !t.is_empty());
    let values = json!({ "icons": b["icons"] });
    marks(if titled { b } else { &values }, &mut out);
    // Its model's in an empty table, and its endpoint's on an action's button.
    for key in ["model_icon", "submit_icon"] {
        out.extend(b[key].as_str().map(str::to_string));
    }
    // Columns, filters, groups, buttons, actions and fields, each with its
    // own, and the fields a button or an action asks for.
    for key in ["columns", "card", "filters", "groups", "buttons", "actions", "fields"] {
        for item in b[key].as_array().into_iter().flatten() {
            marks(item, &mut out);
            for field in item["fields"].as_array().into_iter().flatten() {
                marks(field, &mut out);
            }
        }
    }
    // A list's and a timeline's lines, and a table's dialogs.
    for key in ["show", "description", "meta", "badge", "date"] {
        if b[key].is_object() {
            marks(&b[key], &mut out);
        }
    }
    for key in ["form", "edit"] {
        for field in b[key]["fields"].as_array().into_iter().flatten() {
            marks(field, &mut out);
        }
    }
    out
}

/// The icons a page draws, by name, every block's.
pub fn page_icons(page: &PageInfo) -> BTreeSet<String> {
    page.all_blocks().into_iter().flat_map(block_icons).collect()
}

fn strings(v: Option<&Value>) -> Option<Vec<String>> {
    v.and_then(Value::as_array).map(|items| items.iter().filter_map(|i| i.as_str().map(str::to_string)).collect())
}

/// Where a page is, the blocks are, and what they are about.
struct Ctx<'a> {
    app: &'a AppManifest,
    /// The page's name, which a table's settings are kept under in the browser.
    page: &'a str,
    view: &'a str,
    /// The model of a model's page.
    model: Option<&'a str>,
    title: String,
    /// The icon its header shows: its model's, on a model's page; a custom
    /// page's own.
    icon: Option<String>,
    /// Anyone may open the page: it only shows, so nothing on it acts on a record.
    public: bool,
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
    let mut button = json!({
        "key": e.name,
        "kind": "endpoint",
        "label": words(&e.name),
        "model": model,
        "endpoint": e.name,
        "on": e.on,
        "fields": with_widgets(endpoint_fields(ctx.app, &e), None),
    });
    if let Some(icon) = endpoint_icon(ctx.app, &model, &e.name) {
        button["icon"] = json!(icon);
    }
    Some(button)
}

fn number(b: &Map<String, Value>, key: &str, default: i64, min: i64, max: i64) -> i64 {
    b.get(key).and_then(Value::as_i64).unwrap_or(default).clamp(min, max)
}

fn put(out: &mut Map<String, Value>, key: &str, value: Value) {
    out.insert(key.to_string(), value);
}

/// How many seconds a block waits before it reads again: `1m` is 60. None
/// when it does not poll.
fn poll_of(b: &Map<String, Value>) -> Value {
    match b.get("poll").and_then(Value::as_str) {
        Some("10s") => json!(10),
        Some("30s") => json!(30),
        Some("1m") => json!(60),
        Some("5m") => json!(300),
        _ => Value::Null,
    }
}

/// The range a block covers, and the ones the user can switch it to: the
/// range it starts at is its own `range`, or the first of `ranges`.
fn ranges_of(out: &mut Map<String, Value>, b: &Map<String, Value>, default: &str) {
    let own = strings(b.get("ranges")).unwrap_or_default();
    let start = match b.get("range").and_then(Value::as_str) {
        Some(r) => r.to_string(),
        None => own.first().cloned().unwrap_or_else(|| default.to_string()),
    };
    put(out, "range", json!(start));
    if !own.is_empty() {
        put(out, "ranges", json!(own));
    }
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
    let paths = strings(given).unwrap_or_else(|| shown_by_default(ctx.app, model).into_iter().map(|(path, _)| path).take(limit).collect());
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
    let unseen = ctx.public && component(&kind).is_some_and(|c| c.server) && model.as_deref().is_some_and(|m| !anyone_lists(app, m));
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
            if let Some(icon) = &ctx.icon {
                put(&mut out, "icon", json!(icon));
            }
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
            ranges_of(&mut out, b, "all");
            put(&mut out, "date", b.get("date").cloned().unwrap_or_else(|| json!("created_at")));
            put(&mut out, "poll", poll_of(b));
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
            ranges_of(&mut out, b, if by_date { "30d" } else { "all" });
            put(&mut out, "poll", poll_of(b));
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
            if let Some(t) = b.get("title") {
                put(&mut out, "title", t.clone());
            }
            put(&mut out, "model", json!(model));
            let id = out["id"].as_str().unwrap_or_default().to_string();
            put(&mut out, "store", json!(format!("{}.{id}", ctx.page)));
            table(ctx, b, &model, &mut out);
            // Its model's icon, drawn while it has no records.
            if let Some(ui) = &app.ui {
                put(&mut out, "model_icon", json!(ui.model_icon(&model)));
            }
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
            put(&mut out, "poll", poll_of(b));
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
            if let Some(icons) = value_icons(app, &model, &group) {
                put(&mut out, "icons", icons);
            }
            let card = match strings(b.get("card")) {
                Some(list) => list,
                None => vec![ctx.label_field(&model)],
            };
            put(&mut out, "card", Value::Array(card.iter().map(|p| column(app, &model, p)).collect()));
            put(&mut out, "sort", b.get("sort").cloned().unwrap_or_else(|| json!("-updated_at")));
            put(&mut out, "limit", json!(number(b, "limit", 20, 1, 100)));
            let takes = request_fields(app, &model, "update").iter().any(|f| f.name == group);
            put(&mut out, "movable", json!(b.get("movable").and_then(Value::as_bool).unwrap_or(true) && takes && !ctx.public));
            put(&mut out, "link", link_of(ctx, b, &model));
            put(&mut out, "poll", poll_of(b));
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
            let only = strings(b.get("fields"));
            let mut form = form_of(app, &model, &mode, only.as_deref(), None);
            let fields = form.remove("fields").and_then(|f| f.as_array().cloned()).unwrap_or_default();
            copy(&mut out, b, &["title"]);
            put(&mut out, "model", json!(model));
            put(&mut out, "mode", json!(mode));
            put(&mut out, "fields", Value::Array(with_widgets(fields, b.get("widgets"))));
            for (key, value) in form {
                put(&mut out, &key, value);
            }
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
            // Its button carries its endpoint's icon, as the header's button for it does.
            if let Some(icon) = endpoint_icon(app, &model, &e.name) {
                put(&mut out, "submit_icon", json!(icon));
            }
        }
        _ => return None,
    }
    // The icon beside its title, when it is given one.
    if component(&kind).is_some_and(|c| c.props.iter().any(|p| p.name == "icon")) {
        copy(&mut out, b, &["icon"]);
    }
    // On a page open to anyone, a block of records a visitor may not list is left out for them.
    if unseen {
        put(&mut out, "guest", json!(false));
    }
    Some(Value::Object(out))
}

/// Whether a visitor, nobody signed in, may list a model: its policy says `public`.
pub fn anyone_lists(app: &AppManifest, model: &str) -> bool {
    app.policies.iter().find(|p| p.entity == model).and_then(|p| p.rules.get("list")).is_some_and(|rule| rule.iter().any(|allow| matches!(allow, Allow::Public)))
}

/// How a column shows a field of a kind when it does not say.
pub fn shown_as(kind: &str) -> &'static str {
    match kind {
        "enum" => "badge",
        // A tick for yes, a dash for no, each named for a screen reader.
        "boolean" => "icon",
        "money" => "money",
        "integer" | "decimal" => "number",
        "date" => "date",
        "datetime" => "datetime",
        "email" => "email",
        "image" => "image",
        "file" => "file",
        "tags" => "tags",
        "keyvalue" => "pairs",
        _ => "text",
    }
}

/// A table's column objects: `"total"` is `{"field": "total"}`.
pub fn column_objects(given: Option<&Value>) -> Option<Vec<Map<String, Value>>> {
    let list = given?.as_array()?;
    Some(
        list.iter()
            .filter_map(|c| match c {
                Value::String(f) => Some(Map::from_iter([("field".to_string(), json!(f))])),
                Value::Object(o) => Some(o.clone()),
                _ => None,
            })
            .collect(),
    )
}

/// What a table may do to its rows: `delete`, and its model's endpoints on a
/// record, each with the form it asks for.
fn row_actions(app: &AppManifest, model: &str) -> Vec<Value> {
    let Some(c) = controller_of(app, model) else { return Vec::new() };
    let mut out: Vec<Value> = c
        .endpoints
        .iter()
        .filter(|e| e.on == "record")
        .map(|e| {
            let mut a = json!({ "key": e.name, "kind": "endpoint", "label": words(&e.name), "fields": with_widgets(endpoint_fields(app, e), None) });
            if let Some(icon) = endpoint_icon(app, model, &e.name) {
                a["icon"] = json!(icon);
            }
            a
        })
        .collect();
    if has(c, "delete") {
        out.push(json!({ "key": "delete", "kind": "delete", "label": "Delete", "fields": [] }));
    }
    out
}

/// The names of what a table's `actions` or `bulk` asks for: each there is
/// when left out, none for `false`.
fn picked(given: Option<&Value>, all: &[String]) -> Vec<String> {
    match given {
        Some(Value::Bool(false)) => Vec::new(),
        Some(Value::Array(_)) => strings(given).unwrap_or_default().into_iter().filter(|k| all.contains(k)).collect(),
        _ => all.to_vec(),
    }
}

/// A label as a key: `To ship` is `to_ship`.
pub fn key_of(label: &str) -> String {
    let mut out = String::new();
    for c in snake(label).chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('_') {
            out.push('_');
        }
    }
    out.trim_end_matches('_').to_string()
}

/// A table's props, every default filled in.
fn table(ctx: &Ctx, b: &Map<String, Value>, model: &str, out: &mut Map<String, Value>) {
    let app = ctx.app;
    let entity = app.entity(model);
    let editable_fields: Vec<String> = request_fields(app, model, "update").iter().map(|f| f.name.clone()).collect();
    // A relation shown by what its record is called, where the API shows its
    // id, and the id a download keeps: `customer` and `customer.id`.
    let mut kept: Vec<(String, String)> = Vec::new();
    let specs = column_objects(b.get("columns")).unwrap_or_else(|| {
        // On a record's page, the column that points back to the record says nothing.
        let back = relation_of(ctx, b, model).map(|(field, _)| field);
        // Pairs take more room than a cell has, so a table names them to show them.
        shown_by_default(app, model)
            .into_iter()
            .filter(|(f, _)| field_kind(app, model, f).as_deref() != Some("keyvalue"))
            .filter(|(f, _)| f.split('.').next() != back.as_deref())
            .take(6)
            .map(|(f, id)| {
                if let Some(id) = id {
                    kept.push((f.clone(), id));
                }
                Map::from_iter([("field".to_string(), json!(f))])
            })
            .collect()
    });
    let sortable = strings(b.get("sortable"));
    let mut columns = Vec::new();
    // What a download has for each column, where it is not what the column shows.
    let mut downloaded: Vec<Option<Value>> = Vec::new();
    for spec in &specs {
        let Some(field) = spec.get("field").and_then(Value::as_str) else { continue };
        let download = kept.iter().find(|(f, _)| f == field).map(|(_, id)| column(app, model, id));
        let mut c = column(app, model, field);
        // So that a download of what the table shows has it.
        if let Some(id) = &download {
            c["download"] = id["key"].clone();
        }
        downloaded.push(download);
        let kind = c["kind"].as_str().unwrap_or("text").to_string();
        let own = !field.contains('.') && entity.and_then(|e| e.field(field)).is_none_or(|f| f.kind != "belongs_to");
        if let Some(label) = spec.get("label").and_then(Value::as_str) {
            c["label"] = json!(label);
        }
        c["as"] = spec.get("as").cloned().unwrap_or_else(|| json!(shown_as(&kind)));
        let sorts = spec.get("sortable").and_then(Value::as_bool).unwrap_or_else(|| match &sortable {
            Some(list) => list.iter().any(|s| s == field),
            None => true,
        });
        // Formatted text, lists, pairs and files have no order of their own.
        if sorts && own && !crate::source::FIELD_TYPES.contains(&kind.as_str()) {
            c["sort"] = json!(column_of(app, model, field));
        }
        if let Some(d) = spec.get("description").and_then(Value::as_str) {
            c["description"] = column(app, model, d)["key"].clone();
        }
        if let Some(n) = spec.get("limit").and_then(Value::as_i64) {
            c["limit"] = json!(n.clamp(1, 500));
        }
        for flag in ["wrap", "copyable", "hidden"] {
            if spec.get(flag) == Some(&json!(true)) {
                c[flag] = json!(true);
            }
        }
        if spec.get("toggleable") == Some(&json!(false)) {
            c["toggleable"] = json!(false);
        }
        let align = spec.get("align").and_then(Value::as_str).unwrap_or(if crate::pages::NUMERIC.contains(&kind.as_str()) { "right" } else { "left" });
        c["align"] = json!(align);
        if let Some(how) = spec.get("summary").and_then(Value::as_str) {
            if own {
                c["summary"] = json!(how);
            }
        }
        let editable = spec.get("editable") == Some(&json!(true)) && own && matches!(kind.as_str(), "enum" | "boolean") && editable_fields.iter().any(|f| f == field);
        if editable {
            c["editable"] = json!(true);
            c["field"] = json!(field);
        }
        columns.push(c);
    }
    put(out, "columns", Value::Array(columns.clone()));

    // A search over the model's searchable fields, or the ones given; one
    // that reaches into a relation is `customer.name`, the relation's column.
    let search: Vec<String> = match b.get("search") {
        Some(Value::Bool(false)) => Vec::new(),
        Some(Value::Array(_)) => strings(b.get("search"))
            .unwrap_or_default()
            .iter()
            .map(|path| match path.split_once('.') {
                Some((relation, rest)) => {
                    let target = entity.and_then(|e| e.field(relation)).and_then(|f| f.target.clone()).unwrap_or_default();
                    format!("{relation}.{}", column_of(app, &target, rest))
                }
                None => column_of(app, model, path),
            })
            .collect(),
        _ => entity.map(|e| e.searchable.iter().map(|f| column_of(app, model, f)).collect()).unwrap_or_default(),
    };
    put(out, "search", json!(search));

    let filters: Vec<Value> = strings(b.get("filters"))
        .unwrap_or_default()
        .iter()
        .filter_map(|name| {
            let kind = field_kind(app, model, name)?;
            let mut f = json!({ "name": name, "column": column_of(app, model, name), "label": words(name), "kind": kind });
            if let Some(field) = entity.and_then(|e| e.field(name)) {
                if !field.values.is_empty() {
                    f["values"] = json!(field.values);
                }
                if let Some(icons) = value_icons(app, model, name) {
                    f["icons"] = icons;
                }
                if let Some(t) = &field.target {
                    f["options"] = json!(t);
                }
            }
            Some(f)
        })
        .collect();
    put(out, "filters", Value::Array(filters));

    // Tabs over the rows, each with a `where` of its own, kept by the server.
    let mut views: Vec<Value> = Vec::new();
    let mut keys: Vec<String> = vec!["all".into()];
    for v in b.get("views").and_then(Value::as_array).into_iter().flatten() {
        let Some(label) = v.get("label").and_then(Value::as_str) else { continue };
        let base = match key_of(label) {
            k if k.is_empty() => format!("view_{}", views.len() + 1),
            k => k,
        };
        let mut key = base.clone();
        let mut n = 2;
        while keys.contains(&key) {
            key = format!("{base}_{n}");
            n += 1;
        }
        keys.push(key.clone());
        views.push(json!({ "key": key, "label": label, "where": v.get("where").cloned().unwrap_or_else(|| json!({})) }));
    }
    put(out, "views", Value::Array(views));
    put(out, "sort", b.get("sort").cloned().unwrap_or_else(|| json!("-created_at")));

    // Groups: by an enum, a yes/no or a relation, shown by its label.
    let mut group_names: Vec<String> = strings(b.get("groupable")).unwrap_or_default();
    let group = b.get("group").and_then(Value::as_str).map(str::to_string);
    if let Some(g) = &group {
        if !group_names.contains(g) {
            group_names.insert(0, g.clone());
        }
    }
    let groups: Vec<Value> = group_names
        .iter()
        .filter_map(|name| {
            let f = entity?.field(name)?;
            if !GROUPED.contains(&f.kind.as_str()) {
                return None;
            }
            let shown = column(app, model, name);
            let mut g = json!({ "name": name, "label": words(name), "column": column_of(app, model, name), "kind": f.kind, "key": shown["key"] });
            if !f.values.is_empty() {
                g["values"] = json!(f.values);
            }
            if let Some(icons) = value_icons(app, model, name) {
                g["icons"] = icons;
            }
            Some(g)
        })
        .collect();
    let group = group.filter(|g| groups.iter().any(|x| x["name"] == json!(g)));
    put(out, "groups", Value::Array(groups));
    put(out, "group", json!(group));

    // What can be done to a row, and to many at once.
    let available = row_actions(app, model);
    let all: Vec<String> = available.iter().filter_map(|a| a["key"].as_str().map(str::to_string)).collect();
    // A page open to anyone only shows: its rows are not acted on.
    let (row, bulk) = if ctx.public { (Vec::new(), Vec::new()) } else { (picked(b.get("actions"), &all), picked(b.get("bulk").or_else(|| b.get("actions")), &all)) };
    let mut actions: Vec<Value> = available
        .into_iter()
        .filter_map(|mut a| {
            let key = a["key"].as_str().unwrap_or_default().to_string();
            let (r, m) = (row.contains(&key), bulk.contains(&key));
            if !r && !m {
                return None;
            }
            a["row"] = json!(r);
            a["bulk"] = json!(m);
            Some(a)
        })
        .collect();
    // A column changed in its cell can be set on many rows at once.
    if b.get("bulk") != Some(&json!(false)) {
        for c in columns.iter().filter(|c| c["editable"] == json!(true)) {
            let field = c["field"].as_str().unwrap_or_default();
            let mut a = json!({ "key": format!("set:{field}"), "kind": "set", "label": format!("Set {}", c["label"].as_str().unwrap_or(field).to_lowercase()), "field": field, "of": c["kind"], "row": false, "bulk": true, "fields": [] });
            for key in ["values", "icons"] {
                if let Some(v) = c.get(key) {
                    a[key] = v.clone();
                }
            }
            actions.push(a);
        }
    }
    put(out, "actions", Value::Array(actions));

    let per_page = number(b, "per_page", 25, 5, 100);
    let mut sizes: Vec<i64> = match b.get("page_sizes").and_then(Value::as_array) {
        Some(list) => list.iter().filter_map(Value::as_i64).map(|n| n.clamp(5, 100)).collect(),
        None => vec![10, 25, 50, 100],
    };
    sizes.push(per_page);
    sizes.sort_unstable();
    sizes.dedup();
    put(out, "per_page", json!(per_page));
    put(out, "page_sizes", json!(sizes));
    put(out, "poll", poll_of(b));
    copy(out, b, &["empty"]);
    // What a download of its rows can have: each column, and the line under it.
    let export = if b.get("export") == Some(&json!(false)) {
        json!(false)
    } else {
        let mut list: Vec<Value> = Vec::new();
        for (c, kept) in columns.iter().zip(&downloaded) {
            let under = c.get("description").and_then(Value::as_str).map(|d| column(app, model, d));
            for one in std::iter::once(kept.as_ref().unwrap_or(c)).chain(under.as_ref()) {
                if !list.iter().any(|e| e["key"] == one["key"]) {
                    list.push(json!({ "key": one["key"], "label": one["label"], "kind": one["kind"] }));
                }
            }
        }
        Value::Array(list)
    };
    put(out, "export", export);
    put(out, "link", link_of(ctx, b, model));
    // A page open to anyone only shows: the way to a new record is on the signed-in pages.
    put(out, "create", json!(!ctx.public && controller_of(app, model).is_some_and(|c| has(c, "create"))));
    copy(out, b, &["where"]);

    // A table of what belongs to the page's record is managed where it is:
    // a new one is made, and one is changed, in a dialog, the record given.
    if let Some((field, column)) = relation_of(ctx, b, model) {
        put(out, "relation", json!({ "field": field, "column": column }));
        let what = words(model).to_lowercase();
        for (key, op, submit) in [("form", "create", format!("Create {what}")), ("edit", "update", "Save".to_string())] {
            if !controller_of(app, model).is_some_and(|c| has(c, op)) {
                continue;
            }
            let mut form = form_of(app, model, op, None, Some(&field));
            let fields = form.remove("fields").and_then(|f| f.as_array().cloned()).unwrap_or_default();
            form.insert("fields".into(), Value::Array(with_widgets(fields, b.get("widgets"))));
            form.insert("submit".into(), json!(submit));
            put(out, key, Value::Object(form));
        }
    }

    // Records made from the rows of a file: on the model's own list, or where
    // the table says so, when the model has a form for a new one.
    let makes = controller_of(app, model).is_some_and(|c| has(c, "create"));
    let wanted = b.get("import").and_then(Value::as_bool).unwrap_or(ctx.view == "list" && ctx.model == Some(model));
    let skip = relation_of(ctx, b, model).map(|(field, _)| field);
    let form = form_of(app, model, "create", None, skip.as_deref());
    let asked: Vec<&Value> = form.get("fields").and_then(Value::as_array).into_iter().flatten().collect();
    // A file, or pairs of names and texts, cannot be read from a cell of a CSV file.
    let unread = |f: &Value| unreadable(f["kind"].as_str().unwrap_or_default());
    let import = if wanted && makes && !asked.iter().any(|f| unread(f) && f["required"] == json!(true)) {
        let fields: Vec<Value> = asked
            .iter()
            .filter(|f| !unread(f))
            .map(|f| {
                let mut out = Map::new();
                for key in ["name", "label", "kind", "required", "values", "options"] {
                    if let Some(v) = f.get(key) {
                        out.insert(key.into(), v.clone());
                    }
                }
                Value::Object(out)
            })
            .collect();
        json!({ "fields": fields })
    } else {
        json!(false)
    };
    put(out, "import", import);
}

/// Whether a field cannot be read from a cell of a CSV file: a file, or
/// pairs of names and texts.
pub fn unreadable(kind: &str) -> bool {
    matches!(kind, "file" | "image" | "keyvalue")
}

/// The relation a table on a record's page lists, when its `where` holds
/// the records that belong to the page's record: `{"order": "$record"}`
/// gives the field and its column, `order` and `order_id`.
fn relation_of(ctx: &Ctx, b: &Map<String, Value>, model: &str) -> Option<(String, String)> {
    if ctx.view != "record" {
        return None;
    }
    let owner = ctx.model?;
    let entity = ctx.app.entity(model)?;
    b.get("where")?.as_object()?.iter().find_map(|(key, value)| {
        if value.as_str() != Some("$record") {
            return None;
        }
        let f = entity.fields.iter().find(|f| f.name == *key || f.column.as_deref() == Some(key.as_str()))?;
        (f.kind == "belongs_to" && f.target.as_deref() == Some(owner)).then(|| (f.name.clone(), f.column.clone().unwrap_or_else(|| format!("{}_id", f.name))))
    })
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

/// The record by its name alone, as the last of the breadcrumbs above its
/// page, after its list: `{number}` (`Orders / A-1001`), or `#{id}`.
pub fn record_crumb(app: &AppManifest, model: &str) -> String {
    match named_by(app, model) {
        Some(field) => format!("{{{field}}}"),
        None => "#{id}".to_string(),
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
                let rest: Vec<String> = shown_by_default(app, model).into_iter().map(|(p, _)| p).filter(|p| !in_form(p)).collect();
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
                        // Its columns are a table's own, without the one that points back to the record.
                        blocks.push(json!({ "type": "table", "id": relation, "title": words(&relation), "model": target, "where": { back: "$record" }, "search": false, "per_page": 10 }));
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

fn build_page(app: &AppManifest, name: &str, title: String, view: &str, model: Option<&str>, icon: Option<String>, public: bool, written: &[Value]) -> Vec<Value> {
    let mut ctx = Ctx { app, page: name, view, model, title, icon, public, ids: Vec::new() };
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
            // A model's list keeps the icon its page sets; its other pages show the model's.
            let icon = if view == "list" { Some(decl.and_then(|d| d.icon.clone()).unwrap_or_else(|| ui.model_icon(&c.entity))) } else { None };
            let header = icon.clone().unwrap_or_else(|| ui.model_icon(&c.entity));
            pages.push(PageInfo {
                blocks: build_page(app, &name, title.clone(), view, Some(&c.entity), Some(header), false, &blocks),
                name,
                title,
                view: view.to_string(),
                model: Some(c.entity.clone()),
                domain: c.domain.clone(),
                path: view_path(c, view),
                allow: Vec::new(),
                icon,
                nav: view == "list" && decl.and_then(|d| d.nav).unwrap_or(true),
                written,
                range: decl.and_then(|d| d.range.clone()),
                ranges: decl.and_then(|d| d.ranges.clone()).unwrap_or_default(),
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
        // Its icon heads it, the one it has in the navigation, as a model's heads the model's pages.
        let icon = d.icon.clone().unwrap_or_else(|| crate::icons::PAGE.into());
        pages.push(PageInfo {
            blocks: build_page(app, name, title.clone(), "custom", None, Some(icon.clone()), allow.contains(&Allow::Public), &d.blocks),
            name: name.clone(),
            title,
            view: "custom".into(),
            model: None,
            domain: d.domain.clone(),
            path,
            allow,
            icon: Some(icon),
            nav: d.nav.unwrap_or(true),
            written: true,
            range: d.range.clone(),
            ranges: d.ranges.clone().unwrap_or_default(),
        });
    }
    // A block that follows the page's range gives the page a range control,
    // which starts at 30 days, or the first range it offers.
    for page in &mut pages {
        if page.range.is_none() && page.all_blocks().iter().any(|b| b["range"] == json!("page")) {
            page.range = Some(page.ranges.first().cloned().filter(|_| !page.ranges.iter().any(|r| r == "30d")).unwrap_or_else(|| "30d".into()));
        }
    }
    pages
}

/// A page's URL, with the pages' prefix.
pub fn url(app: &AppManifest, page: &PageInfo) -> String {
    let prefix = app.ui.as_ref().and_then(|u| u.prefix.clone()).map(|p| format!("/{p}")).unwrap_or_default();
    format!("{prefix}/{}", page.path)
}

/// The titles of the breadcrumbs above a page, as its layout gives them:
/// `Orders`, `New order`; a record's name as a template, `{number}`.
pub fn crumbs(app: &AppManifest, page: &PageInfo) -> Vec<String> {
    let Some(model) = page.model.as_deref().filter(|_| page.view != "custom") else { return vec![page.title.clone()] };
    let mut out = Vec::new();
    if app.pages.iter().any(|p| p.model.as_deref() == Some(model) && p.view == "list") {
        out.push(words(&table_name(model)));
        if page.view == "create" {
            out.push(page.title.clone());
        }
    }
    if page.view == "record" {
        out.push(record_crumb(app, model));
    }
    out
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
                "crumbs": crumbs(app, p),
                "view": p.view,
                "model": p.model,
                "domain": p.domain,
                "url": url(app, p),
                "allow": p.allow.iter().map(Allow::text).collect::<Vec<_>>(),
                "nav": p.nav,
                "written": p.written,
                "range": p.range,
                "ranges": p.ranges,
                "blocks": p.all_blocks().len(),
                "server": p.server_blocks().iter().filter_map(|b| b["id"].as_str()).collect::<Vec<_>>(),
            })
        })
        .collect();
    Value::Array(list)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::Project;
    use std::path::Path;

    fn shop() -> (Source, AppManifest) {
        let project = Project::locate(Some(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/shop")))).unwrap();
        let (source, diags) = crate::source::load(&project.sources().unwrap());
        assert!(diags.is_empty(), "{diags:?}");
        let app = crate::app::from_source(&source).unwrap();
        (source, app)
    }

    fn block<'a>(pages: &'a [PageInfo], page: &str, id: &str) -> &'a Value {
        let page = pages.iter().find(|p| p.name == page).unwrap();
        page.all_blocks().into_iter().find(|b| b["id"] == json!(id)).unwrap()
    }

    fn keys(list: &Value) -> Vec<&str> {
        list.as_array().unwrap().iter().map(|c| c["key"].as_str().unwrap()).collect()
    }

    #[test]
    fn a_table_left_to_its_defaults_names_a_relation_and_ticks_a_yes_or_no() {
        let (source, mut app) = shop();
        // An order as `add resource` shows it: its relations by their ids, and a yes or no.
        let order = app.entities.iter_mut().find(|e| e.name == "Order").unwrap();
        let note = order.fields.iter().find(|f| f.name == "note").unwrap();
        let mut gift: FieldInfo = serde_json::from_value(serde_json::to_value(note).unwrap()).unwrap();
        (gift.name, gift.kind, gift.column) = ("gift".into(), "boolean".into(), Some("gift".into()));
        order.fields.push(gift);
        let resource = app.resources.iter_mut().find(|r| r.name == "OrderResource").unwrap();
        resource.fields = ["id", "number", "total", "customer.id", "owner.id", "gift"].map(String::from).to_vec();
        let pages = build(&source, &app);

        // On a customer's page, its orders: the owner by name, and not the customer whose page it is.
        let orders = block(&pages, "Customer.record", "orders");
        assert_eq!(keys(&orders["columns"]), ["number", "total", "owner.name", "gift"]);
        let owner = &orders["columns"][2];
        assert_eq!((owner["label"].as_str(), owner["kind"].as_str()), (Some("Owner"), Some("text")));
        assert_eq!(orders["columns"][3]["as"], json!("icon"));
        // A user has no page of its own, so the owner is not linked.
        assert_eq!(owner.get("link"), None);
        // A download keeps the id the API gives, picked at first as the column is shown.
        assert_eq!(keys(&orders["export"]), ["number", "total", "owner.id", "gift"]);
        assert_eq!(orders["export"][2]["label"], json!("Owner id"));
        assert_eq!(owner["download"], json!("owner.id"));
        assert_eq!(orders["columns"][0].get("download"), None);

        // A column that is named is shown, and downloaded, as it is named.
        let records = block(&pages, "Order.list", "records");
        assert_eq!(keys(&records["columns"]), ["number", "status", "customer.name", "total", "note", "created_at"]);
        // The customer, shown by name, links to the customer's page; no other column links anywhere.
        let links: Vec<&Value> = records["columns"].as_array().unwrap().iter().map(|c| &c["link"]).collect();
        assert_eq!(links, [&Value::Null, &Value::Null, &json!("customer"), &Value::Null, &Value::Null, &Value::Null]);
        assert_eq!(linked(&app, "Order", "customer.email"), None);
        assert_eq!(linked(&app, "Order", "customer.name"), Some("customer".to_string()));
        assert_eq!(keys(&records["export"])[..4], ["number", "customer.email", "status", "customer.name"]);

        // Where the API shows the relation otherwise, its id is left out.
        let resource = app.resources.iter_mut().find(|r| r.name == "OrderResource").unwrap();
        resource.fields = ["id", "number", "customer.id", "customer.email", "owner.id"].map(String::from).to_vec();
        let shown = shown_by_default(&app, "Order");
        assert_eq!(shown, [("number".to_string(), None), ("customer.email".into(), None), ("owner".into(), Some("owner.id".to_string()))]);
    }

    #[test]
    fn blocks_name_the_icons_they_draw() {
        let (source, app) = shop();
        let pages = build(&source, &app);
        let status = json!({"draft": "FilePen", "paid": "CircleCheck", "shipped": "Truck"});

        // A model's page heads with its model's icon, and an endpoint's button carries its own.
        let header = block(&pages, "Order.record", "header");
        assert_eq!(header["icon"], json!("Receipt"));
        let pay = header["buttons"].as_array().unwrap().iter().find(|b| b["key"] == json!("pay")).unwrap();
        assert_eq!(pay["icon"], json!("CreditCard"));
        // A value is drawn with its icon wherever it is shown or picked.
        let edit = block(&pages, "Order.record", "edit");
        let field = edit["fields"].as_array().unwrap().iter().find(|f| f["name"] == json!("status")).unwrap();
        assert_eq!(field["icons"], status);
        let records = block(&pages, "Order.list", "records");
        assert_eq!(records["columns"][1]["icons"], status);
        assert_eq!(records["filters"][0]["icons"], status);
        assert_eq!(records["model_icon"], json!("Receipt"));
        let actions = records["actions"].as_array().unwrap();
        let set = actions.iter().find(|a| a["key"] == json!("set:status")).unwrap();
        assert_eq!(set["icons"], status);
        assert_eq!(actions.iter().find(|a| a["key"] == json!("pay")).unwrap()["icon"], json!("CreditCard"));
        // So a page names the icons it draws, and not the kit's fixed ones.
        let order = pages.iter().find(|p| p.name == "Order.list").unwrap();
        let drawn: Vec<String> = page_icons(order).into_iter().collect();
        assert_eq!(drawn, ["CircleCheck", "CreditCard", "FilePen", "Plus", "Receipt", "Truck"]);
        // A custom page's header shows its own icon, the one in the navigation.
        assert_eq!(block(&pages, "Overview", "header")["icon"], json!("LayoutDashboard"));
    }

    #[test]
    fn an_action_wears_its_endpoints_icon_and_a_page_with_none_heads_with_the_default() {
        let (mut source, app) = shop();
        let overview = source.pages.iter_mut().find(|e| e.decl.name.as_deref() == Some("Overview")).unwrap();
        overview.decl.icon = None;
        overview.decl.blocks.extend([
            json!({"type": "action", "id": "ship", "endpoint": "Order.ship_paid", "icon": "Send"}),
            json!({"type": "table", "id": "untitled", "model": "Customer", "icon": "Star"}),
        ]);
        let pages = build(&source, &app);
        // The action's button carries its endpoint's icon, as the header's button for it does.
        let ship = block(&pages, "Overview", "ship");
        assert_eq!((ship["icon"].as_str(), ship["submit_icon"].as_str()), (Some("Send"), Some("Truck")));
        // With no icon of its own, a page heads with the one the navigation gives it.
        let overview = pages.iter().find(|p| p.name == "Overview").unwrap();
        assert_eq!(block(&pages, "Overview", "header")["icon"], json!(crate::icons::PAGE));
        assert_eq!(overview.icon.as_deref(), Some(crate::icons::PAGE));
        // An icon is drawn beside a title, so a block with none draws it not, and the app holds it not.
        let drawn = page_icons(overview);
        assert!(drawn.contains("Send") && drawn.contains("Truck") && drawn.contains(crate::icons::PAGE), "{drawn:?}");
        assert!(!drawn.contains("Star"), "{drawn:?}");
    }
}
