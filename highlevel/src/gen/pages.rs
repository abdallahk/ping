//! The pages' server side and their TSX.
//!
//! Every page is drawn by a controller method that hands Inertia its
//! blocks' links and forms at once, and what its blocks read as a deferred
//! prop, so the page paints before the queries are done. Every block that
//! reads records is a private method of the controller: the records it is
//! about, as an Eloquent query, given to `App\Highlevel\Blocks`. A JSON
//! endpoint answers for one block when the user searches, sorts, pages or
//! sets the range, and a board's cards are moved through another. None of it
//! is written by hand: it follows from the blocks.

use super::php::{camel, model_class, q, rule_php, HEADER};
use super::php_steps::Writer;
use super::screens::{constant, home, jsx, raw, ts_value, words, TS_HEADER};
use super::GenFile;
use crate::app::AppManifest;
use crate::logic::{self, Does};
use crate::names::{snake, table_name, url_segment};
use crate::pages::{column_of, component, controller_of, PageInfo};
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;

const WIDTH: usize = 110;

/// The library of components every page is drawn with.
pub const LIBRARY: [(&str, &str); 9] = [
    ("resources/js/components/highlevel/format.ts", include_str!("kit/react/format.ts")),
    ("resources/js/components/highlevel/fields.tsx", include_str!("kit/react/fields.tsx")),
    ("resources/js/components/highlevel/data.ts", include_str!("kit/react/data.ts")),
    ("resources/js/components/highlevel/controls.tsx", include_str!("kit/react/controls.tsx")),
    ("resources/js/components/highlevel/charts.tsx", include_str!("kit/react/charts.tsx")),
    ("resources/js/components/highlevel/records.tsx", include_str!("kit/react/records.tsx")),
    ("resources/js/components/highlevel/table.tsx", include_str!("kit/react/table.tsx")),
    ("resources/js/components/highlevel/forms.tsx", include_str!("kit/react/forms.tsx")),
    ("resources/js/components/highlevel/page.tsx", include_str!("kit/react/page.tsx")),
];

const BLOCKS_PHP: &str = include_str!("kit/php/Blocks.php");
const SHEET_PHP: &str = include_str!("kit/php/Sheet.php");
const OPTIONS_PHP: &str = include_str!("kit/php/OptionsController.php");

/// Where a page is: its controller, its routes, its methods and its file.
pub struct Place {
    /// `App\Domains\Sales\Http\Controllers\Web\OrderController`.
    pub class: String,
    /// The controller's file.
    pub file: String,
    /// What its route names start with: `highlevel.orders.index`.
    pub route: String,
    /// Its path under the prefix, as Laravel writes it: `orders/{record}`.
    pub path: String,
    /// The method that draws it: `index`, `create`, `show`.
    pub render: String,
    /// What its other methods start with: `index`, or nothing on a page of its own.
    pub stem: String,
    /// The page file under resources/js/pages, without `.tsx`.
    pub page: String,
}

impl Place {
    fn method(&self, name: &str) -> String {
        if self.stem.is_empty() {
            name.to_string()
        } else {
            camel(&format!("{}_{name}", self.stem))
        }
    }

    /// The method of a block that reads records.
    fn block(&self, id: &str) -> String {
        let name = if self.stem.is_empty() { camel(id) } else { camel(&format!("{}_{id}", self.stem)) };
        // A block named as one of the page's own methods is told apart from it.
        match id {
            "show" | "data" | "move" | "act" | "export" | "import" | "blocks" | "allowed" => format!("{name}Block"),
            _ => name,
        }
    }

    /// `OrderController`.
    pub fn short(&self) -> &str {
        self.class.rsplit('\\').next().unwrap_or(&self.class)
    }

    /// Where Wayfinder writes the controller's routes for TypeScript.
    pub fn actions_import(&self) -> String {
        format!("@/actions/{}", self.class.replace('\\', "/"))
    }
}

pub fn place(app: &AppManifest, page: &PageInfo) -> Option<Place> {
    match (&page.model, page.view.as_str()) {
        (Some(model), view) if view != "custom" => {
            let c = controller_of(app, model)?;
            let (ns, dir) = home(&c.domain);
            let render = match view {
                "list" => "index",
                "create" => "create",
                _ => "show",
            };
            let segment = url_segment(model);
            Some(Place {
                class: format!("{ns}\\Http\\Controllers\\Web\\{}", c.name),
                file: format!("{dir}/Http/Controllers/Web/{}.php", c.name),
                route: format!("highlevel.{}.{render}", table_name(model)),
                path: page.path.clone(),
                render: render.into(),
                stem: render.into(),
                page: format!("highlevel/{segment}/{render}"),
            })
        }
        _ => {
            let (ns, dir) = home(&page.domain);
            let name = format!("{}Controller", page.name);
            Some(Place {
                class: format!("{ns}\\Http\\Controllers\\Web\\Pages\\{name}"),
                file: format!("{dir}/Http/Controllers/Web/Pages/{name}.php"),
                route: format!("highlevel.pages.{}", snake(&page.name)),
                path: page.path.clone(),
                render: "show".into(),
                stem: String::new(),
                page: format!("highlevel/pages/{}", snake(&page.name).replace('_', "-")),
            })
        }
    }
}

// ------------------------------------------------------------- php text

/// A value as a PHP literal, on one line when it fits.
pub(super) fn php(v: &Value, indent: usize, used: usize) -> String {
    let one = php_inline(v);
    let big = matches!(v, Value::Array(a) if !a.is_empty()) || matches!(v, Value::Object(o) if !o.is_empty()) || matches!(v, Value::String(t) if t.starts_with(RAW));
    if used + one.len() + 2 <= WIDTH || !big {
        return one;
    }
    let pad = "    ".repeat(indent + 1);
    let end = "    ".repeat(indent);
    match v {
        Value::Array(items) => {
            let inner: String = items.iter().map(|i| format!("{pad}{},\n", php(i, indent + 1, pad.len()))).collect();
            format!("[\n{inner}{end}]")
        }
        Value::Object(map) => {
            let inner: String = map
                .iter()
                .map(|(k, v)| {
                    let k = format!("{} => ", q(k));
                    format!("{pad}{k}{},\n", php(v, indent + 1, pad.len() + k.len()))
                })
                .collect();
            format!("[\n{inner}{end}]")
        }
        // A closure too long for its line goes on at the call it makes.
        Value::String(text) if text.starts_with(RAW) => match one.find(")->") {
            Some(at) => format!("{}\n{end}    {}", &one[..at + 1], &one[at + 1..]),
            None => one,
        },
        _ => one,
    }
}

/// Code, not a value, where a value is written: a closure in a table's spec.
const RAW: char = '\u{1}';

fn code(text: String) -> Value {
    Value::String(format!("{RAW}{text}"))
}

fn php_inline(v: &Value) -> String {
    match v {
        Value::String(s) if s.starts_with(RAW) => s[RAW.len_utf8()..].to_string(),
        Value::String(s) => q(s),
        Value::Array(items) => format!("[{}]", items.iter().map(php_inline).collect::<Vec<_>>().join(", ")),
        Value::Object(map) => format!("[{}]", map.iter().map(|(k, v)| format!("{} => {}", q(k), php_inline(v))).collect::<Vec<_>>().join(", ")),
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => match n.as_f64() {
            Some(f) if f.fract() == 0.0 && f.abs() < 1e15 => format!("{}", f as i64),
            _ => n.to_string(),
        },
    }
}

/// `$query = Order::query()->…;`, one call to a line when it is long.
fn chained(start: &str, chain: &[String]) -> String {
    let line = format!("        {start}{};\n", chain.concat());
    if line.len() <= WIDTH + 1 || chain.is_empty() {
        return line;
    }
    let last = chain.len() - 1;
    let calls: String = chain.iter().enumerate().map(|(i, c)| format!("            {c}{}\n", if i == last { ";" } else { "" })).collect();
    format!("        {start}\n{calls}")
}

/// `return Order::query()->…;`, one call to a line when it is long.
fn returned(start: &str, chain: &[String]) -> String {
    let line = format!("        return {start}{};\n", chain.concat());
    if line.len() <= WIDTH + 1 || chain.is_empty() {
        return line;
    }
    let last = chain.len() - 1;
    let calls: String = chain.iter().enumerate().map(|(i, c)| format!("            {c}{}\n", if i == last { ";" } else { "" })).collect();
    format!("        return {start}\n{calls}")
}

// -------------------------------------------------------------- reading

pub(super) fn s<'v>(b: &'v Value, key: &str) -> &'v str {
    b.get(key).and_then(Value::as_str).unwrap_or_default()
}

pub(super) fn keys(list: Option<&Value>) -> Vec<String> {
    list.and_then(Value::as_array).into_iter().flatten().filter_map(|c| c.get("key").and_then(Value::as_str).map(str::to_string)).collect()
}

/// The relations a list of paths reaches into: `customer.name` -> `customer`.
pub fn relations(app: &AppManifest, model: &str, paths: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for path in paths {
        let parts: Vec<&str> = path.split('.').collect();
        let mut of = model.to_string();
        let mut reached: Vec<&str> = Vec::new();
        for part in &parts[..parts.len().saturating_sub(1)] {
            match app.entity(&of).and_then(|e| e.field(part)).filter(|f| f.kind == "belongs_to").and_then(|f| f.target.clone()) {
                Some(target) => {
                    reached.push(part);
                    of = target;
                }
                None => break,
            }
        }
        if !reached.is_empty() {
            let r = reached.join(".");
            if !out.contains(&r) {
                out.push(r);
            }
        }
    }
    out
}

/// `sum:total` with the field's column: `sum:total`.
pub(super) fn measure(app: &AppManifest, model: &str, m: &str) -> String {
    match m.split_once(':') {
        Some((how, field)) => format!("{how}:{}", column_of(app, model, field)),
        None => "count".into(),
    }
}

/// The range a block covers: the page's control, for one that follows it;
/// what the user picked from its own menu, for one with a menu; or its own.
fn range(page: &PageInfo, b: &Value) -> String {
    let offered = |list: &[String]| format!("[{}]", list.iter().map(|r| q(r)).collect::<Vec<_>>().join(", "));
    let own: Vec<String> = b.get("ranges").and_then(Value::as_array).map(|l| l.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default();
    match s(b, "range") {
        "page" => {
            let start = q(page.range.as_deref().unwrap_or("30d"));
            if page.ranges.is_empty() {
                format!("Blocks::range($request, {start})")
            } else {
                format!("Blocks::range($request, {start}, {})", offered(&page.ranges))
            }
        }
        r if !own.is_empty() => format!("Blocks::pick($request, {}, {}, {})", q(s(b, "id")), q(r), offered(&own)),
        "" => q("all"),
        r => q(r),
    }
}

/// The names `{field}` reads in a template.
pub(super) fn placeholders(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else { break };
        out.push(after[..close].to_string());
        rest = &after[close + 1..];
    }
    out
}

/// A table whose rows can be acted on: from a menu, chosen, or in a cell.
pub fn acts(b: &Value) -> bool {
    let editable = b["columns"].as_array().is_some_and(|c| c.iter().any(|c| c["editable"] == json!(true)));
    s(b, "type") == "table" && (editable || b["actions"].as_array().is_some_and(|a| !a.is_empty()))
}

/// A table whose rows can be downloaded.
pub fn exports(b: &Value) -> bool {
    s(b, "type") == "table" && b["export"].as_array().is_some_and(|e| !e.is_empty())
}

/// A table whose records can be made from the rows of a file.
pub fn imports(b: &Value) -> bool {
    s(b, "type") == "table" && b["import"].is_object()
}

/// What a downloaded file of a table's rows is called: its title, or its records.
pub fn file_name(b: &Value, model: &str) -> String {
    let title = b.get("title").and_then(Value::as_str).unwrap_or_default();
    let mut out = String::new();
    for ch in title.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    match out.trim_end_matches('-') {
        "" => table_name(model).replace('_', "-"),
        name => name.to_string(),
    }
}

/// The route of a record's page, when the block links to it.
fn record_route(b: &Value) -> String {
    match b.get("link").and_then(Value::as_str) {
        Some(model) => q(&show_route(model)),
        None => "null".into(),
    }
}

/// The route of the page of a model's records: `highlevel.customers.show`.
pub fn show_route(model: &str) -> String {
    format!("highlevel.{}.show", table_name(model))
}

/// The relations whose records a block's rows link to, each once, with the
/// model each points to: each column that shows a relation by what its
/// record is called (`customer`), as `pages::linked` says.
pub fn row_links(app: &AppManifest, model: &str, b: &Value) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let columns = b["columns"].as_array().into_iter().chain(b["card"].as_array()).flatten();
    let single = ["show", "description", "meta", "badge", "date"].map(|key| &b[key]);
    for c in columns.chain(single) {
        let Some(relation) = c.get("link").and_then(Value::as_str) else { continue };
        let Some(target) = app.entity(model).and_then(|e| e.field(relation)).and_then(|f| f.target.clone()) else { continue };
        if !out.iter().any(|(r, _)| r == relation) {
            out.push((relation.to_string(), target));
        }
    }
    out
}

/// The relations a record's page links to from its details, each once.
pub fn record_links(app: &AppManifest, page: &PageInfo) -> Vec<(String, String)> {
    let model = page.model.as_deref().unwrap_or_default();
    let mut out: Vec<(String, String)> = Vec::new();
    for b in page.all_blocks().into_iter().filter(|b| s(b, "type") == "details") {
        for link in row_links(app, model, b) {
            if !out.contains(&link) {
                out.push(link);
            }
        }
    }
    out
}

/// Each relation linked to, and the route of its records' pages:
/// `{"customer": "highlevel.customers.show"}`.
fn link_routes(links: &[(String, String)]) -> Value {
    Value::Object(links.iter().map(|(relation, target)| (relation.clone(), json!(show_route(target)))).collect())
}

/// The same, as PHP writes it: `['customer' => 'highlevel.customers.show']`.
fn links_php(links: &[(String, String)]) -> String {
    php_inline(&link_routes(links))
}

// --------------------------------------------------------------- methods

/// What a page adds to its controller.
#[derive(Default)]
pub struct Methods {
    pub methods: Vec<String>,
    pub uses: BTreeSet<String>,
    pub rule_class: bool,
}

struct Gen<'a> {
    app: &'a AppManifest,
    page: &'a PageInfo,
    place: &'a Place,
    w: Writer<'a>,
    uses: BTreeSet<String>,
    /// It names `Rule`, for the rules of what a table's rows are given.
    rule_class: bool,
}

impl<'a> Gen<'a> {
    fn model(&mut self, name: &str) -> String {
        let full = model_class(self.app, name);
        self.w.class(&full)
    }

    fn record_param(&mut self) -> String {
        match self.page.record() {
            Some(m) => format!(", {} $record", self.model(m)),
            None => String::new(),
        }
    }

    fn record_arg(&self) -> &'static str {
        if self.page.record().is_some() {
            ", $record"
        } else {
            ""
        }
    }

    /// Route parameters: the record of a record's page, then the rest.
    fn params(&self, more: &[(&str, &str)]) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.page.record().is_some() {
            parts.push("'record' => $record".into());
        }
        parts.extend(more.iter().map(|(k, v)| format!("{} => {}", q(k), q(v))));
        if parts.is_empty() {
            String::new()
        } else {
            format!(", [{}]", parts.join(", "))
        }
    }

    /// Who may open the page.
    fn gate(&mut self) -> String {
        let page = self.page;
        match (page.view.as_str(), page.model.as_deref()) {
            ("list", Some(m)) => format!("        Gate::authorize('viewAny', {}::class);\n", self.model(m)),
            ("create", Some(m)) => format!("        Gate::authorize('create', {}::class);\n", self.model(m)),
            ("record", Some(m)) => {
                let shows = controller_of(self.app, m).is_some_and(|c| c.operations.iter().any(|o| o == "show"));
                format!("        Gate::authorize({}, $record);\n", q(if shows { "view" } else { "update" }))
            }
            _ => "        $this->allowed($request);\n".into(),
        }
    }

    /// The `where` and `sort` of a block, chained after `Model::query()`.
    fn query(&mut self, b: &Value, model: &str, sorted: bool) -> String {
        let mut step = json!({ "query": model, "as": "rows" });
        if let Some(w) = b.get("where") {
            step["where"] = w.clone();
        }
        if sorted {
            if let Some(sort) = b.get("sort") {
                step["sort"] = sort.clone();
            }
        }
        let (steps, _) = logic::parse(&[step]);
        let (conds, sorts) = match steps.first().map(|s| &s.does) {
            Some(Does::Query { conds, sorts, .. }) => (conds.clone(), sorts.clone()),
            _ => (Vec::new(), Vec::new()),
        };
        let sorts: Vec<logic::Sort> = sorts.into_iter().map(|s| logic::Sort { field: column_of(self.app, model, &s.field), desc: s.desc }).collect();
        let chain = self.w.query(model, &conds, &sorts);
        let class = self.model(model);
        chained(&format!("$query = {class}::query()"), &chain)
    }

    fn block_method(&mut self, b: &Value) -> String {
        let kind = s(b, "type");
        if kind == "table" {
            return self.table_methods(b);
        }
        let id = s(b, "id");
        let model = s(b, "model").to_string();
        let class = self.model(&model);
        let method = self.place.block(id);
        let record_param = self.record_param();
        let date = column_of(self.app, &model, s(b, "date"));
        let range = range(self.page, b);
        let what = b.get("title").or_else(|| b.get("label")).and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| words(id));
        let sorted = matches!(kind, "list" | "timeline" | "kanban");
        let query = self.query(b, &model, sorted);
        let call = |name: &str, args: Vec<String>, indent: usize| -> String {
            let one = format!("return Blocks::{name}({});", args.join(", "));
            if 8 + one.len() <= WIDTH {
                return one;
            }
            let pad = " ".repeat(indent + 4);
            format!("return Blocks::{name}(\n{}{});", args.iter().map(|a| format!("{pad}{a},\n")).collect::<String>(), " ".repeat(indent))
        };
        let (about, ret) = match kind {
            "stat" | "progress" => {
                let m = measure(self.app, &model, s(b, "measure"));
                let mut args = vec!["$query".to_string(), q(&m), q(&date), range.clone()];
                let about = format!("{what}: {} of {}.", m.replace(':', " of ").replace("count", "how many there are"), words(&table_name(&model)).to_lowercase());
                if kind == "stat" {
                    if b["compare"] == json!(true) {
                        args.push("compare: true".into());
                    }
                    if b["trend"] == json!(true) {
                        args.push("trend: true".into());
                    }
                    (about, call("stat", args, 8))
                } else {
                    args.push(php_inline(b.get("target").unwrap_or(&json!(100))));
                    (about, call("progress", args, 8))
                }
            }
            "chart" => {
                let m = measure(self.app, &model, s(b, "measure"));
                if s(b, "by") == "date" {
                    let mut args = vec!["$query".to_string(), q(&m), q(&column_of(self.app, &model, s(b, "x"))), range.clone()];
                    if let Some(series) = b.get("series_column").and_then(Value::as_str) {
                        args.push(q(series));
                        args.push(php_inline(b.get("series_values").unwrap_or(&json!([]))));
                    }
                    (format!("{what}: by {}.", words(s(b, "x")).to_lowercase()), call("overTime", args, 8))
                } else {
                    let labels = match b.get("x_target").and_then(Value::as_str) {
                        Some(target) => format!("[{}::class, {}]", self.model(target), q(s(b, "x_label"))),
                        None => "null".into(),
                    };
                    let args = vec![
                        "$query".to_string(),
                        q(&m),
                        q(s(b, "x_column")),
                        q(s(b, "x_kind")),
                        php_inline(b.get("x_values").unwrap_or(&json!([]))),
                        labels,
                        q(&column_of(self.app, &model, "created_at")),
                        range.clone(),
                    ];
                    (format!("{what}: by {}.", words(s(b, "x")).to_lowercase()), call("byField", args, 8))
                }
            }
            "list" | "timeline" => {
                let mut columns: Vec<String> = Vec::new();
                for key in ["show", "description", "meta", "badge", "date"] {
                    if let Some(k) = b.get(key).and_then(|c| c.get("key")).and_then(Value::as_str) {
                        columns.push(k.to_string());
                    }
                }
                let with = relations(self.app, &model, &columns);
                let mut args = vec![
                    "$query".to_string(),
                    php_inline(&json!(columns)),
                    php_inline(&json!(with)),
                    php_inline(&b["limit"]),
                    record_route(b),
                ];
                let links = row_links(self.app, &model, b);
                if !links.is_empty() {
                    args.push(format!("links: {}", links_php(&links)));
                }
                (format!("{what}: the latest {}.", words(&table_name(&model)).to_lowercase()), call("rows", args, 8))
            }
            "kanban" => {
                let columns = keys(b.get("card"));
                let with = relations(self.app, &model, &columns);
                let mut args = vec![
                    "$query".to_string(),
                    q(s(b, "column")),
                    php_inline(&b["values"]),
                    php_inline(&json!(columns)),
                    php_inline(&json!(with)),
                    php_inline(&b["limit"]),
                    record_route(b),
                ];
                args.push(format!("movable: {}", b["movable"] == json!(true)));
                let links = row_links(self.app, &model, b);
                if !links.is_empty() {
                    args.push(format!("links: {}", links_php(&links)));
                }
                (format!("{what}: {} in a lane for each {}.", words(&table_name(&model)).to_lowercase(), words(s(b, "group")).to_lowercase()), call("board", args, 8))
            }
            _ => (String::new(), "return null;".into()),
        };
        format!(
            "    /** {about} */\n    private function {method}(Request $request{record_param}): ?array\n    {{\n        if (! Gate::allows('viewAny', {class}::class)) {{\n            return null;\n        }}\n\n{query}\n        {ret}\n    }}\n"
        )
    }

    /// A table's three methods: the page of rows it reads, the records it is
    /// about, and how it shows them and what can be done to them.
    fn table_methods(&mut self, b: &Value) -> String {
        let app = self.app;
        let id = s(b, "id");
        let model = s(b, "model").to_string();
        let class = self.model(&model);
        let method = self.place.block(id);
        let record_param = self.record_param();
        let own_param = record_param.trim_start_matches(", ").to_string();
        let record_arg = self.record_arg().trim_start_matches(", ").to_string();
        let what = b.get("title").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| words(id));
        let many = words(&table_name(&model)).to_lowercase();
        self.uses.insert("Illuminate\\Database\\Eloquent\\Builder".into());

        // The records: its `where`, and the page's record in it.
        let chain = self.conditions(b.get("where"), &model);
        let query = returned(&format!("{class}::query()"), &chain);

        let columns = table_paths(b);
        let with = relations(app, &model, &columns);
        let sorts: Map<String, Value> = b["columns"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| Some((c["key"].as_str()?.to_string(), json!(c.get("sort")?.as_str()?))))
            .collect();
        let sort = {
            let given = s(b, "sort");
            let desc = given.starts_with('-');
            format!("{}{}", if desc { "-" } else { "" }, column_of(app, &model, given.trim_start_matches('-')))
        };
        let filters: Vec<Value> = b["filters"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|f| {
                let mut out = json!({ "name": f["name"], "column": f["column"], "kind": f["kind"] });
                if let Some(v) = f.get("values") {
                    out["values"] = v.clone();
                }
                out
            })
            .collect();
        let mut views = Map::new();
        for v in b["views"].as_array().into_iter().flatten() {
            let chain = self.conditions(v.get("where"), &model);
            views.insert(s(v, "key").to_string(), code(format!("fn (Builder $query) => $query{}", chain.concat())));
        }
        let groups: Map<String, Value> = b["groups"].as_array().into_iter().flatten().map(|g| (s(g, "name").to_string(), json!([g["column"], g["kind"]]))).collect();
        let summaries: Map<String, Value> = b["columns"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| Some((s(c, "key").to_string(), json!([c.get("summary")?.as_str()?, column_of(app, &model, s(c, "key"))]))))
            .collect();

        // What can be done to its rows, each guarded by the policy, row by row.
        let mut abilities = Map::new();
        let mut actions = Map::new();
        let mut edits = Map::new();
        let endpoints = controller_of(app, &model).map(|c| c.endpoints.clone()).unwrap_or_default();
        for a in b["actions"].as_array().into_iter().flatten() {
            let key = s(a, "key");
            match s(a, "kind") {
                "delete" => {
                    abilities.insert(key.into(), json!("delete"));
                    actions.insert(key.into(), json!({ "ability": "delete", "run": code(format!("fn ({class} $record) => $record->delete()")) }));
                }
                "endpoint" => {
                    let Some(e) = endpoints.iter().find(|e| e.name == key) else { continue };
                    let Some(action) = app.action(&e.action) else { continue };
                    let ability = camel(&e.name);
                    let short = self.w.class(&super::php::action_class_name(action));
                    let inputs = super::php::endpoint_inputs(app, action, true);
                    for u in &inputs.uses {
                        if let Some(c) = u.strip_prefix("use ").and_then(|u| u.strip_suffix(';')) {
                            self.uses.insert(c.to_string());
                        }
                    }
                    let mut act = json!({ "ability": ability });
                    if inputs.rules.is_empty() {
                        act["run"] = code(format!("fn ({class} $record) => app({short}::class)->handle({})", inputs.passed.join(", ")));
                    } else {
                        let rules: Map<String, Value> = inputs
                            .rules
                            .lines()
                            .filter_map(|l| {
                                let (k, v) = l.trim().trim_end_matches(',').split_once(" => ")?;
                                Some((k.trim_matches('\'').to_string(), code(v.to_string())))
                            })
                            .collect();
                        act["rules"] = Value::Object(rules);
                        act["run"] = code(format!("fn ({class} $record, array $input) => app({short}::class)->handle({})", inputs.passed.join(", ")));
                        self.rule_class |= inputs.rule_class;
                    }
                    abilities.insert(key.into(), json!(ability));
                    actions.insert(key.into(), act);
                }
                _ => {}
            }
        }
        for c in b["columns"].as_array().into_iter().flatten().filter(|c| c["editable"] == json!(true)) {
            let field = s(c, "field");
            let rule = if s(c, "kind") == "boolean" {
                code("['required', 'boolean']".into())
            } else {
                self.rule_class = true;
                code(format!("['required', Rule::in({})]", php_inline(&c["values"])))
            };
            edits.insert(field.into(), json!([column_of(app, &model, field), rule]));
            abilities.insert("update".into(), json!("update"));
        }

        let mut spec = json!({
            "id": id,
            "columns": columns,
            "with": with,
            "search": b["search"],
            "filters": filters,
            "views": views,
            "sorts": sorts,
            "sort": sort,
            "per_page": b["per_page"],
            "sizes": b["page_sizes"],
            "groups": groups,
            "group": b["group"],
            "summaries": summaries,
            "abilities": abilities,
            "actions": actions,
            "edits": edits,
            "route": code(record_route(b)),
        });
        // The page of each record a row points to, where the user may open it.
        let links = row_links(app, &model, b);
        if !links.is_empty() {
            spec["links"] = link_routes(&links);
        }
        // What a downloaded file has: each column, and the line under it, by its label and kind.
        if exports(b) {
            let out: Map<String, Value> = b["export"].as_array().into_iter().flatten().map(|e| (s(e, "key").to_string(), json!([e["label"], e["kind"]]))).collect();
            spec["exports"] = Value::Object(out);
            spec["file"] = json!(file_name(b, &model));
        }
        // Records made from a file's rows: the model's own request for a new
        // one checks each, and a field that names a record finds it by what it
        // is called.
        if imports(b) {
            if let Some(c) = controller_of(app, &model) {
                let (ns, _) = super::screens::home(&c.domain);
                let request = c.requests.get("create").cloned().unwrap_or_default();
                let request = self.w.class(&format!("{ns}\\Http\\Requests\\Api\\{}\\{request}", crate::names::studly(&c.api)));
                let mut fields = Map::new();
                for f in b["import"]["fields"].as_array().into_iter().flatten() {
                    let kind = s(f, "kind");
                    let extra = match kind {
                        "enum" => f["values"].clone(),
                        "belongs_to" => {
                            let target = s(f, "options");
                            let target_class = self.model(target);
                            let mut names: Vec<String> = super::screens::label_column(app, target).into_iter().collect();
                            if let Some(e) = app.entity(target) {
                                names.extend(e.fields.iter().filter(|f| f.kind == "email").filter_map(|f| f.column.clone()));
                            } else if target == "User" {
                                names.push("email".into());
                            }
                            names.dedup();
                            code(format!("[{target_class}::class, {}]", php_inline(&json!(names))))
                        }
                        _ => Value::Null,
                    };
                    fields.insert(s(f, "name").to_string(), json!([f["label"], kind, extra]));
                }
                let mut import = json!({ "model": code(format!("{class}::class")), "request": code(format!("{request}::class")), "fields": fields });
                if let Some(column) = b["relation"]["column"].as_str() {
                    import["given"] = json!({ column: code("$record->getKey()".into()) });
                }
                spec["import"] = import;
            }
        }
        // A row of a relation is changed in a dialog: where its form is sent, and what it starts with.
        if let Some(fields) = b["edit"]["fields"].as_array() {
            let columns: Vec<Value> = fields.iter().filter_map(|f| f.get("name").cloned()).collect();
            spec["edit"] = json!({ "route": format!("highlevel.{}.update", table_name(&model)), "columns": columns });
        }
        let text = php(&spec, 2, 15);
        format!(
            "    /** {what}: a page of {many}, as the user searches, filters, sorts and groups it. */\n    private function {method}(Request $request{record_param}): ?array\n    {{\n        if (! Gate::allows('viewAny', {class}::class)) {{\n            return null;\n        }}\n\n        return Blocks::table($this->{method}Query({record_arg}), $request, $this->{method}Table({record_arg}));\n    }}\n\n    /** The {many} the {id} table is about. */\n    private function {method}Query({own_param}): Builder\n    {{\n{query}    }}\n\n    /**\n     * How the {id} table shows its rows, and what can be done to them.\n     *\n     * @return array<string, mixed>\n     */\n    private function {method}Table({own_param}): array\n    {{\n        return {text};\n    }}\n"
        )
    }

    /// A block's `where` as the calls chained after `Model::query()`.
    fn conditions(&mut self, given: Option<&Value>, model: &str) -> Vec<String> {
        let mut step = json!({ "query": model, "as": "rows" });
        if let Some(w) = given {
            step["where"] = w.clone();
        }
        let (steps, _) = logic::parse(&[step]);
        let conds = match steps.first().map(|s| &s.does) {
            Some(Does::Query { conds, .. }) => conds.clone(),
            _ => Vec::new(),
        };
        self.w.query(model, &conds, &[])
    }

    /// The links of a header's buttons: an address, a form's target, or
    /// nothing when the user may not use it.
    fn button_links(&mut self, b: &Value, links: &mut Vec<String>) {
        let id = s(b, "id");
        for button in b["buttons"].as_array().into_iter().flatten() {
            let key = format!("{id}.{}", s(button, "key"));
            let model = s(button, "model").to_string();
            let table = table_name(&model);
            let value = match s(button, "kind") {
                "create" => format!("Gate::allows('create', {}::class) ? route({}) : null", self.model(&model), q(&format!("highlevel.{table}.create"))),
                "delete" => format!("Gate::allows('delete', $record)\n                ? ['action' => route({}, $record), 'method' => 'delete']\n                : null", q(&format!("highlevel.{table}.destroy"))),
                "endpoint" => self.endpoint_target(button),
                "link" => {
                    let to = s(button, "to");
                    match to.strip_prefix("page:") {
                        Some(name) => format!("route({})", q(&format!("highlevel.pages.{}", snake(name)))),
                        None => format!("url({})", q(to)),
                    }
                }
                _ => continue,
            };
            links.push(format!("            {} => {value},\n", q(&key)));
        }
    }

    fn endpoint_target(&mut self, e: &Value) -> String {
        let model = s(e, "model").to_string();
        let name = s(e, "endpoint");
        let route = q(&format!("highlevel.{}.{name}", table_name(&model)));
        let ability = q(&camel(name));
        if s(e, "on") == "record" {
            format!("Gate::allows({ability}, $record)\n                ? ['action' => route({route}, $record), 'method' => 'post']\n                : null")
        } else {
            let class = self.model(&model);
            format!("Gate::allows({ability}, {class}::class)\n                ? ['action' => route({route}), 'method' => 'post']\n                : null")
        }
    }

    /// A form's target and what it starts with.
    fn form(&mut self, b: &Value) -> String {
        let model = s(b, "model").to_string();
        let table = table_name(&model);
        let fields: Vec<&Value> = b["fields"].as_array().into_iter().flatten().collect();
        if s(b, "mode") == "update" {
            let columns: Vec<String> = fields.iter().map(|f| s(f, "name").to_string()).collect();
            format!(
                "Gate::allows('update', $record) ? [\n                'action' => route({}, $record),\n                'method' => 'patch',\n                'values' => Blocks::values($record, {}),\n            ] : null",
                q(&format!("highlevel.{table}.update")),
                php_inline(&json!(columns))
            )
        } else {
            let class = self.model(&model);
            // A record that belongs to a user starts out as the signed-in user's.
            let mine: Vec<String> = fields
                .iter()
                .filter(|f| s(f, "options") == "User")
                .map(|f| format!("{} => $request->user()?->getKey()", q(s(f, "name"))))
                .collect();
            format!(
                "Gate::allows('create', {class}::class) ? [\n                'action' => route({}),\n                'method' => 'post',\n                'values' => (object) [{}],\n            ] : null",
                q(&format!("highlevel.{table}.store")),
                mine.join(", ")
            )
        }
    }
}

/// The models a page lets the user choose records of.
pub fn option_models(page: &PageInfo) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |m: &str| {
        if !m.is_empty() && !out.iter().any(|o| o == m) {
            out.push(m.to_string());
        }
    };
    for b in page.all_blocks() {
        let forms = [&b["fields"], &b["filters"], &b["form"]["fields"], &b["edit"]["fields"]];
        for f in forms.into_iter().filter_map(Value::as_array).flatten() {
            add(s(f, "options"));
        }
        for button in b["buttons"].as_array().into_iter().flatten().chain(b["actions"].as_array().into_iter().flatten()) {
            for f in button["fields"].as_array().into_iter().flatten() {
                add(s(f, "options"));
            }
        }
    }
    out
}

/// True when a page open to anyone has a filter that chooses from records:
/// the options are then served to a visitor too, as each model's policy
/// lets a guest list them.
pub fn options_open(app: &AppManifest) -> bool {
    app.pages.iter().any(|p| p.is_public() && !option_models(p).is_empty())
}

/// The fields a table's rows carry: each column's, the lines under them, the groups' labels.
pub fn table_paths(b: &Value) -> Vec<String> {
    let mut columns: Vec<String> = Vec::new();
    let mut add = |k: &str| {
        if !k.is_empty() && !columns.iter().any(|c| c == k) {
            columns.push(k.to_string());
        }
    };
    for c in b["columns"].as_array().into_iter().flatten() {
        add(s(c, "key"));
        add(s(c, "description"));
    }
    for g in b["groups"].as_array().into_iter().flatten() {
        add(s(g, "key"));
        add(s(g, "column"));
    }
    columns
}

/// The record a record's page hands its blocks: the fields they show of it.
pub fn record_columns(page: &PageInfo) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for b in page.all_blocks() {
        if s(b, "type") == "details" {
            out.extend(keys(b.get("columns")));
        }
        for key in ["title", "description", "body"] {
            if let Some(text) = b.get(key).and_then(Value::as_str) {
                out.extend(placeholders(text));
            }
        }
    }
    let mut seen = BTreeSet::new();
    out.retain(|c| seen.insert(c.clone()));
    out
}

pub fn methods(app: &AppManifest, page: &PageInfo, place: &Place) -> Methods {
    let mut g = Gen { app, page, place, w: Writer::new(app, place.short()), uses: BTreeSet::new(), rule_class: false };
    let mut out = Methods::default();
    let server: Vec<&Value> = page.server_blocks();
    let boards: Vec<&Value> = server.iter().copied().filter(|b| s(b, "type") == "kanban" && b["movable"] == json!(true)).collect();
    let record_param = g.record_param();
    let record_arg = g.record_arg();
    let gate = g.gate();
    for name in ["Illuminate\\Http\\Request", "Illuminate\\Support\\Facades\\Gate", "Inertia\\Inertia", "Inertia\\Response"] {
        g.uses.insert(name.into());
    }

    // Links and forms, decided as the page is drawn.
    let mut links: Vec<String> = Vec::new();
    let mut forms: Vec<String> = Vec::new();
    for b in page.all_blocks() {
        let id = s(b, "id");
        match s(b, "type") {
            "header" => g.button_links(b, &mut links),
            "form" => forms.push(format!("            {} => {},\n", q(id), g.form(b))),
            "action" => forms.push(format!("            {} => {},\n", q(id), g.endpoint_target(b))),
            _ => {}
        }
        if component(s(b, "type")).is_some_and(|c| c.server) {
            links.push(format!("            {} => route({}{}),\n", q(&format!("{id}.data")), q(&format!("{}.data", place.route)), g.params(&[("block", id)])));
        }
    }
    for b in &boards {
        let id = s(b, "id");
        links.push(format!("            {} => route({}{}),\n", q(&format!("{id}.move")), q(&format!("{}.move", place.route)), g.params(&[("block", id)])));
    }
    let acting: Vec<&Value> = server.iter().copied().filter(|b| acts(b)).collect();
    for b in &acting {
        let id = s(b, "id");
        links.push(format!("            {} => route({}{}),\n", q(&format!("{id}.act")), q(&format!("{}.act", place.route)), g.params(&[("block", id)])));
    }
    let importing: Vec<&Value> = server.iter().copied().filter(|b| imports(b)).collect();
    for b in &importing {
        let id = s(b, "id");
        let class = g.model(s(b, "model"));
        links.push(format!(
            "            {} => Gate::allows('create', {class}::class) ? route({}{}) : null,\n",
            q(&format!("{id}.import")),
            q(&format!("{}.import", place.route)),
            g.params(&[("block", id)])
        ));
    }
    let exporting: Vec<&Value> = server.iter().copied().filter(|b| exports(b)).collect();
    for b in &exporting {
        let id = s(b, "id");
        links.push(format!("            {} => route({}{}),\n", q(&format!("{id}.export")), q(&format!("{}.export", place.route)), g.params(&[("block", id)])));
    }
    // A table with nothing in it offers to make the first record, when the user may.
    for b in server.iter().filter(|b| s(b, "type") == "table" && b["create"] == json!(true)) {
        let model = s(b, "model").to_string();
        let class = g.model(&model);
        links.push(format!(
            "            {} => Gate::allows('create', {class}::class) ? route({}) : null,\n",
            q(&format!("{}.create", s(b, "id"))),
            q(&format!("highlevel.{}.create", table_name(&model)))
        ));
        // A relation's table makes one in a dialog, sent where the model's own form is.
        if b["form"].is_object() {
            links.push(format!(
                "            {} => Gate::allows('create', {class}::class) ? route({}) : null,\n",
                q(&format!("{}.store", s(b, "id"))),
                q(&format!("highlevel.{}.store", table_name(&model)))
            ));
        }
    }
    for m in option_models(page) {
        links.push(format!("            {} => route('highlevel.options', {}),\n", q(&format!("options.{m}")), q(&snake(&m))));
    }

    let mut props = String::new();
    let mut load = String::new();
    if page.record().is_some() {
        let columns = record_columns(page);
        let model = page.model.clone().unwrap_or_default();
        let with = relations(app, &model, &columns);
        if !with.is_empty() {
            load = format!("        $record->load({});\n", php_inline(&json!(with)));
        }
        // The page of each record it points to that its details show, where the user may open it.
        let links = record_links(app, page);
        let more = if links.is_empty() { String::new() } else { format!(", links: {}", links_php(&links)) };
        props.push_str(&format!("            'record' => Blocks::row($record, {}, null{more}),\n", php(&json!(columns), 3, 45)));
        g.uses.insert("App\\Highlevel\\Blocks".into());
    }
    let deeper = |list: &[String]| list.concat().lines().map(|l| if l.is_empty() { "\n".to_string() } else { format!("    {l}\n") }).collect::<String>();
    props.push_str(&format!("            'links' => [{}],\n", if links.is_empty() { String::new() } else { format!("\n{}            ", deeper(&links)) }));
    if !forms.is_empty() {
        props.push_str(&format!("            'forms' => [\n{}            ],\n", deeper(&forms)));
        g.uses.insert("App\\Highlevel\\Blocks".into());
    }
    let blocks_method = place.method("blocks");
    if !server.is_empty() {
        props.push_str(&format!("            'data' => Inertia::defer(fn () => $this->{blocks_method}($request{record_arg})),\n"));
    }
    let doc = match page.view.as_str() {
        "list" => format!("The table of {}, and what else its page shows.", words(&table_name(page.model.as_deref().unwrap_or_default())).to_lowercase()),
        "create" => format!("The form for a new {}.", words(page.model.as_deref().unwrap_or_default()).to_lowercase()),
        "record" => format!("One {}: what it is, and what can be done to it.", words(page.model.as_deref().unwrap_or_default()).to_lowercase()),
        _ => format!("{}: {} blocks.", page.title, page.all_blocks().len()),
    };
    out.methods.push(format!(
        "    /** {doc} */\n    public function {render}(Request $request{record_param}): Response\n    {{\n{gate}{load}\n        return Inertia::render({file}, [\n{props}        ]);\n    }}\n",
        render = place.render,
        file = q(&place.page),
    ));

    if !server.is_empty() {
        g.uses.insert("App\\Highlevel\\Blocks".into());
        g.uses.insert("Illuminate\\Http\\JsonResponse".into());
        let each: String = server.iter().map(|b| format!("            {} => $this->{}($request{record_arg}),\n", q(s(b, "id")), place.block(s(b, "id")))).collect();
        out.methods.push(format!(
            "    /** What every block that reads records shows, for the page's first paint. */\n    private function {blocks_method}(Request $request{record_param}): array\n    {{\n        return [\n{each}        ];\n    }}\n"
        ));
        out.methods.push(format!(
            "    /** One block's records again, as JSON: when the user searches, sorts, pages or sets the range. */\n    public function {data}(Request $request{record_param}, string $block): JsonResponse\n    {{\n{gate}\n        return response()->json(match ($block) {{\n{each}            default => abort(404),\n        }});\n    }}\n",
            data = place.method("data"),
        ));
    }
    if !boards.is_empty() {
        g.uses.insert("Illuminate\\Validation\\Rule".into());
        let mut lanes = String::new();
        for b in &boards {
            let class = g.model(s(b, "model"));
            lanes.push_str(&format!("            {} => [{class}::class, {}, {}],\n", q(s(b, "id")), q(s(b, "column")), php_inline(&b["values"])));
        }
        out.methods.push(format!(
            "    /** A card moved to another lane of a board: its field is set, when the user may update the record. */\n    public function {name}(Request $request{record_param}, string $block): JsonResponse\n    {{\n{gate}        [$model, $column, $values] = match ($block) {{\n{lanes}            default => abort(404),\n        }};\n        $input = $request->validate([\n            'id' => ['required', 'integer'],\n            'to' => ['required', Rule::in($values)],\n        ]);\n        $moved = $model::query()->findOrFail($input['id']);\n        Gate::authorize('update', $moved);\n        $moved->update([$column => $input['to']]);\n\n        return response()->json(['moved' => $moved->getKey(), 'to' => $input['to']]);\n    }}\n",
            name = place.method("move"),
        ));
    }
    if !acting.is_empty() {
        let each: String = acting
            .iter()
            .map(|b| {
                let m = place.block(s(b, "id"));
                let arg = record_arg.trim_start_matches(", ");
                format!("            {} => Blocks::act($this->{m}Query({arg}), $request, $this->{m}Table({arg})),\n", q(s(b, "id")))
            })
            .collect();
        out.methods.push(format!(
            "    /** What is done to rows of a table: one, the ones chosen, or every one that matches, each as its policy allows. */\n    public function {name}(Request $request{record_param}, string $block): JsonResponse\n    {{\n{gate}\n        return response()->json(match ($block) {{\n{each}            default => abort(404),\n        }});\n    }}\n",
            name = place.method("act"),
        ));
    }
    if !importing.is_empty() {
        let each: String = importing
            .iter()
            .map(|b| {
                let m = place.block(s(b, "id"));
                let arg = record_arg.trim_start_matches(", ");
                format!("            {} => Blocks::import($request, $this->{m}Table({arg})),\n", q(s(b, "id")))
            })
            .collect();
        out.methods.push(format!(
            "    /** Records made from the rows of a CSV file, or only checked, as the form for a new one checks them. */\n    public function {name}(Request $request{record_param}, string $block): JsonResponse\n    {{\n{gate}\n        return response()->json(match ($block) {{\n{each}            default => abort(404),\n        }});\n    }}\n",
            name = place.method("import"),
        ));
    }
    if !exporting.is_empty() {
        g.uses.insert("Symfony\\Component\\HttpFoundation\\StreamedResponse".into());
        let each: String = exporting
            .iter()
            .map(|b| {
                let m = place.block(s(b, "id"));
                let arg = record_arg.trim_start_matches(", ");
                format!("            {} => Blocks::export($this->{m}Query({arg}), $request, $this->{m}Table({arg})),\n", q(s(b, "id")))
            })
            .collect();
        out.methods.push(format!(
            "    /** A table's rows as a CSV or an Excel file: the ones that match, or the ones chosen. */\n    public function {name}(Request $request{record_param}, string $block): StreamedResponse\n    {{\n{gate}\n        return match ($block) {{\n{each}            default => abort(404),\n        }};\n    }}\n",
            name = place.method("export"),
        ));
    }
    for b in &server {
        out.methods.push(g.block_method(b));
    }
    if page.is_custom() {
        let rule = rule_php(&page.allow);
        let check = if rule.contains('\n') { format!("abort_unless(\n            {rule},\n            403\n        );") } else { format!("abort_unless({rule}, 403);") };
        out.methods.push(format!(
            "    /** Who may open the page: {}. */\n    private function allowed(Request $request): void\n    {{\n        $user = $request->user();\n        {check}\n    }}\n",
            crate::app::rule_text(&page.allow)
        ));
    }
    if g.rule_class {
        g.uses.insert("Illuminate\\Validation\\Rule".into());
    }
    out.uses = g.uses;
    for line in g.w.uses().lines() {
        if let Some(class) = line.strip_prefix("use ").and_then(|l| l.strip_suffix(';')) {
            out.uses.insert(class.to_string());
        }
    }
    out
}

/// A custom page's controller: the page and nothing else.
pub fn custom_controller(app: &AppManifest, page: &PageInfo, place: &Place) -> GenFile {
    let m = methods(app, page, place);
    let mut uses: Vec<String> = m.uses.iter().map(|u| format!("use {u};")).collect();
    uses.push("use App\\Http\\Controllers\\Controller;".into());
    uses.sort();
    uses.dedup();
    let ns = place.class.rsplit_once('\\').map(|(ns, _)| ns).unwrap_or_default();
    let content = format!(
        "{HEADER}namespace {ns};\n\n{}\n\n/**\n * {title}, at /{path}: a page made of {n} blocks, from highlevel/pages.\n */\nclass {short} extends Controller\n{{\n{}}}\n",
        uses.join("\n"),
        m.methods.join("\n"),
        title = page.title,
        path = page.path,
        n = page.all_blocks().len(),
        short = place.short(),
    );
    GenFile::new(&place.file, content)
}

/// A page's routes, beside the ones its controller has already.
pub fn routes(page: &PageInfo, place: &Place) -> Vec<(String, String, String, String)> {
    let class = place.short().to_string();
    let base = &place.route["highlevel.".len()..];
    let mut out = Vec::new();
    if page.is_custom() {
        out.push(("get".into(), place.path.clone(), format!("[{class}::class, 'show']"), base.to_string()));
    }
    if !page.server_blocks().is_empty() {
        out.push(("get".into(), format!("{}/data/{{block}}", place.path), format!("[{class}::class, '{}']", place.method("data")), format!("{base}.data")));
    }
    if page.server_blocks().iter().any(|b| s(b, "type") == "kanban" && b["movable"] == json!(true)) {
        out.push(("patch".into(), format!("{}/move/{{block}}", place.path), format!("[{class}::class, '{}']", place.method("move")), format!("{base}.move")));
    }
    if page.server_blocks().iter().any(|b| acts(b)) {
        out.push(("post".into(), format!("{}/act/{{block}}", place.path), format!("[{class}::class, '{}']", place.method("act")), format!("{base}.act")));
    }
    if page.server_blocks().iter().any(|b| imports(b)) {
        out.push(("post".into(), format!("{}/import/{{block}}", place.path), format!("[{class}::class, '{}']", place.method("import")), format!("{base}.import")));
    }
    if page.server_blocks().iter().any(|b| exports(b)) {
        out.push(("get".into(), format!("{}/export/{{block}}", place.path), format!("[{class}::class, '{}']", place.method("export")), format!("{base}.export")));
    }
    out
}

// ------------------------------------------------------------------- tsx

/// What the browser is given of a block: everything but its conditions,
/// which may name the record and are the server's alone.
fn client(b: &Value) -> Value {
    let mut out = b.clone();
    if let Some(map) = out.as_object_mut() {
        map.shift_remove("where");
        if let Some(Value::Array(views)) = map.get_mut("views") {
            for v in views.iter_mut() {
                if let Some(view) = v.as_object_mut() {
                    view.shift_remove("where");
                }
            }
        }
        for key in ["blocks"] {
            if let Some(Value::Array(inner)) = map.get_mut(key) {
                *inner = inner.iter().map(client).collect();
            }
        }
        if let Some(Value::Array(tabs)) = map.get_mut("tabs") {
            for tab in tabs.iter_mut() {
                if let Some(Value::Array(inner)) = tab.get_mut("blocks") {
                    *inner = inner.iter().map(client).collect();
                }
            }
        }
    }
    out
}

/// The name a page's component goes by.
fn component_name(page: &PageInfo) -> String {
    match (page.view.as_str(), page.model.as_deref()) {
        ("list", Some(m)) => format!("List{m}Page"),
        ("create", Some(m)) => format!("New{m}Page"),
        ("record", Some(m)) => format!("{m}Page"),
        _ => format!("{}Page", page.name),
    }
}

/// The page's file: its blocks, handed to the library with what the server gave.
pub fn page_file(app: &AppManifest, page: &PageInfo, place: &Place) -> GenFile {
    let name = component_name(page);
    let blocks: Vec<Value> = page.blocks.iter().map(client).collect();
    let list_place = page.model.as_deref().and_then(|m| {
        let list = app.pages.iter().find(|p| p.model.as_deref() == Some(m) && p.view == "list")?;
        place_of(app, list)
    });
    let mut crumbs: Vec<Value> = Vec::new();
    let mut imports: Vec<(String, String)> = Vec::new();
    match page.view.as_str() {
        // A page open to anyone is drawn in the layout of those pages, which has no breadcrumbs.
        "custom" if page.is_public() => {}
        "custom" => {
            crumbs.push(json!({ "title": page.title, "href": raw(&format!("{}.show.url()", place.short())) }));
            imports.push((place.short().to_string(), place.actions_import()));
        }
        view => {
            if let Some(lp) = &list_place {
                let many = words(&table_name(page.model.as_deref().unwrap_or_default()));
                crumbs.push(json!({ "title": many, "href": raw(&format!("{}.index.url()", lp.short())) }));
                imports.push((lp.short().to_string(), lp.actions_import()));
                if view == "create" {
                    crumbs.push(json!({ "title": page.title, "href": raw(&format!("{}.create.url()", lp.short())) }));
                }
            }
            // A record's page ends in the record's name, filled in from it.
            if let (Some(model), true) = (page.model.as_deref(), view == "record") {
                let href = format!("(record) => {}.show.url(record.id)", place.short());
                crumbs.push(json!({ "title": crate::pages::record_crumb(app, model), "href": raw(&href) }));
                imports.push((place.short().to_string(), place.actions_import()));
            }
        }
    }
    let filled = page.view == "record";
    let mut lines = vec![
        format!("import {{ BlockPage{} }} from '@/components/highlevel/page';", if filled { ", breadcrumbs" } else { "" }),
        "import type { Block, PageProps } from '@/components/highlevel/page';".to_string(),
    ];
    if page.is_public() {
        lines.push("import PublicLayout from '@/components/highlevel/public-layout';".to_string());
    }
    // The developer's own components, drawn where a `custom` block names them.
    let own = page.custom_components();
    for name in &own {
        imports.push((name.clone(), format!("@/components/custom/{name}")));
    }
    let mut defaults: Vec<String> = imports.iter().map(|(n, from)| format!("import {n} from '{from}';")).collect();
    defaults.sort();
    defaults.dedup();
    lines.splice(0..0, defaults);
    let mut attrs = vec![format!("title={}", jsx(&page.title))];
    if let Some(range) = &page.range {
        attrs.push(format!("range=\"{range}\""));
        if !page.ranges.is_empty() {
            attrs.push(format!("ranges={{[{}]}}", page.ranges.iter().map(|r| format!("'{r}'")).collect::<Vec<_>>().join(", ")));
        }
    }
    attrs.push("blocks={blocks}".into());
    if !own.is_empty() {
        attrs.push(format!("custom={{{{ {} }}}}", own.join(", ")));
    }
    attrs.push("{...props}".into());
    let one = format!("    return <BlockPage {} />;", attrs.join(" "));
    let middle = format!("        <BlockPage {} />", attrs.join(" "));
    let render = if one.len() <= 80 {
        one
    } else if middle.len() <= 80 {
        format!("    return (\n{middle}\n    );")
    } else {
        let lines: String = attrs.iter().map(|a| format!("            {a}\n")).collect();
        format!("    return (\n        <BlockPage\n{lines}        />\n    );")
    };
    // The layout's breadcrumbs: as they are, or with the record's fields put in.
    let layout = if page.is_public() {
        format!("{name}.layout = PublicLayout;")
    } else if filled {
        let head = format!("{name}.layout = breadcrumbs(");
        format!("{head}{});", ts_value(&Value::Array(crumbs), 0, head.len(), 2))
    } else {
        let head = "    breadcrumbs: ";
        format!("{name}.layout = {{\n{head}{},\n}};", ts_value(&Value::Array(crumbs), 1, head.len(), 1))
    };
    let content = format!(
        "{TS_HEADER}{imports}\n\n{blocks}\n\nexport default function {name}(props: PageProps) {{\n{render}\n}}\n\n{layout}\n",
        imports = lines.join("\n"),
        blocks = constant("blocks", "Block[]", &Value::Array(blocks)),
    );
    GenFile::new(format!("resources/js/pages/{}.tsx", place.page), content)
}

fn place_of(app: &AppManifest, page: &PageInfo) -> Option<Place> {
    place(app, page)
}

// ------------------------------------------------------------- support

/// The support every page leans on: what blocks read, the records a
/// combobox chooses from, and the components.
pub fn support(app: &AppManifest) -> Vec<GenFile> {
    let mut files = vec![
        GenFile::new("app/Highlevel/Blocks.php", BLOCKS_PHP).of("ui", "components"),
        GenFile::new("app/Highlevel/Sheet.php", SHEET_PHP).of("ui", "components"),
    ];
    let mut models: Vec<String> = app.pages.iter().flat_map(option_models).collect();
    models.sort();
    models.dedup();
    let mut uses: Vec<String> = models.iter().map(|m| format!("use {};", model_class(app, m))).collect();
    uses.push("use App\\Models\\User;".into());
    uses.sort();
    uses.dedup();
    let rows: String = models
        .iter()
        .map(|m| {
            let label = super::screens::label_column(app, m).unwrap_or_else(|| "id".into());
            format!("        {} => [{m}::class, {}],\n", q(&snake(m)), q(&label))
        })
        .collect();
    let options = OPTIONS_PHP.replace("{{uses}}\n", &format!("{}\n", uses.join("\n"))).replace("{{models}}", &rows);
    files.push(GenFile::new("app/Http/Controllers/Web/Highlevel/OptionsController.php", options).of("ui", "components"));
    for (path, content) in LIBRARY {
        files.push(GenFile::new(path, content).of("ui", "components"));
    }
    files
}

// ------------------------------------------------------- your own

/// Where a component of the developer's own is.
pub fn custom_path(name: &str) -> String {
    format!("resources/js/components/custom/{name}.tsx")
}

/// The TypeScript type of a prop's value.
fn ts_type(v: &Value) -> &'static str {
    match v {
        Value::String(_) => "string",
        Value::Number(_) => "number",
        Value::Bool(_) => "boolean",
        Value::Null => "null",
        Value::Array(_) => "unknown[]",
        Value::Object(_) => "Record<string, unknown>",
    }
}

/// A component of the developer's own, as Highlevel writes it the once: it
/// takes the props the blocks give it, and shows them, with what the page
/// knows, until it is written.
pub fn custom_stub(name: &str, pages: &[String], given: &[&Map<String, Value>]) -> GenFile {
    let mut types: std::collections::BTreeMap<String, BTreeSet<&'static str>> = std::collections::BTreeMap::new();
    for props in given {
        for (key, value) in props.iter() {
            types.entry(key.clone()).or_default().insert(ts_type(value));
        }
    }
    let props = if types.is_empty() {
        "type Props = Record<string, unknown>;".to_string()
    } else {
        let fields: String = types
            .iter()
            .map(|(key, kinds)| {
                let plain = key.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
                let key = if plain { key.clone() } else { format!("'{}'", key.replace('\\', "\\\\").replace('\'', "\\'")) };
                format!("    {key}?: {};\n", kinds.iter().copied().collect::<Vec<_>>().join(" | "))
            })
            .collect();
        format!("type Props = {{\n{fields}}};")
    };
    let on = match pages {
        [] => "a page".to_string(),
        [one] => format!("the {one} page"),
        [rest @ .., last] => format!("the {} and {last} pages", rest.join(", ")),
    };
    let about = format!(
        "Yours. Highlevel wrote this file once and does not write it again. A `custom` block draws it on {on}, and gives it the block's props. usePageState() reads the page's record, on a record's page, and the range its numbers cover."
    );
    let head: String = super::php::wrapped(&about, 74).iter().map(|l| format!("// {l}\n")).collect();
    let path = custom_path(name);
    let content = format!(
        "{head}\nimport {{ usePageState }} from '@/components/highlevel/data';\n\n{props}\n\nconst file = '{path}';\n\nexport default function {name}(props: Props) {{\n    const {{ record, range }} = usePageState();\n\n    return (\n        <div className=\"grid gap-2 rounded-lg border border-dashed p-5 text-sm\">\n            <p className=\"font-medium\">{name}</p>\n            <p className=\"text-muted-foreground\">Yours to write, in {{file}}.</p>\n            <pre className=\"overflow-x-auto text-xs text-muted-foreground\">\n                {{JSON.stringify({{ props, record, range }}, null, 2)}}\n            </pre>\n        </div>\n    );\n}}\n"
    );
    GenFile::new(path, content).owned()
}
