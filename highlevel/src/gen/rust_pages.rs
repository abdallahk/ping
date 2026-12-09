//! The pages' server side in Rust, as `go_pages` writes it in Go and
//! `pages` and `screens` write it in PHP.
//!
//! Every model the app's pages serve has a module of handlers under
//! `src/http/handlers/web`: its pages, each drawn by Inertia with its links
//! and forms at once and what its blocks read as a deferred prop; one block
//! read again as JSON when the user searches, sorts, pages or sets the
//! range; and the model's forms sent, with a toast and a redirect. A page of
//! the app's own has a module under `web/pages`. The blocks are read by the
//! bridges (`blocks.rs`, `table.rs`), given the static specs and the row
//! functions written here, so that every language reads the same records
//! the same way.
//!
//! A model's endpoints run their actions (`endpoints`); a table's rows are
//! acted on, downloaded and made from a file, and a board's card moved, by
//! the page's handlers of each (`acts`). Not served yet, and left out of
//! the routes: the bell's notifications. A link to it is nothing, as a link
//! to a route the app does not have is.

use super::go::{field_rule, relations, table_of, GoRule, HEADER, USER};
use super::pages::{keys, measure, record_columns, s, table_paths, Place};
use super::rust_expr::{assigned, statement, R};
use super::rust_api::{
    ability, array, article, call, comment, either, field_name, kept_files, key_of, lit, lower, query_of, relation_var, rule_rs, rules_fn,
    rules_static, set, uses, version_cmp, SMALL, WIDTH,
};
use super::screens::{label_column, web_routes, WebRoute};
use super::GenFile;
use crate::app::{AppManifest, ControllerInfo, EntityInfo, FieldInfo};
use crate::logic::{self, Arg, Cond, Does};
use crate::names::{snake, table_name, words};
use crate::pages::{column_of, component, controller_of, PageInfo};
use serde_json::{json, Value};
use std::collections::BTreeSet;

mod acts;
mod endpoints;

/// Names a block's function cannot take: Rust's own words, the handlers of
/// a file of pages, and what the file imports from the bridges.
const TAKEN: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern", "false", "fn", "for", "if", "impl", "in", "let",
    "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use",
    "where", "while", "yield", "gen", "try", "box", "macro", "abstract", "become", "do", "final", "override", "priv", "typeof", "unsized",
    "virtual", "show", "data", "act", "export", "import", "blocks", "block", "allowed", "index", "create", "store", "update", "destroy", "options",
    "policies", "inertia", "props", "json", "col",
];

/// What a file of pages may use of the bridges, as functions.
const KIT_FNS: &[&str] = &[
    "act_on_rows", "asked", "board", "by_field", "by_id", "check", "children", "doing", "done", "export_rows", "file_link", "first_paint",
    "forbidden", "form", "go_to", "import_rows", "keep_files", "link", "loading", "may", "message", "missing", "move_card", "no_block", "no_views",
    "on", "one", "one_for", "over_time", "page_answer", "path_key", "path_param", "pick", "progress", "range", "read_table", "record_link",
    "route_link", "rows_of", "send_back", "sent", "shown_day", "shown_moment", "stat", "target",
];

/// What a file of pages may use of the bridges, as types.
const KIT_TYPES: &[&str] = &[
    "Acts", "Database", "Doing", "Edit", "Export", "ExportColumn", "Filter", "Grouping", "Import", "ImportField", "KeepForm", "Kind", "Labels",
    "Loading", "Ordered", "Row", "Rule", "Searched", "Sent", "Shown", "Summary", "Table", "TableBlock", "Unique",
];

/// Whether code says a word as a name of its own: not inside another name,
/// not after a dot or a colon, nor in a text; `..Rule::new` says `Rule`.
/// Comments are not code.
fn says(code: &str, word: &str, then: Option<char>) -> bool {
    code.lines().filter(|line| !line.trim_start().starts_with("//")).any(|line| {
        let bytes = line.as_bytes();
        line.match_indices(word).any(|(at, _)| {
            let before = if at == 0 { b' ' } else { bytes[at - 1] };
            let spread = at >= 2 && &line[at - 2..at] == "..";
            let ok_before = spread || !(before.is_ascii_alphanumeric() || matches!(before, b'_' | b'.' | b':' | b'"'));
            let next = line[at + word.len()..].chars().next();
            let ok_after = match then {
                Some(c) => next == Some(c),
                None => !next.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_' || c == '"'),
            };
            ok_before && ok_after
        })
    })
}

/// The function of a block that reads records: `index_records`, `revenue`.
fn block_fn(place: &Place, id: &str) -> String {
    let name = if place.stem.is_empty() { id.to_string() } else { format!("{}_{id}", place.stem) };
    // A block named as one of the page's own functions is told apart from it, as PHP tells its methods apart.
    let own = matches!(id, "show" | "data" | "move" | "act" | "export" | "import" | "blocks" | "block" | "allowed" | "record");
    if own || TAKEN.contains(&name.as_str()) || KIT_FNS.contains(&name.as_str()) {
        format!("{name}_block")
    } else {
        name
    }
}

/// A function of a page: `index_data`, or `data` on a page of the app's own.
fn own(place: &Place, name: &str) -> String {
    if place.stem.is_empty() {
        name.to_string()
    } else {
        format!("{}_{name}", place.stem)
    }
}

/// The module of a page of the app's own: `overview`.
fn page_module(page: &PageInfo) -> String {
    snake(&page.name)
}

/// The policy function that lets a user open a page of the app's own.
fn opens_fn(page: &PageInfo) -> String {
    format!("open_{}", snake(&page.name))
}

/// Whether the app has a policy function for an operation on a model.
fn has_policy(app: &AppManifest, entity: &str, op: &str) -> bool {
    if entity == USER {
        return false;
    }
    let standard = matches!(op, "list" | "show" | "create" | "update" | "delete");
    match app.policies.iter().find(|p| p.entity == entity) {
        Some(p) => standard || p.rules.contains_key(op),
        None => standard && app.controllers.iter().any(|c| c.entity == entity),
    }
}

/// Whether the user may, as the policy says: `policies::list_orders(user)`,
/// or no where there is no policy.
fn allows(app: &AppManifest, entity: &str, op: &str, args: &str) -> String {
    if has_policy(app, entity, op) {
        format!("policies::{}({args})", ability(entity, op))
    } else {
        "false".to_string()
    }
}

/// Whether the user may, record by record, as a block asks it.
fn allows_each(app: &AppManifest, entity: &str, op: &str, on_record: bool) -> String {
    match (has_policy(app, entity, op), on_record) {
        (true, true) => format!("may(user, policies::{})", ability(entity, op)),
        (true, false) => format!("move |_: &{entity}| policies::{}(user)", ability(entity, op)),
        (false, _) => format!("|_: &{entity}| false"),
    }
}

/// A field of an entity by its name, or by its column.
fn field_by<'a>(e: &'a EntityInfo, name: &str) -> Option<&'a FieldInfo> {
    e.field(name).or_else(|| e.fields.iter().find(|f| f.column.as_deref() == Some(name)))
}

fn texts_of(value: &Value) -> Vec<String> {
    value.as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect()
}

/// A list of texts as a slice: `&["a", "b"]`, at a column.
fn texts(list: &[String], indent: usize, column: usize, after: &str) -> String {
    let quoted: Vec<String> = list.iter().map(|v| lit(v)).collect();
    format!("&{}", array(&quoted, indent, column + 1, after))
}

/// A number as Rust writes it.
fn number(value: &Value) -> String {
    match value.as_f64() {
        Some(f) if f.fract() == 0.0 => format!("{}", f as i64),
        Some(f) => f.to_string(),
        None => "0".to_string(),
    }
}

/// A call as rustfmt writes it: on one line while its arguments are narrow
/// and the line fits, `before` columns in and `after` after it; else an
/// argument a line, under a line that starts at `indent`.
fn invoke(name: &str, args: &[String], indent: usize, before: usize, after: usize) -> String {
    let joined = args.join(", ");
    let flat = args.iter().all(|a| !a.contains('\n'));
    if flat && joined.len() <= SMALL && before + name.len() + joined.len() + 2 + after <= WIDTH {
        return format!("{name}({joined})");
    }
    let pad = " ".repeat(indent);
    let mut out = format!("{name}(\n");
    for arg in args {
        out.push_str(&format!("{pad}    {arg},\n"));
    }
    out.push_str(&pad);
    out.push(')');
    out
}

/// A root and the calls on it, as rustfmt writes them in a line that
/// starts at `indent` with `head` before them and `tail` after: on one line
/// while it fits, and while it is narrow when there is more than one call;
/// else a call a line.
fn chain(root: &str, calls: &[(String, Vec<String>)], indent: usize, head: &str, tail: &str) -> String {
    let flat: Vec<String> = calls.iter().map(|(name, args)| format!("{name}({})", args.join(", "))).collect();
    let one = format!("{root}{}", flat.concat());
    let narrow = calls.len() <= 1 || one.len() <= SMALL;
    let simple = calls.iter().all(|(_, args)| args.join(", ").len() <= SMALL);
    if narrow && simple && indent + head.len() + one.len() + tail.len() <= WIDTH {
        return one;
    }
    let pad = " ".repeat(indent + 4);
    let mut out = root.to_string();
    for (at, (name, args)) in calls.iter().enumerate() {
        let after = if at + 1 == calls.len() { tail.len() } else { 0 };
        out.push_str(&format!("\n{pad}{}", invoke(name, args, indent + 4, indent + 4, after)));
    }
    out
}

/// A function's first line, its parameters on lines of their own once it is
/// wider than the line.
fn signature(head: &str, params: &[String], ret: &str) -> String {
    let one = format!("{head}({}) -> {ret} {{", params.join(", "));
    if one.len() <= WIDTH {
        return one;
    }
    let list: String = params.iter().map(|p| format!("    {p},\n")).collect();
    format!("{head}(\n{list}) -> {ret} {{")
}

/// The entries of a JSON object, a line each at `indent`: `json!({ … })`.
fn object(entries: &[(String, String)], indent: usize) -> String {
    if entries.is_empty() {
        return "json!({})".to_string();
    }
    let pad = " ".repeat(indent + 4);
    let inner: String = entries.iter().map(|(k, v)| format!("{pad}{}: {v},\n", lit(k))).collect();
    format!("json!({{\n{inner}{}}})", " ".repeat(indent))
}

/// A word after "a" or "an", as it is said: `an order`, `a user`.
fn a_word(word: &str) -> String {
    format!("{} {word}", article(word))
}

/// A sentence's first word as it starts a doc comment.
fn upper_start(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

// ------------------------------------------------------------- the writer

/// The parameters a page's functions are given: what the page was asked,
/// the user, and the record of a record's page.
struct Params {
    record: Option<String>,
}

impl Params {
    fn of(page: &PageInfo) -> Params {
        Params { record: page.record().map(str::to_string) }
    }

    /// As a function takes them, each unused one named so.
    fn list(&self, body: &str) -> Vec<String> {
        let name = |word: &str| if says(body, word, None) { word.to_string() } else { format!("_{word}") };
        let mut out = vec![format!("{}: &Ordered", name("asked")), format!("{}: Option<&User>", name("user"))];
        if let Some(m) = &self.record {
            out.push(format!("{}: &{m}", name("record")));
        }
        out
    }

    /// As a function of the page passes them on.
    fn args(&self) -> String {
        if self.record.is_some() {
            "asked, user, record".to_string()
        } else {
            "asked, user".to_string()
        }
    }

    /// As a handler passes them, from what it holds.
    fn given(&self) -> String {
        if self.record.is_some() {
            "&asked, user.as_ref(), &record".to_string()
        } else {
            "&asked, user.as_ref()".to_string()
        }
    }
}

/// What a file of page handlers is written with.
struct Gen<'a> {
    app: &'a AppManifest,
    /// The functions of the file, in order.
    funcs: Vec<String>,
    /// The functions it has already, so that one used twice is written once.
    written: BTreeSet<String>,
    /// The rules its forms are checked with, last in the file.
    rules: String,
    /// What the rules use of the bridges.
    ruled: BTreeSet<String>,
    /// What the endpoints use of the steps' bridge.
    steps: BTreeSet<String>,
    /// The functions that show records as rows for the user, who are given
    /// the user: they link to the records the rows point to.
    for_user: BTreeSet<String>,
}

impl<'a> Gen<'a> {
    fn new(app: &'a AppManifest) -> Gen<'a> {
        Gen { app, funcs: Vec::new(), written: BTreeSet::new(), rules: String::new(), ruled: BTreeSet::new(), steps: BTreeSet::new(), for_user: BTreeSet::new() }
    }

    fn push(&mut self, name: &str, text: String) {
        if self.written.insert(name.to_string()) {
            self.funcs.push(text);
        }
    }

    /// The file: what it says it is, its imports, its functions.
    fn file(self, path: String, about: &str) -> GenFile {
        let body = format!("{}{}", self.funcs.concat(), self.rules);
        let app = self.app;
        let mut kit: BTreeSet<String> = self.ruled.clone();
        for name in KIT_FNS {
            // A function passed as a value, as a table with no views is given `&no_views`.
            if says(&body, name, Some('(')) || (*name == "no_views" && says(&body, name, None)) {
                kit.insert(name.to_string());
            }
        }
        for name in KIT_TYPES {
            if says(&body, name, None) {
                kit.insert(name.to_string());
            }
        }
        let mut models: BTreeSet<String> = app.entities.iter().map(|e| e.name.clone()).filter(|m| says(&body, m, None)).collect();
        if says(&body, USER, None) {
            models.insert(USER.to_string());
        }
        let mut db = BTreeSet::new();
        if says(&body, "Builder", Some('<')) {
            db.insert("Builder".to_string());
        }
        if says(&body, "col", Some('(')) {
            db.insert("col".to_string());
        }
        let mut http = set(["Request", "Response"]);
        if body.contains(".into_response()") {
            http.insert("IntoResponse".to_string());
        }
        if body.contains("Redirect::") {
            http.insert("Redirect".to_string());
        }
        let mut inertia = BTreeSet::new();
        if body.contains("inertia::") {
            inertia.insert("self".to_string());
        }
        if body.contains("props! {") {
            inertia.insert("props".to_string());
        }
        let mut serde = BTreeSet::new();
        if says(&body, "Value", None) {
            serde.insert("Value".to_string());
        }
        if body.contains("json!(") {
            serde.insert("json".to_string());
        }
        let mut policies = if body.contains("policies::") { set(["policies"]) } else { BTreeSet::new() };
        // The actions the endpoints run.
        if body.contains("logic::") {
            policies.insert("logic".to_string());
        }
        let imports = uses(
            &[("laravel::db", &db), ("laravel::http", &http), ("laravel::inertia", &inertia), ("serde_json", &serde)],
            &[("crate::highlevel", &kit), ("crate::highlevel::steps", &self.steps), ("crate::models", &models), ("crate", &policies)],
        );
        GenFile::new(path, format!("{HEADER}{}\n{imports}{body}", comment(about, "", "//! ")))
    }

    // --------------------------------------------------------- queries

    /// A value a condition compares with, nothing for one Rust can't say here yet.
    fn value(&self, arg: &Arg, record: Option<&str>) -> Option<String> {
        match arg {
            Arg::Value(Value::String(text)) => Some(lit(text)),
            Arg::Value(Value::Bool(yes)) => Some(yes.to_string()),
            Arg::Value(n @ Value::Number(_)) => Some(number(n)),
            Arg::Ref(path) => {
                let (head, rest) = match path.split_once('.') {
                    Some((head, rest)) => (head, Some(rest)),
                    None => (path.as_str(), None),
                };
                match (head, rest) {
                    ("record", None | Some("id")) if record.is_some() => Some("record.id".to_string()),
                    ("record", Some(field)) if !field.contains('.') => {
                        let model = record?;
                        let f = self.app.entity(model).and_then(|e| field_by(e, field))?;
                        let column = f.column.as_deref()?;
                        let copied = matches!(f.kind.as_str(), "integer" | "belongs_to" | "boolean") || matches!(field, "created_at" | "updated_at");
                        let value = format!("record.{}", field_name(column));
                        Some(if copied { value } else { format!("{value}.clone()") })
                    }
                    ("user", None | Some("id")) => Some("user.map(|user| user.id)".to_string()),
                    ("user", Some(field)) if matches!(field, "name" | "email") => Some(format!("user.map(|user| user.{field}.clone())")),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// A condition of a block's records as a filter: `col("status").eq("paid")`.
    fn condition(&self, model: &str, cond: &Cond, record: Option<&str>) -> Option<String> {
        let app = self.app;
        let field = app.entity(model).and_then(|e| e.field(&cond.field));
        let column = lit(&column_of(app, model, &cond.field));
        let nothing = matches!(cond.args.first(), Some(Arg::Value(Value::Null)));
        let kind = field.map(|f| f.kind.as_str()).unwrap_or_default();
        if matches!(kind, "tags" | "keyvalue") {
            return match cond.op.as_str() {
                "is" | "not" => None,
                _ => Some(format!("col({column}).json_contains({})", self.value(cond.args.first()?, record)?)),
            };
        }
        Some(match cond.op.as_str() {
            "is" if nothing => format!("col({column}).is_null()"),
            "not" if nothing => format!("col({column}).is_not_null()"),
            "in" => {
                let values: Option<Vec<String>> = cond.args.iter().map(|arg| self.value(arg, record)).collect();
                format!("col({column}).is_in([{}])", values?.join(", "))
            }
            "contains" | "starts_with" | "ends_with" => {
                let Some(Arg::Value(Value::String(text))) = cond.args.first() else { return None };
                let pattern = match cond.op.as_str() {
                    "contains" => format!("%{text}%"),
                    "starts_with" => format!("{text}%"),
                    _ => format!("%{text}"),
                };
                format!("col({column}).like({})", lit(&pattern))
            }
            op => {
                let method = match op {
                    "is" => "eq",
                    "not" => "ne",
                    "gt" => "gt",
                    "gte" => "ge",
                    "lt" => "lt",
                    _ => "le",
                };
                format!("col({column}).{method}({})", self.value(cond.args.first()?, record)?)
            }
        })
    }

    /// A block's conditions and order as calls on its query; nothing when
    /// one of its conditions can't be said here yet.
    fn narrowing(&self, model: &str, given: Option<&Value>, sort: Option<&Value>, record: Option<&str>) -> Option<Vec<(String, Vec<String>)>> {
        let app = self.app;
        let mut step = json!({ "query": model, "as": "rows" });
        if let Some(w) = given.filter(|w| !w.is_null()) {
            step["where"] = w.clone();
        }
        if let Some(sort) = sort {
            step["sort"] = sort.clone();
        }
        let (steps, _) = logic::parse(std::slice::from_ref(&step));
        let (conds, sorts) = match steps.first().map(|s| &s.does) {
            Some(Does::Query { conds, sorts, .. }) => (conds.clone(), sorts.clone()),
            _ => (Vec::new(), Vec::new()),
        };
        let mut calls = Vec::new();
        for cond in &conds {
            calls.push((".filter".to_string(), vec![self.condition(model, cond, record)?]));
        }
        for sort in &sorts {
            let column = lit(&column_of(app, model, &sort.field));
            calls.push((".order_by".to_string(), vec![format!("col({column}).{}()", if sort.desc { "desc" } else { "asc" })]));
        }
        Some(calls)
    }

    // --------------------------------------------------------- rows

    /// The function that shows records as rows: their key and the fields a
    /// block shows of them, reaching into the records they point to, keyed
    /// as Laravel's `data_set` nests a dotted path.
    fn rows_fn(&mut self, name: &str, model: &str, paths: &[String], with_id: bool) -> String {
        self.records_fn(name, model, paths, with_id, false, &[])
    }

    /// The same, with the page of each record they point to by `links` (a
    /// relation, and the model it points to), where the user may open it:
    /// given the user, when there are any.
    fn linked_rows_fn(&mut self, name: &str, model: &str, paths: &[String], links: &[(String, String)]) -> String {
        self.records_fn(name, model, paths, true, false, links)
    }

    /// The function that gives the values of records a file holds, as the
    /// records hold them, by the same paths.
    fn cells_fn(&mut self, name: &str, model: &str, paths: &[String]) -> String {
        self.records_fn(name, model, paths, false, true, &[])
    }

    /// Records as rows, by their fields' paths: as a page shows them, or,
    /// `raw`, as they hold them.
    fn records_fn(&mut self, name: &str, model: &str, paths: &[String], with_id: bool, raw: bool, links: &[(String, String)]) -> String {
        if self.written.contains(name) {
            return name.to_string();
        }
        let app = self.app;
        let loaded = relations(app, model, paths);
        let mut used = BTreeSet::new();
        let mut loads = String::new();
        for l in &loaded {
            let var = relation_var(l);
            let query = query_of(app, &l.target, &mut used);
            let query = if query.starts_with("on(") {
                loads.push_str(&format!("        let query = {query};\n"));
                "query".to_string()
            } else {
                query
            };
            if l.many {
                loads.push_str("        let keys = records.iter().map(|record| record.id);\n");
                let key = format!("|child| {}", key_of("child", &l.column, l.optional));
                loads.push_str(&call(&format!("let {var} = "), "children", &[query, lit(&l.column), "keys".into(), key], ".await?;", 8));
            } else {
                loads.push_str(&format!("        let keys = records.iter().map(|record| {});\n", key_of("record", &l.column, l.optional)));
                loads.push_str(&call(&format!("let {var} = "), "by_id", &[query, "keys".into(), "|related| related.id".into()], ".await?;", 8));
            }
        }
        // The row as `data_set` builds it: a dotted path nests under its first part.
        enum Node {
            Leaf(String),
            Branch(Vec<(String, String)>),
        }
        let mut tree: Vec<(String, Node)> = Vec::new();
        if with_id {
            tree.push(("id".into(), Node::Leaf("record.id".into())));
        }
        for path in paths {
            let (head, rest) = match path.split_once('.') {
                Some((head, rest)) => (head, Some(rest)),
                None => (path.as_str(), None),
            };
            let relation = loaded.iter().find(|l| l.head == head);
            let Some(rest) = rest else {
                let value = match relation {
                    Some(l) if l.many => format!(
                        "{}.get(&record.id).map_or_else(Vec::new, |found| found.iter().map({}::record).collect())",
                        relation_var(l),
                        l.target
                    ),
                    Some(l) => format!("{}.get(&{}).map({}::record)", relation_var(l), key_of("record", &l.column, l.optional), l.target),
                    None if raw => kept(app, model, head, "record"),
                    None => shown(app, model, head, "record"),
                };
                match tree.iter_mut().find(|(k, _)| k == head) {
                    Some((_, node)) => *node = Node::Leaf(value),
                    None => tree.push((head.to_string(), Node::Leaf(value))),
                }
                continue;
            };
            let value = match relation {
                Some(l) if !l.many && !rest.contains('.') => {
                    let var = relation_var(l);
                    let key = key_of("record", &l.column, l.optional);
                    match file_column(app, &l.target, rest).filter(|_| !raw) {
                        // A file's link is made outside the closure, which can't wait for it.
                        Some(column) => format!("file_link({var}.get(&{key}).and_then(|related| related.{}.as_deref())).await?", field_name(column)),
                        None if raw => format!("{var}.get(&{key}).map(|related| json!({}))", kept(app, &l.target, rest, "related")),
                        None => format!("{var}.get(&{key}).map(|related| json!({}))", shown(app, &l.target, rest, "related")),
                    }
                }
                _ => "null".to_string(),
            };
            match tree.iter_mut().find(|(k, _)| k == head) {
                Some((_, Node::Branch(list))) => list.push((rest.to_string(), value)),
                Some((_, node)) => *node = Node::Branch(vec![(rest.to_string(), value)]),
                None => tree.push((head.to_string(), Node::Branch(vec![(rest.to_string(), value)]))),
            }
        }
        // The page of each record a row points to that it shows by name, where
        // the user may open it: the records are the ones loaded above.
        let mut user = "_user";
        if !links.is_empty() && !raw {
            let mut list: Vec<(String, String)> = Vec::new();
            for (relation, target) in links {
                let value = match loaded.iter().find(|l| l.head == *relation && !l.many) {
                    Some(l) => {
                        let allows = allows(app, target, "show", "user, related");
                        if allows.contains("user") {
                            user = "user";
                        }
                        let route = lit(&super::pages::show_route(target));
                        let key = key_of("record", &l.column, l.optional);
                        format!("{}.get(&{key}).map(|related| {{\n                        record_link({allows}, {route}, related.id)\n                    }})", relation_var(l))
                    }
                    None => "null".to_string(),
                };
                list.push((relation.clone(), value));
            }
            tree.push(("_links".into(), Node::Branch(list)));
            self.for_user.insert(name.to_string());
        }
        let mut row = String::new();
        for (key, node) in &tree {
            match node {
                Node::Leaf(value) => row.push_str(&format!("                {}: {value},\n", lit(key))),
                Node::Branch(list) => {
                    let inner: String = list.iter().map(|(k, v)| format!("                    {}: {v},\n", lit(k))).collect();
                    row.push_str(&format!("                {}: {{\n{inner}                }},\n", lit(key)));
                }
            }
        }
        let what = words(&table_name(model)).to_lowercase();
        let said: Vec<String> = paths.iter().map(|p| p.replace('.', "'s ").replace('_', " ")).collect();
        let about = match (said.is_empty(), raw) {
            (_, true) => format!("Gives {what} as a file holds them: {}.", said.join(", ")),
            (true, _) => format!("Shows {what} by their key."),
            _ => format!("Shows {what} as rows: {}.", said.join(", ")),
        };
        // Given the user, it is given the records for as long as the user.
        let head = if self.for_user.contains(name) {
            format!("fn {name}<'a>(records: &'a [{model}], {user}: Option<&'a User>) -> Loading<'a> {{")
        } else {
            format!("fn {name}(records: &[{model}]) -> Loading<'_> {{")
        };
        let text = format!(
            "\n{}{head}\n    loading(async move {{\n{loads}        let mut rows = Vec::with_capacity(records.len());\n        for record in records {{\n            rows.push(json!({{\n{row}            }}));\n        }}\n        Ok(rows)\n    }})\n}}\n",
            comment(&about, "", "/// ")
        );
        self.push(name, text);
        name.to_string()
    }

    // --------------------------------------------------------- blocks

    /// How a block shows its records: their rows, the address of each one's
    /// page, and what else the user may do to each.
    fn shown(&self, b: &Value, model: &str, rows: &str, can: &[(String, String)], edit: Option<(String, String)>) -> String {
        let mut calls: Vec<(String, Vec<String>)> = Vec::new();
        // Rows that link to the records they point to are shown for the user.
        let start = if self.for_user.contains(rows) { R::call("Shown::for_user", vec![R::atom(rows), R::atom("user")]) } else { R::call("Shown::new", vec![R::atom(rows)]) };
        if let Some(link) = b.get("link").and_then(Value::as_str) {
            if has_policy(self.app, model, "show") {
                calls.push((".link".into(), vec![lit(&format!("highlevel.{}.show", table_name(link))), allows_each(self.app, model, "show", true)]));
            }
        }
        for (key, allows) in can {
            calls.push((".can".into(), vec![lit(key), allows.clone()]));
        }
        if let Some((to, values)) = edit {
            calls.push((".edit".into(), vec![lit(&to), allows_each(self.app, model, "update", true), values]));
        }
        let mut shown = start;
        for (name, args) in &calls {
            shown = shown.method(name.trim_start_matches('.'), args.iter().map(|arg| R::atom(arg.clone())).collect());
        }
        assigned("let shown =", &shown, ";", 4)
    }

    /// The range a block covers: the page's control, for one that follows it;
    /// what the user picked from its own menu, for one with a menu; or its
    /// own. The line that reads it, and what is passed.
    fn span(page: &PageInfo, b: &Value) -> (String, String) {
        let own = texts_of(&b["ranges"]);
        match s(b, "range") {
            "page" => {
                let start = lit(page.range.as_deref().unwrap_or("30d"));
                let head = format!("    let span = range(asked, {start}, ");
                (format!("{head}{});\n", texts(&page.ranges, 4, head.len(), ");")), "&span".into())
            }
            r if !own.is_empty() => {
                let head = format!("    let span = pick(asked, {}, {}, ", lit(s(b, "id")), lit(r));
                (format!("{head}{});\n", texts(&own, 4, head.len(), ");")), "&span".into())
            }
            "" => (String::new(), lit("all")),
            r => (String::new(), lit(r)),
        }
    }

    /// A block that reads records: its function, and what it is given.
    fn block(&mut self, page: &PageInfo, place: &Place, b: &Value) {
        let app = self.app;
        let kind = s(b, "type");
        if kind == "table" {
            self.table(page, place, b);
            return;
        }
        let id = s(b, "id");
        let model = s(b, "model").to_string();
        let name = block_fn(place, id);
        let record = page.record();
        let params = Params::of(page);
        let date = column_of(app, &model, s(b, "date"));
        let what = b.get("title").or_else(|| b.get("label")).and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| words(id));
        let many = words(&table_name(&model)).to_lowercase();
        let sorted = matches!(kind, "list" | "timeline" | "kanban");
        let (span_line, span) = Self::span(page, b);
        let mut body = String::new();
        let narrowed = self.narrowing(&model, b.get("where"), if sorted { b.get("sort") } else { None }, record);
        let (about, fname, args) = match kind {
            "stat" | "progress" => {
                let m = measure(app, &model, s(b, "measure"));
                let about = format!("{what}: {} of {many}.", m.replace(':', " of ").replace("count", "how many there are"));
                if kind == "stat" {
                    let args = vec!["query".into(), lit(&m), lit(&date), span, (b["compare"] == json!(true)).to_string(), (b["trend"] == json!(true)).to_string()];
                    (about, "stat", args)
                } else {
                    let target = format!("json!({})", number(b.get("target").unwrap_or(&json!(100))));
                    (about, "progress", vec!["query".into(), lit(&m), lit(&date), span, target])
                }
            }
            "chart" if s(b, "by") == "date" => {
                let m = measure(app, &model, s(b, "measure"));
                let (series, values) = match b.get("series_column").and_then(Value::as_str) {
                    Some(column) => (lit(column), texts_of(&b["series_values"])),
                    None => (lit(""), Vec::new()),
                };
                let args = vec!["query".into(), lit(&m), lit(&column_of(app, &model, s(b, "x"))), span, series, texts(&values, 8, 8, ",")];
                (format!("{what}: by {}.", words(s(b, "x")).to_lowercase()), "over_time", args)
            }
            "chart" => {
                let m = measure(app, &model, s(b, "measure"));
                let labels = match b.get("x_target").and_then(Value::as_str) {
                    Some(target) => {
                        let (connection, table) = table_of(app, target);
                        format!("Some(Labels::new({}, {}, {}))", lit(&table), lit(&connection), lit(s(b, "x_label")))
                    }
                    None => "None".to_string(),
                };
                let args = vec![
                    "query".into(),
                    lit(&m),
                    lit(s(b, "x_column")),
                    lit(s(b, "x_kind")),
                    texts(&texts_of(&b["x_values"]), 8, 8, ","),
                    labels,
                    lit(&column_of(app, &model, "created_at")),
                    span,
                ];
                (format!("{what}: by {}.", words(s(b, "x")).to_lowercase()), "by_field", args)
            }
            "list" | "timeline" => {
                let mut columns: Vec<String> = Vec::new();
                for key in ["show", "description", "meta", "badge", "date"] {
                    if let Some(k) = b.get(key).and_then(|c| c.get("key")).and_then(Value::as_str) {
                        columns.push(k.to_string());
                    }
                }
                let rows = self.linked_rows_fn(&format!("{name}_rows"), &model, &columns, &super::pages::row_links(app, &model, b));
                body.push_str(&self.shown(b, &model, &rows, &[], None));
                (format!("{what}: the latest {many}."), "rows_of", vec!["query".into(), number(&b["limit"]), "&shown".into()])
            }
            "kanban" => {
                let columns = keys(b.get("card"));
                let rows = self.linked_rows_fn(&format!("{name}_rows"), &model, &columns, &super::pages::row_links(app, &model, b));
                body.push_str(&self.shown(b, &model, &rows, &[], None));
                let movable = if b["movable"] == json!(true) { allows_each(self.app, &model, "update", true) } else { format!("|_: &{model}| false") };
                let args = vec![
                    "query".into(),
                    lit(s(b, "column")),
                    texts(&texts_of(&b["values"]), 8, 8, ","),
                    number(&b["limit"]),
                    "&shown".into(),
                    movable,
                ];
                (format!("{what}: {many} in a lane for each {}.", words(s(b, "group")).to_lowercase()), "board", args)
            }
            _ => return,
        };
        let hidden = allows(self.app, &model, "list", "user");
        let text = match narrowed {
            Some(calls) if hidden != "false" => {
                let start = query_of(app, &model, &mut BTreeSet::new());
                let query = format!("    let query = {};\n", chain(&start, &calls, 4, "let query = ", ";"));
                let read = call("let read = ", fname, &args, ".await?;", 4);
                let span_line = if matches!(kind, "stat" | "progress" | "chart") { span_line.as_str() } else { "" };
                let code = format!("    if !{hidden} {{\n        return Ok(None);\n    }}\n{query}{span_line}{body}{read}    Ok(Some(read))\n");
                let head = signature(&format!("async fn {name}"), &params.list(&code), "laravel::Result<Option<Value>>");
                format!("\n{}{head}\n{code}}}\n", comment(&upper_start(&about), "", "/// "))
            }
            // A block the user may never see, or whose conditions Rust can't say yet, reads nothing.
            _ => {
                let head = signature(&format!("async fn {name}"), &params.list(""), "laravel::Result<Option<Value>>");
                format!("\n{}{head}\n    Ok(None)\n}}\n", comment(&upper_start(&about), "", "/// "))
            }
        };
        self.push(&name, text);
    }

    /// A table's spec, how its views narrow its rows, its rows and what can
    /// be done to them.
    fn table(&mut self, page: &PageInfo, place: &Place, b: &Value) {
        let app = self.app;
        let id = s(b, "id");
        let model = s(b, "model").to_string();
        let name = block_fn(place, id);
        let record = page.record();
        let params = Params::of(page);
        let what = b.get("title").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| words(id));
        let many = words(&table_name(&model)).to_lowercase();
        let e = app.entity(&model);
        let spec_name = name.to_uppercase();

        // How it searches: a field of its own, or of the records one points to or has.
        let mut search = Vec::new();
        for path in texts_of(&b["search"]) {
            match path.split_once('.') {
                None => search.push(format!("Searched::own({})", lit(&column_of(app, &model, &path)))),
                Some((head, field)) => {
                    let Some(f) = e.and_then(|e| e.field(head)) else { continue };
                    let target = f.target.clone().unwrap_or_default();
                    let (_, table) = table_of(app, &target);
                    let column = column_of(app, &target, field);
                    if f.kind == "belongs_to" {
                        let key = f.column.as_deref().unwrap_or_default();
                        search.push(format!("Searched::through({}, {}, {}, \"id\")", lit(&column), lit(&table), lit(key)));
                    } else if f.kind == "has_many" {
                        let back = app
                            .entity(&target)
                            .and_then(|t| t.fields.iter().find(|g| g.kind == "belongs_to" && g.target.as_deref() == Some(model.as_str())))
                            .and_then(|g| g.column.clone())
                            .unwrap_or_default();
                        search.push(format!("Searched::through({}, {}, \"id\", {})", lit(&column), lit(&table), lit(&back)));
                    }
                }
            }
        }
        let filters: Vec<String> = b["filters"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|f| {
                let head = format!("Filter::new({}, {}, {}, ", lit(s(f, "name")), lit(s(f, "column")), lit(s(f, "kind")));
                format!("{head}{})", texts(&texts_of(&f["values"]), 8, 8 + head.len(), "),"))
            })
            .collect();
        let sorts: Vec<String> = b["columns"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| Some(format!("({}, {})", lit(c["key"].as_str()?), lit(c.get("sort")?.as_str()?))))
            .collect();
        let sort = {
            let given = s(b, "sort");
            let desc = given.starts_with('-');
            format!("{}{}", if desc { "-" } else { "" }, column_of(app, &model, given.trim_start_matches('-')))
        };
        let groups: Vec<String> = b["groups"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|g| format!("Grouping::new({}, {}, {})", lit(s(g, "name")), lit(s(g, "column")), lit(s(g, "kind"))))
            .collect();
        let summaries: Vec<String> = b["columns"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| Some(format!("Summary::new({}, {}, {})", lit(s(c, "key")), lit(c.get("summary")?.as_str()?), lit(&column_of(app, &model, s(c, "key"))))))
            .collect();
        let views: Vec<(String, Option<Vec<(String, Vec<String>)>>)> =
            b["views"].as_array().into_iter().flatten().map(|v| (s(v, "key").to_string(), self.narrowing(&model, v.get("where"), None, record))).collect();
        let sizes: Vec<String> = b["page_sizes"].as_array().into_iter().flatten().map(number).collect();

        let mut fields: Vec<String> = Vec::new();
        let field = |fields: &mut Vec<String>, key: &str, items: &[String]| {
            if !items.is_empty() {
                let head = format!("    {key}: &");
                fields.push(format!("{head}{}", array(items, 4, head.len(), ",")));
            }
        };
        field(&mut fields, "search", &search);
        field(&mut fields, "filters", &filters);
        let keys: Vec<String> = views.iter().map(|(key, _)| lit(key)).collect();
        field(&mut fields, "views", &keys);
        field(&mut fields, "sorts", &sorts);
        if sizes != ["10", "25", "50", "100"] && !sizes.is_empty() {
            field(&mut fields, "sizes", &sizes);
        }
        field(&mut fields, "groups", &groups);
        if let Some(group) = b["group"].as_str() {
            fields.push(format!("    group: {}", lit(group)));
        }
        field(&mut fields, "summaries", &summaries);
        let start = format!("TableBlock::new({}, {}, {})", lit(id), lit(&sort), number(&b["per_page"]));
        let spec = if fields.is_empty() {
            format!("static {spec_name}: TableBlock = {start};\n")
        } else {
            format!("static {spec_name}: TableBlock = TableBlock {{\n{}    ..{start}\n}};\n", fields.iter().map(|f| format!("{f},\n")).collect::<String>())
        };
        self.push(&spec_name, format!("\n/// How the {id} table searches, filters, sorts, pages and groups {many}.\n{spec}"));

        // How each view narrows the rows, given what the page holds.
        let readable = views.iter().all(|(_, calls)| calls.is_some());
        let views_arg = if views.is_empty() {
            "&no_views".to_string()
        } else {
            let views_name = format!("{name}_views");
            let mut arms = String::new();
            for (key, calls) in &views {
                let head = format!("{} => ", lit(key));
                let narrowed = chain("query", calls.as_deref().unwrap_or_default(), 8, &head, ",");
                arms.push_str(&format!("        {} => {narrowed},\n", lit(key)));
            }
            let mut extra = Vec::new();
            if says(&arms, "user", None) {
                extra.push(("user", "Option<&User>".to_string()));
            }
            if let Some(m) = record.filter(|_| says(&arms, "record", None)) {
                extra.push(("record", format!("&{m}")));
            }
            let mut list = vec![format!("query: Builder<{model}>"), "view: &str".to_string()];
            list.extend(extra.iter().map(|(n, t)| format!("{n}: {t}")));
            let head = signature(&format!("fn {views_name}"), &list, &format!("Builder<{model}>"));
            self.push(
                &views_name,
                format!("\n/// How each view of the {id} table narrows its rows.\n{head}\n    match view {{\n{arms}        _ => query,\n    }}\n}}\n"),
            );
            if extra.is_empty() {
                format!("&{views_name}")
            } else {
                let passed: Vec<&str> = extra.iter().map(|(n, _)| *n).collect();
                format!("&|query: Builder<{model}>, view: &str| {views_name}(query, view, {})", passed.join(", "))
            }
        };

        // What can be done to its rows, each as the policy allows, row by row.
        let mut can: Vec<(String, String)> = Vec::new();
        let endpoints = controller_of(app, &model).map(|c| c.endpoints.clone()).unwrap_or_default();
        for a in b["actions"].as_array().into_iter().flatten() {
            let key = s(a, "key");
            match s(a, "kind") {
                "delete" => can.push((key.to_string(), allows_each(self.app, &model, "delete", true))),
                "endpoint" => {
                    let Some(ep) = endpoints.iter().find(|e| e.name == key) else { continue };
                    if app.action(&ep.action).is_none() {
                        continue;
                    }
                    can.push((key.to_string(), allows_each(self.app, &model, &ep.name, ep.on == "record")));
                }
                _ => {}
            }
        }
        if b["columns"].as_array().into_iter().flatten().any(|c| c["editable"] == json!(true)) && !can.iter().any(|(k, _)| k == "update") {
            can.push(("update".to_string(), allows_each(self.app, &model, "update", true)));
        }
        // A row of a relation is changed in a dialog: where its form is sent, and what it starts with.
        let edit = b["edit"]["fields"].as_array().map(|fields| {
            let columns: Vec<String> = fields.iter().filter_map(|f| f.get("name").and_then(Value::as_str).map(str::to_string)).collect();
            let values = self.rows_fn(&format!("{name}_values"), &model, &columns, false);
            (format!("highlevel.{}.update", table_name(&model)), values)
        });
        let rows = self.linked_rows_fn(&format!("{name}_rows"), &model, &table_paths(b), &super::pages::row_links(app, &model, b));
        let shown = self.shown(b, &model, &rows, &can, edit);

        let hidden = allows(self.app, &model, "list", "user");
        let about = format!("{}: a page of {many}, as the user searches, filters, sorts and groups it.", upper_start(&what));
        let narrowed = self.narrowing(&model, b.get("where"), None, record);
        // What else can be done to its rows: acted on, downloaded, made from a file.
        let start = narrowed.as_ref().filter(|_| readable).map(|calls| {
            let start = query_of(app, &model, &mut BTreeSet::new());
            format!("    let query = {};\n", chain(&start, calls, 4, "let query = ", ";"))
        });
        self.table_acts(page, b, &name, &spec_name, start.as_deref(), &views_arg);
        let text = match narrowed {
            Some(calls) if hidden != "false" && readable => {
                let start = query_of(app, &model, &mut BTreeSet::new());
                let query = format!("    let query = {};\n", chain(&start, &calls, 4, "let query = ", ";"));
                let args = vec!["query".into(), format!("&{spec_name}"), views_arg, "&shown".into(), "asked".into()];
                let read = call("let read = ", "read_table", &args, ".await?;", 4);
                let code = format!("    if !{hidden} {{\n        return Ok(None);\n    }}\n{query}{shown}{read}    Ok(Some(read))\n");
                let head = signature(&format!("async fn {name}"), &params.list(&code), "laravel::Result<Option<Value>>");
                format!("\n{}{head}\n{code}}}\n", comment(&about, "", "/// "))
            }
            _ => {
                let head = signature(&format!("async fn {name}"), &params.list(""), "laravel::Result<Option<Value>>");
                format!("\n{}{head}\n    Ok(None)\n}}\n", comment(&about, "", "/// "))
            }
        };
        self.push(&name, text);
    }

    // --------------------------------------------------------- links

    /// The links of a header's buttons: an address, a form's target, or
    /// nothing when the user may not use it.
    fn button_links(&self, page: &PageInfo, b: &Value, links: &mut Vec<(String, (String, Vec<String>))>) {
        let id = s(b, "id");
        for button in b["buttons"].as_array().into_iter().flatten() {
            let key = format!("{id}.{}", s(button, "key"));
            let model = s(button, "model").to_string();
            let table = table_name(&model);
            let value = match s(button, "kind") {
                "create" => ("link".to_string(), vec![allows(self.app, &model, "create", "user.as_ref()"), lit(&format!("highlevel.{table}.create")), "&[]".into()]),
                "delete" if page.record().is_some() => (
                    "target".to_string(),
                    vec![allows(self.app, &model, "delete", "user.as_ref(), &record"), lit("delete"), lit(&format!("highlevel.{table}.destroy")), "&[(\"record\", &id)]".into()],
                ),
                "endpoint" => self.endpoint_target(page, button),
                "link" => {
                    let to = s(button, "to");
                    match to.strip_prefix("page:") {
                        Some(name) => ("route_link".to_string(), vec![lit(&format!("highlevel.pages.{}", snake(name))), "&[]".into()]),
                        None => (String::new(), vec![lit(to)]),
                    }
                }
                _ => continue,
            };
            links.push((key, value));
        }
    }

    fn endpoint_target(&self, page: &PageInfo, e: &Value) -> (String, Vec<String>) {
        let model = s(e, "model").to_string();
        let name = s(e, "endpoint");
        let route = lit(&format!("highlevel.{}.{name}", table_name(&model)));
        if s(e, "on") == "record" && page.record().is_some() {
            ("target".into(), vec![allows(self.app, &model, name, "user.as_ref(), &record"), lit("post"), route, "&[(\"record\", &id)]".into()])
        } else {
            ("target".into(), vec![allows(self.app, &model, name, "user.as_ref()"), lit("post"), route, "&[]".into()])
        }
    }

    /// A form's target and what it starts with.
    fn form(&self, b: &Value) -> (String, Vec<String>) {
        let app = self.app;
        let model = s(b, "model").to_string();
        let table = table_name(&model);
        let fields: Vec<&Value> = b["fields"].as_array().into_iter().flatten().collect();
        if s(b, "mode") == "update" {
            let values: Vec<(String, String)> = fields.iter().map(|f| (s(f, "name").to_string(), shown(app, &model, s(f, "name"), "record"))).collect();
            (
                "form".into(),
                vec![
                    allows(self.app, &model, "update", "user.as_ref(), &record"),
                    lit("patch"),
                    object(&values, 12),
                    lit(&format!("highlevel.{table}.update")),
                    "&[(\"record\", &id)]".into(),
                ],
            )
        } else {
            // A record that belongs to a user starts out as the signed-in user's.
            let mine: Vec<(String, String)> =
                fields.iter().filter(|f| s(f, "options") == USER).map(|f| (s(f, "name").to_string(), "user.as_ref().map(|user| user.id)".to_string())).collect();
            let values = if mine.is_empty() { "Value::Null".to_string() } else { object(&mine, 12) };
            ("form".into(), vec![allows(self.app, &model, "create", "user.as_ref()"), lit("post"), values, lit(&format!("highlevel.{table}.store")), "&[]".into()])
        }
    }

    // --------------------------------------------------------- a page

    /// The lines that open a handler of a page: the user, the record of a
    /// record's page (none is 404), and whether the user may open it.
    fn opening(&self, page: &PageInfo) -> String {
        let app = self.app;
        let mut out = String::from("    let user: Option<User> = request.user().await?;\n");
        let gate = match (page.view.as_str(), page.model.as_deref()) {
            ("list", Some(m)) => allows(self.app, m, "list", "user.as_ref()"),
            ("create", Some(m)) => allows(self.app, m, "create", "user.as_ref()"),
            ("record", Some(m)) => {
                let shows = controller_of(app, m).is_some_and(|c| c.operations.iter().any(|o| o == "show"));
                allows(self.app, m, if shows { "show" } else { "update" }, "user.as_ref(), &record")
            }
            _ => format!("policies::{}(user.as_ref())", opens_fn(page)),
        };
        if let Some(m) = page.record() {
            let query = query_of(app, m, &mut BTreeSet::new());
            out.push_str(&format!(
                "    let (key, written) = path_key(&request);\n    let Some(record) = {query}.find(key).await? else {{\n        return Ok(missing({}, &written));\n    }};\n",
                lit(m)
            ));
        }
        out.push_str(&format!("    if !{gate} {{\n        return Ok(forbidden());\n    }}\n"));
        out
    }

    /// A page's handlers and functions.
    fn page(&mut self, page: &PageInfo, place: &Place) {
        let app = self.app;
        let server: Vec<&Value> = page.server_blocks();
        let params = Params::of(page);
        let record = params.record.clone();
        let opening = self.opening(page);

        // Links and forms, decided as the page is drawn.
        let mut links: Vec<(String, (String, Vec<String>))> = Vec::new();
        let mut forms: Vec<(String, (String, Vec<String>))> = Vec::new();
        let route_of = |what: &str, id: &str| -> (String, Vec<String>) {
            let mut given = Vec::new();
            if record.is_some() {
                given.push("(\"record\", &id)".to_string());
            }
            given.push(format!("(\"block\", {})", lit(id)));
            ("route_link".into(), vec![lit(&format!("{}.{what}", place.route)), format!("&[{}]", given.join(", "))])
        };
        for b in page.all_blocks() {
            let id = s(b, "id");
            match s(b, "type") {
                "header" => self.button_links(page, b, &mut links),
                "form" => forms.push((id.to_string(), self.form(b))),
                "action" => forms.push((id.to_string(), self.endpoint_target(page, b))),
                _ => {}
            }
            if component(s(b, "type")).is_some_and(|c| c.server) {
                links.push((format!("{id}.data"), route_of("data", id)));
            }
        }
        for b in server.iter().filter(|b| s(b, "type") == "kanban" && b["movable"] == json!(true)) {
            links.push((format!("{}.move", s(b, "id")), route_of("move", s(b, "id"))));
        }
        for b in server.iter().filter(|b| super::pages::acts(b)) {
            links.push((format!("{}.act", s(b, "id")), route_of("act", s(b, "id"))));
        }
        for b in server.iter().filter(|b| super::pages::imports(b)) {
            let (_, args) = route_of("import", s(b, "id"));
            let mut args = args;
            args.insert(0, allows(self.app, s(b, "model"), "create", "user.as_ref()"));
            links.push((format!("{}.import", s(b, "id")), ("link".into(), args)));
        }
        for b in server.iter().filter(|b| super::pages::exports(b)) {
            links.push((format!("{}.export", s(b, "id")), route_of("export", s(b, "id"))));
        }
        // A table with nothing in it offers to make the first record, when the user may.
        for b in server.iter().filter(|b| s(b, "type") == "table" && b["create"] == json!(true)) {
            let model = s(b, "model").to_string();
            let table = table_name(&model);
            let may = allows(app, &model, "create", "user.as_ref()");
            links.push((format!("{}.create", s(b, "id")), ("link".into(), vec![may.clone(), lit(&format!("highlevel.{table}.create")), "&[]".into()])));
            // A relation's table makes one in a dialog, sent where the model's own form is.
            if b["form"].is_object() {
                links.push((format!("{}.store", s(b, "id")), ("link".into(), vec![may, lit(&format!("highlevel.{table}.store")), "&[]".into()])));
            }
        }
        for m in super::pages::option_models(page) {
            links.push((format!("options.{m}"), ("route_link".into(), vec![lit("highlevel.options"), format!("&[(\"model\", {})]", lit(&snake(&m)))])));
        }

        // The page.
        let mut body = opening.clone();
        let mut props: Vec<&str> = Vec::new();
        if let Some(m) = &record {
            let rows = self.linked_rows_fn(&format!("{}_rows", own(place, "record")), m, &record_columns(page), &super::pages::record_links(self.app, page));
            if self.for_user.contains(&rows) {
                body.push_str(&format!("    let shown = one_for(&record, {rows}, user.as_ref()).await?;\n"));
            } else {
                body.push_str(&format!("    let shown = one(&record, {rows}).await?;\n"));
            }
            props.push("record => shown");
        }
        let entries = |list: &[(String, (String, Vec<String>))]| -> String {
            let mut out = String::new();
            for (key, (name, args)) in list {
                let head = format!("        {}: ", lit(key));
                let value = if name.is_empty() { args.join(", ") } else { invoke(name, args, 8, head.len(), 1) };
                out.push_str(&format!("{head}{value},\n"));
            }
            out
        };
        let links_text = entries(&links);
        let forms_text = entries(&forms);
        if record.is_some() && (links_text.contains("&id") || forms_text.contains("&id")) {
            body.push_str("    let id = record.id.to_string();\n");
        }
        // A page with no links has them as an empty list, as PHP writes an empty array.
        if links.is_empty() {
            body.push_str("    let links = json!([]);\n");
        } else {
            body.push_str(&format!("    let links = json!({{\n{links_text}    }});\n"));
        }
        props.push("links => links");
        if !forms.is_empty() {
            body.push_str(&format!("    let forms = json!({{\n{forms_text}    }});\n"));
            props.push("forms => forms");
        }
        let blocks = own(place, "blocks");
        let block = own(place, "block");
        if !server.is_empty() {
            body.push_str("    let asked = asked(&request);\n");
            body.push_str(&format!("    let data = inertia::defer(move || async move {{ {blocks}({}).await }});\n", params.given()));
            props.push("data => data");
        }
        body.push_str(&format!(
            "    let props = props! {{ {} }};\n    Ok(inertia::render({}, props).into_response())\n",
            props.join(", "),
            lit(&place.page)
        ));
        let doc = match page.view.as_str() {
            "list" => format!("The table of {}, and what else its page shows.", words(&table_name(page.model.as_deref().unwrap_or_default())).to_lowercase()),
            "create" => format!("The form for a new {}.", lower(page.model.as_deref().unwrap_or_default())),
            "record" => format!("One {}: what it is, and what can be done to it.", lower(page.model.as_deref().unwrap_or_default())),
            _ => format!("{}: {} blocks.", page.title, page.all_blocks().len()),
        };
        let render = place.render.clone();
        self.push(
            &render,
            format!("\n{}pub async fn {render}(request: Request) -> laravel::Result<Response> {{\n{body}}}\n", comment(&doc, "", "/// ")),
        );

        if !server.is_empty() {
            let args = params.args();
            let given: Vec<R> = args.split(", ").map(R::atom).collect();
            let blocks_read: Vec<R> = server
                .iter()
                .map(|b| R::call("", vec![R::atom(lit(s(b, "id"))), R::call(block_fn(place, s(b, "id")), given.clone()).awaited()]))
                .collect();
            let painted = R::call("Ok", vec![R::call("first_paint", vec![R::Macro("vec".into(), blocks_read)])]);
            let head = signature(&format!("async fn {blocks}"), &params.list("asked user record"), "laravel::Result<Value>");
            self.push(
                &blocks,
                format!("\n/// What every block that reads records shows, for the page's first paint.\n{head}\n{}}}\n", statement(&painted, "", 4)),
            );
            let cases: String = server.iter().map(|b| format!("        {} => {}({args}).await,\n", lit(s(b, "id")), block_fn(place, s(b, "id")))).collect();
            let mut list = params.list("asked user record");
            list.push("id: &str".to_string());
            let head = signature(&format!("async fn {block}"), &list, "laravel::Result<Option<Value>>");
            self.push(
                &block,
                format!("\n/// One block of the page that reads records, by its id.\n{head}\n    match id {{\n{cases}        _ => Err(no_block()),\n    }}\n}}\n"),
            );
            let data = own(place, "data");
            let mut passed: Vec<String> = params.given().split(", ").map(str::to_string).collect();
            passed.push("&id".to_string());
            let read = invoke(&block, &passed, 4, "    page_answer(".len(), ".await)".len());
            self.push(
                &data,
                format!(
                    "\n/// One block's records again, as JSON: when the user searches, sorts, pages or sets the range.\npub async fn {data}(request: Request) -> laravel::Result<Response> {{\n{opening}    let asked = asked(&request);\n    let id = path_param(&request, \"block\");\n    page_answer({read}.await)\n}}\n"
                ),
            );
        }
        for b in &server {
            self.block(page, place, b);
        }
        for b in server.iter().filter(|b| s(b, "type") == "kanban" && b["movable"] == json!(true)) {
            self.board_move(page, place, b);
        }
        self.handlers(page, place, &server, &opening);
    }

    // --------------------------------------------------------- forms sent

    /// The handlers a model's forms are sent to, as the API's rules and
    /// policies take them, answered with a toast and a redirect.
    fn screen(&mut self, c: &ControllerInfo, record_page: bool) {
        let app = self.app;
        let Some(e) = app.entity(&c.entity) else { return };
        let name = e.name.as_str();
        let one = words(name);
        let lower_one = one.to_lowercase();
        let a_one = a_word(&lower_one);
        let has = |op: &str| c.operations.iter().any(|o| o == op);
        let key = table_name(name);
        let query = query_of(app, name, &mut BTreeSet::new());
        let after_write = if record_page {
            format!("go_to({}, &[(\"record\", &id)])", lit(&format!("highlevel.{key}.show")))
        } else if has("list") {
            format!("go_to({}, &[])", lit(&format!("highlevel.{key}.index")))
        } else {
            "Redirect::back()".to_string()
        };
        let request_fields = |op: &str| -> Vec<&FieldInfo> {
            c.requests
                .get(op)
                .and_then(|r| app.requests.iter().find(|q| q.api == c.api && &q.name == r))
                .map(|q| q.fields.iter().filter_map(|f| e.field(f)).collect())
                .unwrap_or_default()
        };
        let checked = |rules: &str| {
            format!(
                "    let sent = sent(&mut request).await?;\n    let (passed, wrong) = check(&Database, {rules}, &sent).await?;\n    if let Some(wrong) = wrong {{\n        return send_back(&request, &wrong);\n    }}\n"
            )
        };
        let gate = |op: &str, args: &str| format!("    if !{} {{\n        return Ok(forbidden());\n    }}\n", allows(app, name, op, args));
        let find = |mutable: bool| {
            format!(
                "    let (key, written) = path_key(&request);\n    let Some({}record) = {query}.find(key).await? else {{\n        return Ok(missing({}, &written));\n    }};\n",
                if mutable { "mut " } else { "" },
                lit(name)
            )
        };
        let then = |message: &str| {
            let id = if after_write.contains("&id") { "    let id = record.id.to_string();\n" } else { "" };
            format!("{id}    let then = {after_write};\n    done(Some(&sent), {}, then)\n", lit(message))
        };
        let user = "    let user: Option<User> = request.user().await?;\n";
        let mut used = BTreeSet::new();

        if has("create") {
            let checks: Vec<GoRule> = request_fields("create").iter().filter_map(|f| field_rule(app, e, f, false)).collect();
            self.rules.push_str(&rules_static("STORE_RULES", &format!("What a new {lower_one} must be sent with."), &checks, &mut self.ruled));
            // The record made is kept only where the redirect goes to its page.
            let kept = if after_write.contains("&id") { "let record = " } else { "" };
            let create = if query.starts_with("on(") {
                format!("    let create = {query}.create();\n    {kept}{name}::filled(create, &passed.values).await?;\n")
            } else {
                format!("    {kept}{name}::filled({name}::create(), &passed.values).await?;\n")
            };
            let body = format!(
                "{user}{}{}{}{create}{}",
                gate("create", "user.as_ref()"),
                checked("&STORE_RULES"),
                kept_files(e, &mut used),
                then(&format!("{one} created."))
            );
            self.push(
                "store",
                format!("\n/// Keeps a new {lower_one}: its policy and its rules are the API's.\npub async fn store(mut request: Request) -> laravel::Result<Response> {{\n{body}}}\n"),
            );
        }
        if has("update") {
            let checks: Vec<GoRule> = request_fields("update").iter().filter_map(|f| field_rule(app, e, f, true)).collect();
            let rules = if checks.iter().any(|r| r.unique.is_some()) {
                let about = format!("What {a_one} may be changed with; `except` is its id, which may keep its own values.");
                self.rules.push_str(&rules_fn("update_rules", &about, &checks, &mut self.ruled));
                "&update_rules(record.id)"
            } else {
                self.rules.push_str(&rules_static("UPDATE_RULES", &format!("What {a_one} may be changed with."), &checks, &mut self.ruled));
                "&UPDATE_RULES"
            };
            let body = format!(
                "{user}{}{}{}{}    // Only what differs is written, and only then is the record's time changed.\n    {name}::changed(record.update(), &passed.values).await?;\n{}",
                find(true),
                gate("update", "user.as_ref(), &record"),
                checked(rules),
                kept_files(e, &mut used),
                then(&format!("{one} saved."))
            );
            self.push(
                "update",
                format!("\n/// Changes {a_one}: its policy and its rules are the API's.\npub async fn update(mut request: Request) -> laravel::Result<Response> {{\n{body}}}\n"),
            );
        }
        if has("delete") {
            let away = if has("list") { format!("go_to({}, &[])", lit(&format!("highlevel.{key}.index"))) } else { "go_to(\"dashboard\", &[])".to_string() };
            let body = format!(
                "{user}{}{}    record.delete().await?;\n    let then = {away};\n    done(None, {}, then)\n",
                find(false),
                gate("delete", "user.as_ref(), &record"),
                lit(&format!("{one} deleted."))
            );
            self.push("destroy", format!("\n/// Deletes {a_one}.\npub async fn destroy(request: Request) -> laravel::Result<Response> {{\n{body}}}\n"));
        }
        self.endpoints(c, record_page);
    }
}

/// The column of an entity's field that holds a file, if it is one.
fn file_column<'a>(app: &'a AppManifest, entity: &str, field: &str) -> Option<&'a str> {
    let f = app.entity(entity).and_then(|e| field_by(e, field))?;
    if f.is_file() {
        f.column.as_deref()
    } else {
        None
    }
}

/// A value of a record as a page shows it, read from `recv`: a moment as an
/// ISO 8601 date, a file as its link.
fn shown(app: &AppManifest, entity: &str, field: &str, recv: &str) -> String {
    if entity == USER {
        return match field {
            "id" | "name" | "email" => format!("{recv}.{field}"),
            "created_at" | "updated_at" | "email_verified_at" => format!("shown_moment({recv}.{field})"),
            "role" if app.uses_roles() => format!("{recv}.role"),
            _ => "null".to_string(),
        };
    }
    match field {
        "id" => return format!("{recv}.id"),
        "created_at" | "updated_at" => return format!("shown_moment({recv}.{field})"),
        _ => {}
    }
    let Some(f) = app.entity(entity).and_then(|e| field_by(e, field)) else { return "null".to_string() };
    let Some(column) = f.column.as_deref() else { return "null".to_string() };
    let value = format!("{recv}.{}", field_name(column));
    match f.kind.as_str() {
        "file" | "image" => format!("file_link({value}.as_deref()).await?"),
        "date" => format!("shown_day({value})"),
        "datetime" => format!("shown_moment({value})"),
        _ => value,
    }
}

/// A value of a record as it holds it, read from `recv`, for a file to write.
fn kept(app: &AppManifest, entity: &str, field: &str, recv: &str) -> String {
    if entity == USER {
        return match field {
            "id" | "name" | "email" | "created_at" | "updated_at" | "email_verified_at" => format!("{recv}.{field}"),
            "role" if app.uses_roles() => format!("{recv}.role"),
            _ => "null".to_string(),
        };
    }
    if matches!(field, "id" | "created_at" | "updated_at") {
        return format!("{recv}.{field}");
    }
    match app.entity(entity).and_then(|e| field_by(e, field)).and_then(|f| f.column.as_deref()) {
        Some(column) => format!("{recv}.{}", field_name(column)),
        None => "null".to_string(),
    }
}

// ------------------------------------------------------------- the files

/// The models whose pages the app serves, as `screens` serves them.
fn served(app: &AppManifest) -> Vec<&ControllerInfo> {
    let Some(ui) = &app.ui else { return Vec::new() };
    app.controllers.iter().filter(|c| c.api == ui.api && app.entity(&c.entity).is_some()).collect()
}

fn has_record_page(c: &ControllerInfo) -> bool {
    c.operations.iter().any(|o| o == "show" || o == "update")
}

/// Whether the app has pages of its own, which a policy lets users open.
pub(super) fn opens_pages(app: &AppManifest) -> bool {
    app.ui.is_some() && app.pages.iter().any(PageInfo::is_custom)
}

/// The handler of a route of the pages, by the module of `web` it is in and
/// its function; nothing for a route not served yet.
fn handler_of(app: &AppManifest, r: &WebRoute) -> Option<(String, String)> {
    if r.name == "options" {
        return Some(("web".into(), "options".into()));
    }
    let method = r.method.as_deref()?;
    if let Some(page) = app.pages.iter().filter(|p| p.is_custom()).find(|p| r.name == format!("pages.{}", snake(&p.name)) || r.name.starts_with(&format!("pages.{}.", snake(&p.name)))) {
        let func = match method {
            "show" | "data" => method.to_string(),
            "move" | "act" | "import" | "export" => acts::handler_name("", method),
            _ => return None,
        };
        return Some((format!("pages::{}", page_module(page)), func));
    }
    let (key, _) = r.name.split_once('.')?;
    let c = served(app).into_iter().find(|c| table_name(&c.entity) == key)?;
    // An endpoint its action serves, by the handler named for it.
    if let Some(e) = c.endpoints.iter().find(|e| r.name == format!("{key}.{}", e.name) && app.action(&e.action).is_some()) {
        return Some((key.to_string(), endpoints::handler_name(&e.name)));
    }
    let has_page = |view: &str| app.pages.iter().any(|p| p.model.as_deref() == Some(c.entity.as_str()) && p.view == view);
    let served = match method {
        "index" => has_page("list"),
        "create" => has_page("create"),
        "show" => has_page("record"),
        "store" | "update" | "destroy" => true,
        "indexData" | "createData" | "showData" => true,
        // What a page's blocks can have done to them: `indexAct`, `showExport`.
        m => ["Move", "Act", "Import", "Export"].iter().any(|kind| m.ends_with(kind)),
    };
    served.then(|| (key.to_string(), snake(method)))
}

/// The routes of the pages the app serves, by the names PHP gives them,
/// and the paths they answer, for `named.rs`.
pub(super) fn named_routes(app: &AppManifest) -> Vec<(String, String)> {
    let Some(ui) = &app.ui else { return Vec::new() };
    let base = ui.prefix.as_deref().map(|p| format!("/{p}")).unwrap_or_default();
    web_routes(app)
        .iter()
        .filter(|r| handler_of(app, r).is_some())
        .map(|r| (format!("highlevel.{}", r.name), format!("{base}/{}", r.path)))
        .collect()
}

pub(super) fn generate(app: &AppManifest) -> Vec<GenFile> {
    let Some(ui) = &app.ui else { return Vec::new() };
    let mut files = Vec::new();
    for c in served(app) {
        let mut g = Gen::new(app);
        for page in app.pages.iter().filter(|p| p.model.as_deref() == Some(c.entity.as_str()) && !p.is_custom()) {
            let Some(place) = super::pages::place(app, page) else { continue };
            g.page(page, &place);
        }
        g.screen(c, has_record_page(c));
        let module = table_name(&c.entity);
        let about = format!(
            "The pages of {}: its table, its forms and what can be done to one, each made of blocks. They take the same rules and policies as the {} API.",
            words(&module).to_lowercase(),
            c.api
        );
        files.push(g.file(format!("src/http/handlers/web/{module}.rs"), &about).of("screens", &format!("{}/{}", c.api, c.name)));
    }
    let custom: Vec<&PageInfo> = app.pages.iter().filter(|p| p.is_custom()).collect();
    for page in &custom {
        let Some(place) = super::pages::place(app, page) else { continue };
        let mut g = Gen::new(app);
        g.page(page, &place);
        let module = page_module(page);
        let about = format!("{}, at /{}: a page made of {} blocks, from highlevel/pages.", page.title, page.path, page.all_blocks().len());
        files.push(g.file(format!("src/http/handlers/web/pages/{module}.rs"), &about).of("pages", &page.name));
    }
    if !custom.is_empty() {
        let mut modules: Vec<String> = custom.iter().map(|p| page_module(p)).collect();
        modules.sort_by(|a, b| version_cmp(a, b));
        let mods: String = modules.iter().map(|m| format!("pub mod {m};\n")).collect();
        files.push(GenFile::new("src/http/handlers/web/pages/mod.rs", format!("{HEADER}//! The app's own pages, each made of blocks.\n\n{mods}")));
    }
    files.push(shared(app));
    if !custom.is_empty() {
        files.push(page_policies(app));
    }
    files.push(routes(app, ui));
    files
}

/// The module of the pages' handlers: a module for each model's pages and
/// for the app's own, the records a combobox chooses from, and what a block
/// reads of each model.
fn shared(app: &AppManifest) -> GenFile {
    let mut modules: Vec<String> = served(app).iter().map(|c| table_name(&c.entity)).collect();
    if app.pages.iter().any(PageInfo::is_custom) {
        modules.push("pages".to_string());
    }
    modules.sort_by(|a, b| version_cmp(a, b));
    let mods: String = modules.iter().map(|m| format!("pub mod {m};\n")).collect();
    let mut models: Vec<String> = app.pages.iter().flat_map(super::pages::option_models).collect();
    models.sort();
    models.dedup();
    let mut cases = String::new();
    for m in &models {
        let label = label_column(app, m).unwrap_or_else(|| "id".into());
        if m == USER {
            cases.push_str(&format!(
                "        // A user who may not list users can still choose themself.\n        {} => {{\n            let own = user.as_ref().map(|user| (user.id, user.name.clone()));\n            choices::options(User::query(), &asked, false, {}, own).await\n        }}\n",
                lit(&snake(m)),
                lit(&label)
            ));
        } else {
            let query = query_of(app, m, &mut BTreeSet::new());
            let allowed = if has_policy(app, m, "list") { format!("policies::{}(user.as_ref())", ability(m, "list")) } else { "false".to_string() };
            let read = call("", "choices::options", &[query, "&asked".into(), "allowed".into(), lit(&label), "None".into()], ".await", 12);
            cases.push_str(&format!("        {} => {{\n            let allowed = {allowed};\n{read}        }}\n", lit(&snake(m))));
        }
    }
    // Every model the blocks read rows of.
    let mut rows: BTreeSet<String> = BTreeSet::new();
    for page in &app.pages {
        if let Some(m) = &page.model {
            rows.insert(m.clone());
        }
        for b in page.server_blocks() {
            rows.insert(s(b, "model").to_string());
        }
    }
    rows.retain(|m| app.entity(m).is_some());
    let impls: String = rows
        .iter()
        .map(|m| format!("\nimpl Row for {m} {{\n    fn key(&self) -> u64 {{\n        self.id\n    }}\n\n    fn columns(&self) -> Value {{\n        self.record()\n    }}\n}}\n"))
        .collect();
    let options = if cases.is_empty() {
        "pub async fn options(_request: Request) -> laravel::Result<Response> {\n    Ok(message(404, \"\"))\n}\n".to_string()
    } else {
        format!(
            "pub async fn options(request: Request) -> laravel::Result<Response> {{\n    let user: Option<User> = request.user().await?;\n    let asked = asked(&request);\n    match path_param(&request, \"model\").as_str() {{\n{cases}        _ => Ok(message(404, \"\")),\n    }}\n}}\n"
        )
    };
    let mut kit = set(["message"]);
    if !cases.is_empty() {
        for name in ["asked", "choices", "path_param"] {
            kit.insert(name.to_string());
        }
    }
    if !impls.is_empty() {
        kit.insert("Row".to_string());
    }
    if options.contains("on(") {
        kit.insert("on".to_string());
    }
    let mut used_models: BTreeSet<String> = rows.clone();
    used_models.extend(models.iter().filter(|m| app.entity(m).is_some() || *m == USER).cloned());
    if !cases.is_empty() {
        used_models.insert(USER.to_string());
    }
    let policies = if options.contains("policies::") { set(["policies"]) } else { BTreeSet::new() };
    let serde = if impls.is_empty() { BTreeSet::new() } else { set(["Value"]) };
    let imports = uses(
        &[("laravel::http", &set(["Request", "Response"])), ("serde_json", &serde)],
        &[("crate::highlevel", &kit), ("crate::models", &used_models), ("crate", &policies)],
    );
    let content = format!(
        "{HEADER}{}\n{mods}\n{imports}\n{}{options}{impls}",
        comment("The handlers of the app's pages: a module for each model's pages and for the pages of the app's own, the records a combobox chooses from, and what a block reads of each model.", "", "//! "),
        comment("The records of a model a combobox chooses from, as the user types: searched by their label, twenty to a page, and only for a user who may list them.", "", "/// "),
    );
    GenFile::new("src/http/handlers/web/mod.rs", content).of("ui", "components")
}

/// Who may open each page of the app's own.
fn page_policies(app: &AppManifest) -> GenFile {
    let mut funcs = String::new();
    let mut roles = false;
    for page in app.pages.iter().filter(|p| p.is_custom()) {
        let parts = rule_rs(app, "", &page.allow, false);
        let body = parts.join(" || ");
        roles |= body.contains("has_role(");
        let user = if body.contains("user") { "user" } else { "_user" };
        funcs.push_str(&format!(
            "\n/// {}: {}.\npub fn {}({user}: Option<&User>) -> bool {{\n{}}}\n",
            page.title,
            crate::app::rule_text(&page.allow),
            opens_fn(page),
            either(&parts, "||", 4, "", "")
        ));
    }
    let role = set(["has_role"]);
    let mut own = vec![("crate::models", set(["User"]))];
    if roles {
        own.push(("super", role));
    }
    let own: Vec<(&str, &BTreeSet<String>)> = own.iter().map(|(p, s)| (*p, s)).collect();
    let imports = uses(&[], &own);
    GenFile::new("src/policies/pages.rs", format!("{HEADER}//! Who may open the app's own pages.\n\n{imports}{funcs}")).of("pages", "policies")
}

/// Lines of routes and the comments before them, each line that far in; a
/// line left blank stays blank.
fn inset(lines: &[String], by: &str) -> String {
    let mut out = String::new();
    for line in lines.iter().flat_map(|l| l.split_inclusive('\n')) {
        if line != "\n" {
            out.push_str(by);
        }
        out.push_str(line);
    }
    out
}

/// The pages' routes, as PHP declares them in routes/highlevel/web.php: every
/// model's, then the pages of the app's own, then what every page asks, for
/// signed-in users with a verified email, under the prefix; and after them
/// the pages open to anyone.
fn routes(app: &AppManifest, ui: &crate::app::UiInfo) -> GenFile {
    let mut lines = String::new();
    // The routes of the pages open to anyone, which are served outside the signed-in pages, as PHP serves them.
    let mut open: Vec<String> = Vec::new();
    let mut modules: BTreeSet<String> = BTreeSet::new();
    let mut pending = "";
    for r in web_routes(app) {
        let Some((module, func)) = handler_of(app, &r) else {
            if !r.before.is_empty() {
                pending = r.before;
            }
            continue;
        };
        let root = module.split("::").next().unwrap_or(&module).to_string();
        modules.insert(if root == "web" { "self".to_string() } else { root });
        let handler = if module == "web" { format!("web::{func}") } else { format!("{module}::{func}") };
        let line = format!("route.{}({}, {handler});\n", r.verb, lit(&format!("/{}", r.path)));
        if r.open {
            // What PHP says before it, 8 in there.
            open.push(format!("{}{line}", r.before.replace("\n        //", "\n//")));
            continue;
        }
        let before = if r.before.is_empty() { pending } else { r.before };
        pending = "";
        // PHP's lines are 8 in, the group's here 12.
        lines.push_str(&before.replace("\n        //", "\n            //"));
        lines.push_str(&format!("            {line}"));
    }
    // Under the prefix they are a group of their own; without one, routes like any other.
    let open = match (open.is_empty(), ui.prefix.as_deref()) {
        (true, _) => String::new(),
        (false, Some(prefix)) => {
            format!("\n    // The pages open to anyone, signed in or not.\n    route.prefix({}).group(|route| {{\n{}    }});\n", lit(&format!("/{prefix}")), inset(&open, "        "))
        }
        (false, None) => format!("\n    // The pages open to anyone, signed in or not.\n{}", inset(&open, "    ")),
    };
    // A form with files is read in the order it was sent, as PHP reads it, a file to import included.
    let files = app.entities.iter().any(|e| e.fields.iter().any(FieldInfo::is_file))
        || app.pages.iter().any(|p| p.server_blocks().iter().any(|b| super::pages::imports(b)));
    let mut group = String::from("    route\n");
    if let Some(prefix) = ui.prefix.as_deref() {
        group.push_str(&format!("        .prefix({})\n", lit(&format!("/{prefix}"))));
    }
    group.push_str("        .middleware(Authenticate)\n        .middleware(RequireVerifiedEmail)\n");
    if files {
        group.push_str("        .middleware(KeepForm)\n");
    }
    let kit = if files { set(["KeepForm"]) } else { BTreeSet::new() };
    let imports = uses(
        &[("laravel::auth", &set(["Authenticate", "RequireVerifiedEmail"])), ("laravel::routing", &set(["Router"]))],
        &[("crate::highlevel", &kit), ("crate::http::handlers::web", &modules)],
    );
    let content = format!(
        "{HEADER}//! The routes of the app's pages, as its entries describe them.\n\n{imports}\n{}pub fn routes(route: &mut Router) {{\n{}{group}        .group(|route| {{\n{lines}        }});\n{open}}}\n",
        comment(
            "The app's own pages, for signed-in users with a verified email, beside the starter kit's, each named under `highlevel.` as PHP names it in `crate::highlevel::named`. The bell's notifications are not served yet.",
            "",
            "/// "
        ),
        if files { "    // A form with files is read in the order it was sent, as PHP reads it.\n" } else { "" },
    );
    GenFile::new("src/routes/highlevel_web.rs", content).of("ui", "routes")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_is_said_as_a_name_of_its_own() {
        assert!(says("    let read = stat(query).await?;\n", "stat", Some('(')));
        assert!(!says("    let shown = Shown::new(rows).link(x);\n", "link", Some('(')));
        assert!(!says("    \"form\": form_of(x),\n", "form", Some('(')));
        assert!(says("        ..Rule::new(\"number\", Kind::Text)\n", "Rule", None));
        assert!(!says("/// A Rule of its own.\n", "Rule", None));
        assert!(!says("    static X: TableBlock = x;\n", "Table", None));
    }

    #[test]
    fn a_chain_is_on_one_line_while_it_is_narrow() {
        let one = chain("Order::query()", &[(".filter".into(), vec!["col(\"status\").eq(\"draft\")".into()])], 4, "let query = ", ";");
        assert_eq!(one, "Order::query().filter(col(\"status\").eq(\"draft\"))");
        let calls = vec![(".filter".to_string(), vec!["col(\"status\").eq(\"draft\")".to_string()]), (".order_by".to_string(), vec!["col(\"created_at\").desc()".to_string()])];
        assert_eq!(
            chain("Order::query()", &calls, 4, "let query = ", ";"),
            "Order::query()\n        .filter(col(\"status\").eq(\"draft\"))\n        .order_by(col(\"created_at\").desc())"
        );
    }

    #[test]
    fn a_long_signature_takes_a_line_a_parameter() {
        let params = vec!["asked: &Ordered".to_string(), "user: Option<&User>".to_string(), "record: &OrderItem".to_string(), "id: &str".to_string()];
        let head = signature("async fn show_a_rather_long_block_name", &params, "laravel::Result<Option<Value>>");
        assert!(head.starts_with("async fn show_a_rather_long_block_name(\n    asked: &Ordered,\n"), "{head}");
        assert!(head.ends_with("\n) -> laravel::Result<Option<Value>> {"), "{head}");
        assert_eq!(signature("fn f", &["x: u8".to_string()], "u8"), "fn f(x: u8) -> u8 {");
    }

    #[test]
    fn a_block_named_as_a_handler_or_a_bridge_is_told_apart() {
        let place = |stem: &str| Place {
            class: String::new(),
            file: String::new(),
            route: String::new(),
            path: String::new(),
            render: "show".into(),
            stem: stem.into(),
            page: String::new(),
        };
        assert_eq!(block_fn(&place(""), "board"), "board_block");
        assert_eq!(block_fn(&place(""), "revenue"), "revenue");
        assert_eq!(block_fn(&place("index"), "data"), "index_data_block");
        assert_eq!(block_fn(&place("index"), "records"), "index_records");
    }

    fn shop() -> AppManifest {
        let at = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/shop"));
        let project = crate::project::Project::locate(Some(at)).unwrap();
        let (source, diags) = crate::source::load(&project.sources().unwrap());
        assert!(diags.is_empty(), "{diags:?}");
        crate::app::from_source(&source).unwrap()
    }

    #[test]
    fn the_shop_names_the_routes_it_serves_and_no_other() {
        let named = named_routes(&shop());
        let has = |name: &str, path: &str| named.iter().any(|(n, p)| n == name && p == path);
        assert!(has("highlevel.orders.index", "/orders"), "{named:?}");
        assert!(has("highlevel.orders.show.data", "/orders/{record}/data/{block}"), "{named:?}");
        assert!(has("highlevel.options", "/_options/{model}"), "{named:?}");
        assert!(named.iter().any(|(_, p)| p == "/overview/data/{block}"), "{named:?}");
        // A table's rows acted on, downloaded and made from a file, and a board's card moved, as PHP names them.
        assert!(has("highlevel.orders.index.act", "/orders/act/{block}"), "{named:?}");
        assert!(has("highlevel.orders.index.import", "/orders/import/{block}"), "{named:?}");
        assert!(has("highlevel.orders.show.export", "/orders/{record}/export/{block}"), "{named:?}");
        assert!(has("highlevel.pages.overview.move", "/overview/move/{block}"), "{named:?}");
        // A page whose tables import nothing has no route to import to.
        assert!(!named.iter().any(|(n, _)| n == "highlevel.orders.show.import"), "{named:?}");
        // The endpoints, each by its action, as PHP names and places them.
        assert!(has("highlevel.orders.pay", "/orders/{record}/pay"), "{named:?}");
        assert!(has("highlevel.orders.ship_paid", "/orders/ship-paid"), "{named:?}");
        assert!(opens_pages(&shop()));
    }

    #[test]
    fn the_shop_pages_are_written_with_their_blocks_and_routes() {
        let files = generate(&shop());
        let file = |path: &str| {
            let f = files.iter().find(|f| f.path == path).unwrap_or_else(|| panic!("{path}"));
            f.content.clone()
        };
        let routes = file("src/routes/highlevel_web.rs");
        assert!(routes.contains("        .middleware(KeepForm)\n"), "{routes}");
        assert!(routes.contains("            route.get(\"/orders/{record}/data/{block}\", orders::show_data);\n"), "{routes}");
        assert!(!routes.contains("{endpoint}"), "{routes}");
        // A page open to anyone is served after the group for signed-in users, outside it.
        let open = "        });\n\n    // The pages open to anyone, signed in or not.\n    route.get(\"/catalog\", pages::catalog::show);\n    route.get(\"/catalog/data/{block}\", pages::catalog::data);\n";
        assert!(routes.contains(open), "{routes}");
        // It opens for a visitor: the user is whoever is signed in, or nobody.
        let catalog = file("src/http/handlers/web/pages/catalog.rs");
        assert!(catalog.contains("    let user: Option<User> = request.user().await?;\n    if !policies::open_catalog(user.as_ref()) {\n"), "{catalog}");
        assert!(file("src/policies/pages.rs").contains("pub fn open_catalog(_user: Option<&User>) -> bool {\n    true\n}"), "{}", file("src/policies/pages.rs"));
        let orders = file("src/http/handlers/web/orders.rs");
        for line in [
            "pub async fn show(request: Request) -> laravel::Result<Response> {\n",
            "    page_answer(index_block(&asked, user.as_ref(), &id).await)\n",
            "static INDEX_RECORDS: TableBlock = TableBlock {\n",
            // An endpoint: the record found, the user allowed, the form checked, the action run, what it gave back said.
            "pub async fn add_item(mut request: Request) -> laravel::Result<Response> {\n",
            "    let (passed, wrong) = check(&Database, &ADD_ITEM_RULES, &sent).await?;\n",
            "    if let Err(error) = logic::add_item(&mut record, description, quantity, unit_price).await {\n        return refused(error);\n    }\n",
            "    done(None, &format!(\"Ship paid: {}\", said(&result)), Redirect::back())\n",
            "    let id = result.id.to_string();\n    done(None, \"Pay: done.\", go_to(\"highlevel.orders.show\", &[(\"record\", &id)]))\n",
            "        Err(error) => return refused(error),\n    };\n    done(None, &format!(\"Revenue: {}\", said(&result)), Redirect::back())\n",
            // A table's rows acted on: by an action, as its endpoint runs it, deleted, or a cell set.
            "fn add_item_on_order(mut record: Order, passed: Sent) -> Doing {\n",
            "        logic::add_item(&mut record, description, quantity, unit_price).await?;\n",
            "        ..Rule::new(\"input.quantity\", Kind::Integer)\n",
            "static INDEX_RECORDS_EDITS: [Edit; 1] = [Edit::one_of(\"status\", \"status\", &[\"draft\", \"paid\", \"shipped\"])];\n",
            "        .action(\"delete\", may(user, policies::delete_order), &[], delete_order)\n        .edits(&INDEX_RECORDS_EDITS, may(user, policies::update_order), change_order);\n",
            "    act_on_rows(request, query, &INDEX_RECORDS, &index_records_views, &acts).await\n",
            // Downloaded: each column as the record holds it, a related record's through its key.
            "        ExportColumn::new(\"customer.email\", \"Customer email\", \"email\"),\n",
            "                    \"email\": customer_by_id.get(&record.customer_id).map(|related| json!(related.email)),\n",
            "    let lists = policies::list_orders(user);\n",
            // Made from a file: a related record by its name, each row checked as the form checks it.
            "        ImportField::naming(\"customer_id\", \"Customer\", Table::named(\"customers\"), &[\"name\", \"email\"]),\n",
            "        label: \"customer\",\n",
            "    import_rows(request, &INDEX_RECORDS_IMPORT, allowed, &[]).await\n",
            // The page's handler of each, by the block it is asked for.
            "pub async fn index_act(mut request: Request) -> laravel::Result<Response> {\n",
            "        \"records\" => index_records_export(&request, user.as_ref()).await,\n        _ => Ok(message(404, \"\")),\n",
        ] {
            assert!(orders.contains(line), "{line}: {orders}");
        }
        assert!(routes.contains("            route.post(\"/orders/ship-paid\", orders::ship_paid);\n"), "{routes}");
        for line in [
            "            route.post(\"/orders/act/{block}\", orders::index_act);\n",
            "            route.get(\"/orders/{record}/export/{block}\", orders::show_export);\n",
            "            route.patch(\"/overview/move/{block}\", pages::overview::r#move);\n",
        ] {
            assert!(routes.contains(line), "{line}: {routes}");
        }
        let overview = file("src/http/handlers/web/pages/overview.rs");
        assert!(overview.contains("    if !policies::open_overview(user.as_ref()) {\n"), "{overview}");
        // A board's card moved to another lane: its field set, when the user may update the record.
        for line in [
            "pub async fn r#move(mut request: Request) -> laravel::Result<Response> {\n",
            "        \"board\" => board_block_move(&mut request, user.as_ref()).await,\n",
            "        &[\"draft\", \"paid\", \"shipped\"],\n        may(user, policies::update_order),\n        change_order,\n",
        ] {
            assert!(overview.contains(line), "{line}: {overview}");
        }
        assert!(file("src/http/handlers/web/mod.rs").contains("pub async fn options(request: Request)"));
        assert!(file("src/policies/pages.rs").contains("pub fn open_overview(user: Option<&User>) -> bool {\n"));
    }
}
