//! The pages' server side in Go, as `pages` and `screens` write it in PHP.
//!
//! Every model the app's pages serve has a package of web handlers under
//! `handlers/web`: its pages, each drawn by Inertia with its links and forms
//! at once and what its blocks read as a deferred prop; one block read again
//! as JSON when the user searches, sorts, pages or sets the range; a board's
//! card moved; a table's rows acted on, downloaded or made from a file; and
//! the forms of the model sent, with a toast and a redirect. A page of its
//! own has a package under `handlers/web/pages`. The blocks are read by the
//! kit (`internal/highlevel`), given typed specs and row functions written
//! here, so that every language reads the same records the same way.

use super::go::{self, go_field, go_name, quote, HEADER, USER};
use super::go_steps::{Ty, Writer};
use super::pages::{self, file_name, keys, measure, record_columns, s, table_paths, Place};
use super::screens::{has_bell, label_column};
use super::GenFile;
use crate::app::{AppManifest, ControllerInfo, EntityInfo, FieldInfo, ParamInfo};
use crate::logic::{self, Does};
use crate::names::{snake, studly, table_name, url_segment, words};
use crate::pages::{column_of, component, controller_of, PageInfo};
use serde_json::{json, Value};
use std::collections::BTreeSet;

/// Whether Go code names `word`, as a whole name and not inside another.
fn reads_word(code: &str, word: &str) -> bool {
    let named = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    code.match_indices(word).any(|(at, _)| !named(code[..at].chars().next_back()) && !named(code[at + word.len()..].chars().next()) && !code[..at].ends_with('.') && !code[..at].ends_with('"'))
}

/// Names a block's function cannot take: Go's own words, and the names a
/// file of page handlers holds already.
const TAKEN: [&str; 52] = [
    "break", "case", "chan", "const", "continue", "default", "defer", "else", "fallthrough", "for", "func", "go", "goto", "if", "import", "interface",
    "map", "package", "range", "return", "select", "struct", "switch", "type", "var", "append", "cap", "clear", "close", "copy", "delete", "len", "make",
    "max", "min", "new", "panic", "print", "recover", "string", "error", "any", "found", "blocks", "block", "opens", "show", "data", "move", "act",
    "export", "import",
];

/// `fn` in Go: lowerCamel from snake.
fn lower_camel(name: &str) -> String {
    go::lower_first(&go_name(name))
}

/// The function of a block that reads records: `indexRecords`, `revenue`.
fn block_func(place: &Place, id: &str) -> String {
    let name = if place.stem.is_empty() { lower_camel(id) } else { lower_camel(&format!("{}_{id}", place.stem)) };
    if TAKEN.contains(&name.as_str()) {
        format!("{name}Block")
    } else {
        name
    }
}

/// A handler of a page: `IndexData`, or `Data` on a page of its own.
fn handler(place: &Place, name: &str) -> String {
    if place.stem.is_empty() {
        studly(name)
    } else {
        studly(&format!("{}_{name}", place.stem))
    }
}

/// A function of a page's own: `indexBlocks`, or `blocks` on a page of its own.
fn own(place: &Place, name: &str) -> String {
    if place.stem.is_empty() {
        lower_camel(name)
    } else {
        lower_camel(&format!("{}_{name}", place.stem))
    }
}

/// The package of a model's pages: `orders`.
fn model_package(entity: &str) -> String {
    go::package(entity)
}

/// The package of a page of its own: `overview`.
fn page_package(page: &PageInfo) -> String {
    snake(&page.name).replace('_', "")
}

/// The context a model's queries run on, read from `ctx`: the request, or
/// its named connection.
fn ctx_in(app: &AppManifest, entity: &str, ctx: &str) -> String {
    match go::connection_of(app, entity).as_str() {
        "" => ctx.to_string(),
        name => format!("highlevel.On({ctx}, {})", quote(name)),
    }
}

/// A model's Go type.
fn model_type(entity: &str) -> String {
    format!("models.{entity}")
}

/// A query of a model: on its own connection, when it has one.
fn query_start(app: &AppManifest, entity: &str) -> String {
    match go::connection_of(app, entity).as_str() {
        "" => format!("model.Query[{}]()", model_type(entity)),
        name => format!("highlevel.QueryOn[{}](r, {})", model_type(entity), quote(name)),
    }
}

/// The name of the one route of a model's endpoints on a record, when it has
/// one: no endpoint can be called this, as none starts with `_`.
const ENDPOINT: &str = "_endpoint";

/// Whether a model's endpoints on a record share one route, `orders/{record}/{endpoint}`.
/// Laravel tries routes in turn, so `orders/act/{block}` and `orders/{record}/pay` live
/// side by side; Go's router takes neither as the more specific and refuses both. One
/// route for every endpoint is more general than `orders/act/{block}`, which then wins.
fn crowded(app: &AppManifest, entity: &str) -> bool {
    let on_record = app.controllers.iter().filter(|c| c.entity == entity).flat_map(|c| &c.endpoints).any(|e| e.on == "record" && app.action(&e.action).is_some());
    on_record
        && app
            .pages
            .iter()
            .filter(|p| p.model.as_deref() == Some(entity) && matches!(p.view.as_str(), "list" | "create"))
            .any(|p| p.server_blocks().iter().any(|b| pages::acts(b) || pages::imports(b)))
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

/// Whether a user may: the policy's answer, or no where there is no policy.
fn may(app: &AppManifest, entity: &str, op: &str, args: &str) -> String {
    if has_policy(app, entity, op) {
        format!("policies.{}({args})", go::ability(entity, op))
    } else {
        "false".to_string()
    }
}

/// A field of an entity by its name, or by its column.
fn field_by<'a>(e: &'a EntityInfo, name: &str) -> Option<&'a FieldInfo> {
    e.field(name).or_else(|| e.fields.iter().find(|f| f.column.as_deref() == Some(name)))
}

/// A Go list of texts: `[]string{"a", "b"}`.
fn texts(list: &[String]) -> String {
    format!("[]string{{{}}}", list.iter().map(|v| quote(v)).collect::<Vec<_>>().join(", "))
}

fn texts_of(value: &Value) -> Vec<String> {
    value.as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect()
}

/// Tabs for a depth.
fn tabs(depth: usize) -> String {
    "\t".repeat(depth)
}

/// A function literal of one statement, on one line where gofmt keeps it
/// there: its signature and its body take at most 100 columns. Otherwise its
/// body is on a line of its own, under the line at `depth` it starts on.
fn lit(sig: &str, stmt: &str, depth: usize) -> String {
    if sig.len() + stmt.len() <= 100 && !stmt.contains('\n') {
        format!("{sig} {{ {stmt} }}")
    } else {
        format!("{sig} {{\n{}{stmt}\n{}}}", tabs(depth + 1), tabs(depth))
    }
}

/// The entries of composite literals aligned as gofmt aligns them: in a run
/// of entries one to a line, each `key: value` on one line, the values
/// start in one column, a space after the longest key. An entry that takes
/// more than one line stands alone.
pub(super) fn align(text: &str) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let pairs: Vec<Option<(usize, usize)>> = lines.iter().map(|line| pair_of(line)).collect();
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut i = 0;
    while i < lines.len() {
        let Some((depth, _)) = pairs[i] else {
            out.push(lines[i].to_string());
            i += 1;
            continue;
        };
        let mut end = i;
        while end + 1 < lines.len() && pairs[end + 1].is_some_and(|(d, _)| d == depth) {
            end += 1;
        }
        let width = (i..=end).map(|k| pairs[k].map_or(0, |(_, key)| key)).max().unwrap_or(0);
        for k in i..=end {
            let line = lines[k];
            let (_, key) = pairs[k].unwrap_or_default();
            if end == i {
                out.push(line.to_string());
                continue;
            }
            let head = &line[..depth + key];
            let value = line[depth + key + 1..].trim_start();
            out.push(format!("{head}:{}{value}", " ".repeat(width - key + 1)));
        }
        i = end + 1;
    }
    out.join("\n")
}

/// Where a line is one entry of a composite literal, `key: value,` whole on
/// the line: its depth in tabs, and how long its key is.
fn pair_of(line: &str) -> Option<(usize, usize)> {
    let depth = line.len() - line.trim_start_matches('\t').len();
    let rest = &line[depth..];
    if !rest.ends_with(',') {
        return None;
    }
    let bytes = rest.as_bytes();
    let key = if bytes.first() == Some(&b'"') {
        let mut k = 1;
        while k < bytes.len() && bytes[k] != b'"' {
            k += if bytes[k] == b'\\' { 2 } else { 1 };
        }
        k + 1
    } else {
        rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).filter(|&k| k > 0 && !bytes[0].is_ascii_digit())?
    };
    if !rest[key..].starts_with(": ") {
        return None;
    }
    // The value opens no more than it closes, outside of its texts.
    let mut open = 0i32;
    let mut quoted: Option<u8> = None;
    let mut chars = rest[key + 2..].bytes();
    while let Some(c) = chars.next() {
        match quoted {
            Some(q) if c == b'\\' && q != b'`' => {
                chars.next();
            }
            Some(q) if c == q => quoted = None,
            Some(_) => {}
            None => match c {
                b'"' | b'`' | b'\'' => quoted = Some(c),
                b'(' | b'[' | b'{' => open += 1,
                b')' | b']' | b'}' => open -= 1,
                _ => {}
            },
        }
    }
    (open == 0 && quoted.is_none()).then_some((depth, key))
}

/// A number as Go writes it.
fn number(value: &Value) -> String {
    match value.as_f64() {
        Some(f) if f.fract() == 0.0 => format!("{}", f as i64),
        Some(f) => f.to_string(),
        None => "0".to_string(),
    }
}

/// One entry of an `highlevel.Ordered`: `{Key: "a", Value: b}`.
fn entry(key: &str, value: &str) -> String {
    format!("{{Key: {}, Value: {value}}}", quote(key))
}

/// An `highlevel.Ordered` over lines, each entry at `depth` tabs.
fn ordered(entries: &[String], depth: usize) -> String {
    if entries.is_empty() {
        return "highlevel.Ordered{}".to_string();
    }
    let pad = "\t".repeat(depth);
    let inner: String = entries.iter().map(|e| format!("{pad}{e},\n")).collect();
    format!("highlevel.Ordered{{\n{inner}{}}}", "\t".repeat(depth - 1))
}

// ------------------------------------------------------------- the writer

/// What a file of page handlers is written with.
struct Gen<'a> {
    app: &'a AppManifest,
    imports: BTreeSet<&'static str>,
    /// The functions of the file, in order.
    funcs: Vec<String>,
    /// The functions it has already, so that one used twice is written once.
    written: BTreeSet<String>,
}

impl<'a> Gen<'a> {
    fn new(app: &'a AppManifest) -> Gen<'a> {
        let mut imports = BTreeSet::new();
        // The page helpers and the models are taken from what the code says, as the
        // rest are: an app with no models yet leaves the shared file using neither.
        imports.insert("go.laravel.com/web");
        Gen { app, imports, funcs: Vec::new(), written: BTreeSet::new() }
    }

    fn push(&mut self, name: &str, text: String) {
        if self.written.insert(name.to_string()) {
            self.funcs.push(text);
        }
    }

    /// Takes the imports the code needs from what it says.
    fn see(&mut self, code: &str) {
        let uses: [(&str, &'static str); 14] = [
            ("highlevel.", "app/internal/highlevel"),
            ("models.", "app/models"),
            ("policies.", "app/policies"),
            ("logic.", "app/logic"),
            ("model.", "go.laravel.com/model"),
            ("db.", "go.laravel.com/db"),
            ("inertia.", "go.laravel.com/inertia"),
            ("context.", "context"),
            ("http.", "net/http"),
            ("urls.", "go.laravel.com/urls"),
            ("time.", "time"),
            ("strings.", "strings"),
            ("fmt.", "fmt"),
            ("errors.", "errors"),
        ];
        for (word, path) in uses {
            let found = code.match_indices(word).any(|(at, _)| at == 0 || !code.as_bytes()[at - 1].is_ascii_alphanumeric() && code.as_bytes()[at - 1] != b'.' && code.as_bytes()[at - 1] != b'_');
            if found {
                self.imports.insert(path);
            }
        }
    }

    /// The file: its package, its imports, its functions.
    fn file(mut self, path: String, package: &str, about: &str) -> GenFile {
        let body = self.funcs.join("");
        self.see(&body);
        let content = format!("{HEADER}{}package {package}\n\n{}{body}", go::comment(about, ""), go::import_block(&self.imports));
        GenFile::new(path, align(&content))
    }

    // --------------------------------------------------------- queries

    /// A block's records as a query: its `where`, and its `sort` when it is sorted.
    fn query(&mut self, b: &Value, model: &str, sorted: bool, record: Option<&str>) -> (String, Vec<String>) {
        let mut step = json!({ "query": model, "as": "rows" });
        if let Some(w) = b.get("where") {
            step["where"] = w.clone();
        }
        if sorted {
            if let Some(sort) = b.get("sort") {
                step["sort"] = sort.clone();
            }
        }
        self.chain(&step, model, record)
    }

    fn chain(&mut self, step: &Value, model: &str, record: Option<&str>) -> (String, Vec<String>) {
        let app = self.app;
        let (steps, _) = logic::parse(std::slice::from_ref(step));
        let (conds, sorts) = match steps.first().map(|s| &s.does) {
            Some(Does::Query { conds, sorts, .. }) => (conds.clone(), sorts.clone()),
            _ => (Vec::new(), Vec::new()),
        };
        let sorts: Vec<logic::Sort> = sorts.into_iter().map(|s| logic::Sort { field: column_of(app, model, &s.field), desc: s.desc }).collect();
        let mut w = Writer::new(app, "pages", None);
        if let Some(m) = record {
            w.bind("record", "record", Ty::Record(m.to_string()));
        }
        w.bind("user", "user", Ty::MaybeRecord(USER.to_string()));
        let query = w.query(model, &conds, &sorts).go();
        let before = w.take_before();
        for path in &w.imports {
            self.imports.insert(path);
        }
        let start = format!("model.Query[{}]()", model_type(model));
        let query = match query.strip_prefix(&start) {
            Some(rest) => format!("{}{rest}", query_start(app, model)),
            None => query,
        };
        (query, before)
    }

    /// A view's conditions, put on the table's query.
    fn narrowing(&mut self, given: Option<&Value>, model: &str, record: Option<&str>) -> String {
        let mut step = json!({ "query": model, "as": "rows" });
        if let Some(w) = given {
            step["where"] = w.clone();
        }
        let (query, _) = self.chain(&step, model, record);
        let start = query_start(self.app, model);
        let calls = query.strip_prefix(&start).unwrap_or_default().to_string();
        format!("query{calls}")
    }

    // --------------------------------------------------------- rows

    /// The function that shows records as rows: their key and the fields a
    /// block shows of them, reaching into the records they point to, keyed
    /// as Laravel's `data_set` nests a dotted path.
    fn rows_func(&mut self, name: &str, model: &str, paths: &[String], with_id: bool) -> String {
        self.records_func(name, model, paths, with_id, false, &[])
    }

    /// The same, with the page of each record they point to by `links` (a
    /// relation, and the model it points to), where the user may open it.
    fn linked_rows_func(&mut self, name: &str, model: &str, paths: &[String], links: &[(String, String)]) -> String {
        self.records_func(name, model, paths, true, false, links)
    }

    /// The function that gives a downloaded file's cells: each path's value
    /// as the record holds it, by the path, for the file to write as its kind says.
    fn cells_func(&mut self, name: &str, model: &str, paths: &[String]) -> String {
        self.records_func(name, model, paths, false, true, &[])
    }

    fn records_func(&mut self, name: &str, model: &str, paths: &[String], with_id: bool, raw: bool, links: &[(String, String)]) -> String {
        if self.written.contains(name) {
            return name.to_string();
        }
        let app = self.app;
        let loaded = go::relations(app, model, paths);
        let mut loads = String::new();
        for l in &loaded {
            let var = go::relation_var(l);
            let ctx = ctx_in(app, &l.target, "ctx");
            let target = model_type(&l.target);
            if l.many {
                let key = if l.optional { format!("highlevel.KeyOf(child.{})", go_name(&l.column)) } else { format!("child.{}", go_name(&l.column)) };
                loads.push_str(&format!(
                    "\t{var}, err := highlevel.Children({ctx}, {}, highlevel.Keys(records, {}.Key), func(child {target}) int64 {{ return {key} }})\n\tif err != nil {{\n\t\treturn nil, err\n\t}}\n",
                    quote(&l.column),
                    model_type(model)
                ));
            } else {
                let key = if l.optional { format!("highlevel.KeyOf(record.{})", go_name(&l.column)) } else { format!("record.{}", go_name(&l.column)) };
                loads.push_str(&format!(
                    "\t{var}, err := highlevel.ByID[{target}]({ctx}, highlevel.Keys(records, func(record {}) int64 {{ return {key} }}))\n\tif err != nil {{\n\t\treturn nil, err\n\t}}\n",
                    model_type(model)
                ));
            }
        }
        // The row as `data_set` builds it: a dotted path nests under its first part.
        enum Node {
            Leaf(String),
            Branch(Vec<(String, String)>),
        }
        let mut tree: Vec<(String, Node)> = Vec::new();
        if with_id {
            tree.push(("id".into(), Node::Leaf("record.ID".into())));
        }
        for path in paths {
            let parts: Vec<&str> = path.splitn(2, '.').collect();
            let head = parts[0];
            let relation = loaded.iter().find(|l| l.head == head);
            if parts.len() == 1 {
                let value = match relation {
                    Some(l) if l.many => format!("highlevel.RecordsOf({}[record.ID])", go::relation_var(l)),
                    Some(l) => {
                        let key = if l.optional { format!("highlevel.KeyOf(record.{})", go_name(&l.column)) } else { format!("record.{}", go_name(&l.column)) };
                        format!("highlevel.RecordOf({}[{key}])", go::relation_var(l))
                    }
                    None => shown(app, model, head, "record", "ctx"),
                };
                match tree.iter_mut().find(|(k, _)| k == head) {
                    Some((_, node)) => *node = Node::Leaf(value),
                    None => tree.push((head.to_string(), Node::Leaf(value))),
                }
                continue;
            }
            let rest = parts[1];
            let value = match relation {
                Some(l) if !l.many && !rest.contains('.') => {
                    let key = if l.optional { format!("highlevel.KeyOf(record.{})", go_name(&l.column)) } else { format!("record.{}", go_name(&l.column)) };
                    format!(
                        "highlevel.Of({}[{key}], func(related *{}) any {{ return {} }})",
                        go::relation_var(l),
                        model_type(&l.target),
                        shown(app, &l.target, rest, "related", "ctx")
                    )
                }
                _ => "nil".to_string(),
            };
            match tree.iter_mut().find(|(k, _)| k == head) {
                Some((_, Node::Branch(list))) => list.push((rest.to_string(), value)),
                Some((_, node)) => *node = Node::Branch(vec![(rest.to_string(), value)]),
                None => tree.push((head.to_string(), Node::Branch(vec![(rest.to_string(), value)]))),
            }
        }
        let mut row = String::new();
        if raw {
            // Every path by itself, as `data_get` reads it, its value as the record keeps it.
            tree.clear();
            for path in paths {
                let value = match path.split_once('.') {
                    None => kept(app, model, path, "record"),
                    Some((head, rest)) => match loaded.iter().find(|l| l.head == head) {
                        Some(l) if !l.many && !rest.contains('.') => {
                            let key = if l.optional { format!("highlevel.KeyOf(record.{})", go_name(&l.column)) } else { format!("record.{}", go_name(&l.column)) };
                            format!("highlevel.Of({}[{key}], func(related *{}) any {{ return {} }})", go::relation_var(l), model_type(&l.target), kept(app, &l.target, rest, "related"))
                        }
                        _ => "nil".to_string(),
                    },
                };
                tree.push((path.clone(), Node::Leaf(value)));
            }
        }
        // The page of each record a row points to that it shows by name, where
        // the user may open it: the records are the ones loaded above.
        let mut for_user = false;
        if !links.is_empty() && !raw {
            let mut list: Vec<(String, String)> = Vec::new();
            for (relation, target) in links {
                let value = match loaded.iter().find(|l| l.head == *relation && !l.many) {
                    Some(l) => {
                        let key = if l.optional { format!("highlevel.KeyOf(record.{})", go_name(&l.column)) } else { format!("record.{}", go_name(&l.column)) };
                        let allows = may(app, target, "show", "user, related");
                        for_user |= allows.contains("user");
                        let route = quote(&pages::show_route(target));
                        // On lines of its own, as gofmt lays out a function this long.
                        format!("highlevel.Of({}[{key}], func(related *{}) any {{\n\t\t\t\t\treturn highlevel.Link(ctx, {allows}, {route}, \"record\", related.ID)\n\t\t\t\t}})", go::relation_var(l), model_type(target))
                    }
                    None => "nil".to_string(),
                };
                list.push((relation.clone(), value));
            }
            tree.push(("_links".into(), Node::Branch(list)));
        }
        for (key, node) in &tree {
            match node {
                Node::Leaf(value) => row.push_str(&format!("\t\t\t{},\n", entry(key, value))),
                Node::Branch(list) => {
                    let inner: Vec<String> = list.iter().map(|(k, v)| entry(k, v)).collect();
                    row.push_str(&format!("\t\t\t{},\n", entry(key, &ordered(&inner, 4))));
                }
            }
        }
        let uses_ctx = loads.contains("ctx") || row.contains("ctx");
        let ctx = if uses_ctx { "ctx" } else { "_" };
        let what = words(&table_name(model)).to_lowercase();
        let said: Vec<String> = paths.iter().map(|p| p.replace('.', "'s ").replace('_', " ")).collect();
        let about = match (said.is_empty(), raw) {
            (_, true) => format!("{name} are what a file of {what} holds: {}.", said.join(", ")),
            (true, _) => format!("{name} shows {what} by their key."),
            _ => format!("{name} shows {what} as rows: {}.", said.join(", ")),
        };
        let user = if for_user { "\tuser := models.CurrentUser(ctx)\n" } else { "" };
        let text = format!(
            "\n{}func {name}({ctx} context.Context, records []{}) ([]highlevel.Ordered, error) {{\n{loads}{user}\tout := make([]highlevel.Ordered, 0, len(records))\n\tfor _, record := range records {{\n\t\tout = append(out, highlevel.Ordered{{\n{row}\t\t}})\n\t}}\n\treturn out, nil\n}}\n",
            go::comment(&about, ""),
            model_type(model)
        );
        self.push(name, text);
        name.to_string()
    }

    // --------------------------------------------------------- blocks

    /// A block that reads records: its function, and what it is given.
    fn block(&mut self, page: &PageInfo, place: &Place, b: &Value) {
        let app = self.app;
        let kind = s(b, "type");
        let id = s(b, "id");
        let model = s(b, "model").to_string();
        let name = block_func(place, id);
        let record = page.record();
        let params = page_params(page);
        let hidden = may(app, &model, "list", "user");
        if kind == "table" {
            self.table(page, place, b);
            return;
        }
        let date = column_of(app, &model, s(b, "date"));
        let span = range(page, b);
        let what = b.get("title").or_else(|| b.get("label")).and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| words(id));
        let sorted = matches!(kind, "list" | "timeline" | "kanban");
        let (query, before) = self.query(b, &model, sorted, record);
        let many = words(&table_name(&model)).to_lowercase();
        let mut shown = String::new();
        let (about, read) = match kind {
            "stat" | "progress" => {
                let m = measure(app, &model, s(b, "measure"));
                let about = format!("{what}: {} of {many}.", m.replace(':', " of ").replace("count", "how many there are"));
                if kind == "stat" {
                    (about, format!("highlevel.Stat(r, query, {}, {}, {span}, {}, {})", quote(&m), quote(&date), b["compare"] == json!(true), b["trend"] == json!(true)))
                } else {
                    (about, format!("highlevel.Progress(r, query, {}, {}, {span}, {})", quote(&m), quote(&date), number(b.get("target").unwrap_or(&json!(100)))))
                }
            }
            "chart" if s(b, "by") == "date" => {
                let m = measure(app, &model, s(b, "measure"));
                let (series, values) = match b.get("series_column").and_then(Value::as_str) {
                    Some(column) => (quote(column), texts(&texts_of(&b["series_values"]))),
                    None => ("\"\"".to_string(), "nil".to_string()),
                };
                (
                    format!("{what}: by {}.", words(s(b, "x")).to_lowercase()),
                    format!("highlevel.OverTime(r, query, {}, {}, {span}, {series}, {values})", quote(&m), quote(&column_of(app, &model, s(b, "x")))),
                )
            }
            "chart" => {
                let m = measure(app, &model, s(b, "measure"));
                let labels = match b.get("x_target").and_then(Value::as_str) {
                    Some(target) => format!(
                        "func(ctx context.Context, keys []string) (map[string]string, error) {{\n\t\treturn highlevel.Labels[{}]({}, keys, {})\n\t}}",
                        model_type(target),
                        ctx_in(app, target, "ctx"),
                        quote(s(b, "x_label"))
                    ),
                    None => "nil".to_string(),
                };
                (
                    format!("{what}: by {}.", words(s(b, "x")).to_lowercase()),
                    format!(
                        "highlevel.ByField(r, query, {}, {}, {}, {}, {labels}, {}, {span})",
                        quote(&m),
                        quote(s(b, "x_column")),
                        quote(s(b, "x_kind")),
                        if b["x_values"].as_array().is_some_and(|v| !v.is_empty()) { texts(&texts_of(&b["x_values"])) } else { "nil".into() },
                        quote(&column_of(app, &model, "created_at"))
                    ),
                )
            }
            "list" | "timeline" => {
                let mut columns: Vec<String> = Vec::new();
                for key in ["show", "description", "meta", "badge", "date"] {
                    if let Some(k) = b.get(key).and_then(|c| c.get("key")).and_then(Value::as_str) {
                        columns.push(k.to_string());
                    }
                }
                let rows = self.linked_rows_func(&format!("{name}Rows"), &model, &columns, &pages::row_links(app, &model, b));
                shown = format!("\tshown := {}\n", self.shown(b, &model, &rows, &[], None, 1));
                (format!("{what}: the latest {many}."), format!("highlevel.RowsOf(r, query, {}, shown)", number(&b["limit"])))
            }
            "kanban" => {
                let columns = keys(b.get("card"));
                let rows = self.linked_rows_func(&format!("{name}Rows"), &model, &columns, &pages::row_links(app, &model, b));
                shown = format!("\tshown := {}\n", self.shown(b, &model, &rows, &[], None, 1));
                let movable = if b["movable"] == json!(true) {
                    let go = format!("return {}", may(app, &model, "update", "user, record"));
                    shown.push_str(&format!("\tmovable := {}\n", lit(&format!("func(record *{}) bool", model_type(&model)), &go, 1)));
                    "movable"
                } else {
                    "nil"
                };
                (
                    format!("{what}: {many} in a lane for each {}.", words(s(b, "group")).to_lowercase()),
                    format!("highlevel.Board(r, query, {}, {}, {}, shown, {movable})", quote(s(b, "column")), texts(&texts_of(&b["values"])), number(&b["limit"])),
                )
            }
            _ => return,
        };
        let ctx_line = if before.iter().any(|l| l.contains("ctx")) { "\tvar ctx context.Context = r\n" } else { "" };
        let before: String = before.iter().map(|l| format!("\t{l}\n")).collect();
        let text = format!(
            "\n{}func {name}({params}) (highlevel.Ordered, error) {{\n\tif !{hidden} {{\n\t\treturn nil, nil\n\t}}\n{ctx_line}{before}\tquery := {query}\n{shown}\treturn {read}\n}}\n",
            go::comment(&format!("{name} is {}", lower_start(&about)), "")
        );
        self.push(&name, text);
    }

    /// How a block shows its records: their rows, the address of each one's
    /// page, and what else the user may do to each.
    fn shown(&mut self, b: &Value, model: &str, rows: &str, can: &[(String, String)], edit: Option<(String, String)>, depth: usize) -> String {
        let app = self.app;
        let ty = model_type(model);
        let inner = depth + 1;
        let mut fields = vec![format!("Rows: {rows}")];
        if let Some(link) = b.get("link").and_then(Value::as_str) {
            let go = format!("return highlevel.Link(r, {}, {}, \"record\", record.ID)", may(app, model, "show", "user, record"), quote(&format!("highlevel.{}.show", table_name(link))));
            fields.push(format!("Link: {}", lit(&format!("func(record *{ty}) any"), &go, inner)));
        }
        if !can.is_empty() {
            let list: Vec<String> = can
                .iter()
                .map(|(key, allows)| format!("{}{{Key: {}, Allows: {}}},\n", tabs(inner + 1), quote(key), lit(&format!("func(record *{ty}) bool"), &format!("return {allows}"), inner + 1)))
                .collect();
            fields.push(format!("Can: []highlevel.Can[{ty}]{{\n{}{}}}", list.concat(), tabs(inner)));
        }
        if let Some((to, values)) = edit {
            let go = format!("return highlevel.Link(r, {}, {}, \"record\", record.ID)", may(app, model, "update", "user, record"), quote(&to));
            fields.push(format!("Edit: {}", lit(&format!("func(record *{ty}) any"), &go, inner)));
            fields.push(format!("Values: {values}"));
        }
        if fields.len() == 1 {
            return format!("highlevel.Shown[{ty}]{{{}}}", fields[0]);
        }
        let list: String = fields.iter().map(|f| format!("{}{f},\n", tabs(inner))).collect();
        format!("highlevel.Shown[{ty}]{{\n{list}{}}}", tabs(depth))
    }

    /// A table's functions: the page of rows it reads, the records it is
    /// about, and how it shows them and what can be done to them.
    fn table(&mut self, page: &PageInfo, place: &Place, b: &Value) {
        let app = self.app;
        let id = s(b, "id");
        let model = s(b, "model").to_string();
        let ty = model_type(&model);
        let name = block_func(place, id);
        let record = page.record();
        let params = page_params(page);
        let args = page_args(page);
        let what = b.get("title").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| words(id));
        let many = words(&table_name(&model)).to_lowercase();
        let e = app.entity(&model);

        // The records: its `where`, and the page's record in it.
        let (query, before) = self.query(&json!({ "where": b.get("where").cloned().unwrap_or(Value::Null) }), &model, false, record);
        let before: String = before.iter().map(|l| format!("\t{l}\n")).collect();
        let ctx_line = if before.contains("ctx") { "\tvar ctx context.Context = r\n" } else { "" };
        self.push(
            &format!("{name}Query"),
            format!(
                "\n// {name}Query is the {many} the {id} table is about.\nfunc {name}Query({params}) *model.Builder[{ty}] {{\n{ctx_line}{before}\treturn {query}\n}}\n"
            ),
        );

        // How it searches: a field of its own, or of the records one points to or has.
        let mut search = Vec::new();
        for path in texts_of(&b["search"]) {
            match path.split_once('.') {
                None => search.push(format!("{{Column: {}}}", quote(&column_of(app, &model, &path)))),
                Some((head, field)) => {
                    let Some(f) = e.and_then(|e| e.field(head)) else { continue };
                    let target = f.target.clone().unwrap_or_default();
                    let (_, table) = go::table_of(app, &target);
                    let column = column_of(app, &target, field);
                    if f.kind == "belongs_to" {
                        search.push(format!("{{Column: {}, Table: {}, Key: {}, Back: \"id\"}}", quote(&column), quote(&table), quote(f.column.as_deref().unwrap_or_default())));
                    } else if f.kind == "has_many" {
                        let back = app
                            .entity(&target)
                            .and_then(|t| t.fields.iter().find(|g| g.kind == "belongs_to" && g.target.as_deref() == Some(model.as_str())))
                            .and_then(|g| g.column.clone())
                            .unwrap_or_default();
                        search.push(format!("{{Column: {}, Table: {}, Key: \"id\", Back: {}}}", quote(&column), quote(&table), quote(&back)));
                    }
                }
            }
        }
        let filters: Vec<String> = b["filters"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|f| {
                let mut parts = vec![format!("Name: {}", quote(s(f, "name"))), format!("Column: {}", quote(s(f, "column"))), format!("Kind: {}", quote(s(f, "kind")))];
                if f.get("values").is_some_and(Value::is_array) {
                    parts.push(format!("Values: {}", texts(&texts_of(&f["values"]))));
                }
                format!("{{{}}}", parts.join(", "))
            })
            .collect();
        let mut views = Vec::new();
        for v in b["views"].as_array().into_iter().flatten() {
            let narrowed = self.narrowing(v.get("where"), &model, record);
            let sig = format!("func(query *model.Builder[{ty}]) *model.Builder[{ty}]");
            views.push(format!("{{Key: {}, Narrow: {}}}", quote(s(v, "key")), lit(&sig, &format!("return {narrowed}"), 3)));
        }
        let sorts: Vec<String> = b["columns"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| Some(format!("{}: {}", quote(c["key"].as_str()?), quote(c.get("sort")?.as_str()?))))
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
            .map(|g| format!("{{Name: {}, Column: {}, Kind: {}}}", quote(s(g, "name")), quote(s(g, "column")), quote(s(g, "kind"))))
            .collect();
        let summaries: Vec<String> = b["columns"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| Some(format!("{{Key: {}, How: {}, Column: {}}}", quote(s(c, "key")), quote(c.get("summary")?.as_str()?), quote(&column_of(app, &model, s(c, "key"))))))
            .collect();

        // What can be done to its rows, each guarded by the policy, row by row.
        let mut can: Vec<(String, String)> = Vec::new();
        let mut actions: Vec<String> = Vec::new();
        let endpoints = controller_of(app, &model).map(|c| c.endpoints.clone()).unwrap_or_default();
        for a in b["actions"].as_array().into_iter().flatten() {
            let key = s(a, "key");
            match s(a, "kind") {
                "delete" => {
                    let allows = may(app, &model, "delete", "user, record");
                    can.push((key.to_string(), allows.clone()));
                    let run = lit(&format!("func(ctx context.Context, record *{ty}, _ map[string]any) error"), &format!("return model.Delete({}, record)", ctx_in(app, &model, "ctx")), 4);
                    actions.push(format!(
                        "{}: {{\n\t\t\t\tAllows: {},\n\t\t\t\tRun: {run},\n\t\t\t}}",
                        quote(key),
                        lit(&format!("func(record *{ty}) bool"), &format!("return {allows}"), 4)
                    ));
                }
                "endpoint" => {
                    let Some(e) = endpoints.iter().find(|e| e.name == key) else { continue };
                    let Some(action) = app.action(&e.action) else { continue };
                    let on_record = e.on == "record";
                    let allows = may(app, &model, &e.name, if on_record { "user, record" } else { "user" });
                    can.push((key.to_string(), allows.clone()));
                    let inputs: Vec<&ParamInfo> = action.params.iter().skip(usize::from(on_record)).collect();
                    let mut lines = String::new();
                    let mut passed = vec!["ctx".to_string()];
                    if on_record {
                        passed.push("record".to_string());
                    }
                    for input in &inputs {
                        passed.push(go::input_value(app, input, &mut lines));
                    }
                    let lines = lines.replace("return highlevel.Failure(r, err)", "return err").replace("(r, ", "(ctx, ");
                    let call = format!("logic.{}({})", studly(&action.name), passed.join(", "));
                    // Scoped: finding a record the action is given has declared `err` already.
                    let run = if action.returns.is_some() { format!("if _, err := {call}; err != nil {{\n\t\treturn err\n\t}}\n\treturn nil") } else { format!("return {call}") };
                    let input = if inputs.is_empty() { "_" } else { "passed" };
                    // The action's lines, as the API's handler has them a level in, here four levels deeper.
                    let body: String = format!("{lines}\t{run}\n").lines().map(|l| format!("\t\t\t\t{l}\n")).collect();
                    let rules = if inputs.is_empty() {
                        String::new()
                    } else {
                        let checks: String = inputs.iter().map(|p| go::input_rule(app, p).text().replacen("\t\t", "\t\t\t\t\t", 1)).collect();
                        format!("\t\t\t\tRules: []highlevel.Rule{{\n{checks}\t\t\t\t}},\n")
                    };
                    actions.push(format!(
                        "{}: {{\n\t\t\t\tAllows: {},\n{rules}\t\t\t\tRun: func(ctx context.Context, record *{ty}, {input} map[string]any) error {{\n{body}\t\t\t\t}},\n\t\t\t}}",
                        quote(key),
                        lit(&format!("func(record *{ty}) bool"), &format!("return {allows}"), 4)
                    ));
                }
                _ => {}
            }
        }
        let mut edits = Vec::new();
        for c in b["columns"].as_array().into_iter().flatten().filter(|c| c["editable"] == json!(true)) {
            let field = s(c, "field");
            let column = column_of(app, &model, field);
            let rule = if s(c, "kind") == "boolean" {
                format!("highlevel.Rule{{Name: {}, Kind: highlevel.KindBoolean, Required: true}}", quote(&column))
            } else {
                format!("highlevel.Rule{{Name: {}, Kind: highlevel.KindOneOf, Required: true, Values: {}}}", quote(&column), texts(&texts_of(&c["values"])))
            };
            edits.push(format!("{}: {{Column: {}, Rule: {rule}}}", quote(field), quote(&column)));
            if !can.iter().any(|(k, _)| k == "update") {
                can.push(("update".to_string(), may(app, &model, "update", "user, record")));
            }
        }

        // A row of a relation is changed in a dialog: where its form is sent, and what it starts with.
        let edit = b["edit"]["fields"].as_array().map(|fields| {
            let columns: Vec<String> = fields.iter().filter_map(|f| f.get("name").and_then(Value::as_str).map(str::to_string)).collect();
            let values = self.rows_func(&format!("{name}Values"), &model, &columns, false);
            (format!("highlevel.{}.update", table_name(&model)), values)
        });
        let rows = self.linked_rows_func(&format!("{name}Rows"), &model, &table_paths(b), &pages::row_links(app, &model, b));
        let shown = self.shown(b, &model, &rows, &can, edit, 2);

        let mut spec = vec![format!("ID: {}", quote(id))];
        if !search.is_empty() {
            spec.push(format!("Search: []highlevel.Searched{{{}}}", search.join(", ")));
        }
        if !filters.is_empty() {
            spec.push(format!("Filters: []highlevel.Filter{{\n{}\t\t}}", filters.iter().map(|f| format!("\t\t\t{f},\n")).collect::<String>()));
        }
        if !views.is_empty() {
            spec.push(format!("Views: []highlevel.View[{ty}]{{\n{}\t\t}}", views.iter().map(|v| format!("\t\t\t{v},\n")).collect::<String>()));
        }
        spec.push(format!("Sorts: map[string]string{{{}}}", sorts.join(", ")));
        spec.push(format!("Sort: {}", quote(&sort)));
        spec.push(format!("PerPage: {}", number(&b["per_page"])));
        spec.push(format!("Sizes: []int{{{}}}", b["page_sizes"].as_array().into_iter().flatten().map(number).collect::<Vec<_>>().join(", ")));
        if !groups.is_empty() {
            spec.push(format!("Groups: []highlevel.Grouping{{{}}}", groups.join(", ")));
        }
        if let Some(group) = b["group"].as_str() {
            spec.push(format!("Group: {}", quote(group)));
        }
        if !summaries.is_empty() {
            spec.push(format!("Summaries: []highlevel.Summary{{{}}}", summaries.join(", ")));
        }
        spec.push(format!("Shown: {shown}"));
        if !actions.is_empty() {
            spec.push(format!("Actions: map[string]highlevel.Action[{ty}]{{\n{}\t\t}}", actions.iter().map(|a| format!("\t\t\t{a},\n")).collect::<String>()));
        }
        if !edits.is_empty() {
            spec.push(format!("Edits: map[string]highlevel.Edit{{\n{}\t\t}}", edits.iter().map(|e| format!("\t\t\t{e},\n")).collect::<String>()));
            let go = format!("return {}", may(app, &model, "update", "user, record"));
            spec.push(format!("Updates: {}", lit(&format!("func(record *{ty}) bool"), &go, 2)));
        }
        // What a downloaded file has: each column, and the line under it, by its label and kind.
        if pages::exports(b) {
            let out: Vec<String> = b["export"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|e| format!("\t\t\t{{Key: {}, Label: {}, Kind: {}}},\n", quote(s(e, "key")), quote(s(e, "label")), quote(s(e, "kind"))))
                .collect();
            let paths: Vec<String> = b["export"].as_array().into_iter().flatten().map(|e| s(e, "key").to_string()).collect();
            let cells = self.cells_func(&format!("{name}Cells"), &model, &paths);
            spec.push(format!("Lists: {}", may(app, &model, "list", "user")));
            spec.push(format!("Exports: []highlevel.ExportColumn{{\n{}\t\t}}", out.concat()));
            spec.push(format!("Cells: {cells}"));
            spec.push(format!("File: {}", quote(&file_name(b, &model))));
        }
        // Records made from a file's rows: the model's own rules for a new one
        // check each, and a field that names a record finds it by what it is called.
        if pages::imports(b) {
            if let Some(import) = self.import(b, &model, record.is_some()) {
                spec.push(format!("Import: {import}"));
            }
        }
        let spec: String = spec.iter().map(|f| format!("\t\t{f},\n")).collect();
        self.push(
            &format!("{name}Table"),
            format!("\n// {name}Table is how the {id} table shows its rows, and what can be done to them.\nfunc {name}Table({params}) highlevel.TableBlock[{ty}] {{\n\treturn highlevel.TableBlock[{ty}]{{\n{spec}\t}}\n}}\n"),
        );
        let hidden = may(app, &model, "list", "user");
        self.push(
            &name,
            format!(
                "\n// {name} is {}: a page of {many}, as the user searches, filters, sorts and groups it.\nfunc {name}({params}) (highlevel.Ordered, error) {{\n\tif !{hidden} {{\n\t\treturn nil, nil\n\t}}\n\treturn highlevel.ReadTable(r, r, {name}Query({args}), {name}Table({args}))\n}}\n",
                lower_start(&what)
            ),
        );
    }

    /// How a table makes records from a file's rows.
    fn import(&mut self, b: &Value, model: &str, on_record: bool) -> Option<String> {
        let app = self.app;
        let c = controller_of(app, model)?;
        let e = app.entity(model)?;
        let ty = model_type(model);
        let request_fields: Vec<&FieldInfo> = c
            .requests
            .get("create")
            .and_then(|r| app.requests.iter().find(|q| q.api == c.api && &q.name == r))
            .map(|q| q.fields.iter().filter_map(|f| e.field(f)).collect())
            .unwrap_or_default();
        let rules: String = request_fields.iter().filter_map(|f| go::field_rule(app, e, f, false)).map(|r| r.text().replacen("\t\t", "\t\t\t\t", 1).replace("Except: except", "Except: 0")).collect();
        let mut fields = String::new();
        for f in b["import"]["fields"].as_array().into_iter().flatten() {
            let kind = s(f, "kind");
            let mut parts = vec![format!("Name: {}", quote(s(f, "name"))), format!("Label: {}", quote(s(f, "label"))), format!("Kind: {}", quote(kind))];
            match kind {
                "enum" => parts.push(format!("Values: {}", texts(&texts_of(&f["values"])))),
                "belongs_to" => {
                    let target = s(f, "options");
                    let mut names: Vec<String> = label_column(app, target).into_iter().collect();
                    if let Some(t) = app.entity(target) {
                        names.extend(t.fields.iter().filter(|f| f.kind == "email").filter_map(|f| f.column.clone()));
                    } else if target == USER {
                        names.push("email".into());
                    }
                    names.dedup();
                    let (connection, table) = go::table_of(app, target);
                    parts.push(format!("Names: &highlevel.Names{{Table: highlevel.Table{{Connection: {}, Name: {}}}, Columns: {}}}", quote(&connection), quote(&table), texts(&names)));
                }
                _ => {}
            }
            fields.push_str(&format!("\t\t\t\t{{{}}},\n", parts.join(", ")));
        }
        let given = match b["relation"]["column"].as_str() {
            Some(column) if on_record => format!("\t\t\tGiven: highlevel.Ordered{{{}}},\n", entry(column, "record.ID")),
            _ => String::new(),
        };
        let defaults: Vec<String> = e
            .fields
            .iter()
            .filter(|f| f.column.is_some())
            .filter_map(|f| go::starting_value(f).map(|v| format!("{}: {v}", go_field(f.column.as_deref().unwrap_or_default()))))
            .collect();
        Some(format!(
            "&highlevel.Import{{\n\t\t\tAllowed: {},\n\t\t\tFields: []highlevel.ImportField{{\n{fields}\t\t\t}},\n\t\t\tRules: []highlevel.Rule{{\n{rules}\t\t\t}},\n{given}\t\t\tMake: func(ctx context.Context, passed map[string]any) error {{\n\t\t\t\trecord := {ty}{{{}}}\n\t\t\t\trecord.Fill(passed)\n\t\t\t\treturn model.Create(ctx, &record)\n\t\t\t}},\n\t\t}}",
            may(app, model, "create", "user"),
            defaults.join(", ")
        ))
    }

    // --------------------------------------------------------- links

    /// The links of a header's buttons: an address, a form's target, or
    /// nothing when the user may not use it.
    fn button_links(&mut self, page: &PageInfo, b: &Value, links: &mut Vec<String>) {
        let app = self.app;
        let id = s(b, "id");
        for button in b["buttons"].as_array().into_iter().flatten() {
            let key = format!("{id}.{}", s(button, "key"));
            let model = s(button, "model").to_string();
            let table = table_name(&model);
            let value = match s(button, "kind") {
                "create" => format!("highlevel.Link(r, {}, {})", may(app, &model, "create", "user"), quote(&format!("highlevel.{table}.create"))),
                "delete" if page.record().is_some() => {
                    format!("highlevel.Target(r, {}, \"delete\", {}, \"record\", record.ID)", may(app, &model, "delete", "user, record"), quote(&format!("highlevel.{table}.destroy")))
                }
                "endpoint" => self.endpoint_target(page, button),
                "link" => {
                    let to = s(button, "to");
                    match to.strip_prefix("page:") {
                        Some(name) => format!("highlevel.RouteTo(r, {})", quote(&format!("highlevel.pages.{}", snake(name)))),
                        None => format!("urls.To(r, {})", quote(to)),
                    }
                }
                _ => continue,
            };
            links.push(entry(&key, &value));
        }
    }

    fn endpoint_target(&mut self, page: &PageInfo, e: &Value) -> String {
        let app = self.app;
        let model = s(e, "model").to_string();
        let name = s(e, "endpoint");
        let route = quote(&format!("highlevel.{}.{name}", table_name(&model)));
        if s(e, "on") == "record" && page.record().is_some() {
            if crowded(app, &model) {
                let route = quote(&format!("highlevel.{}.{ENDPOINT}", table_name(&model)));
                return format!(
                    "highlevel.Target(r, {}, \"post\", {route}, \"record\", record.ID, \"endpoint\", {})",
                    may(app, &model, name, "user, record"),
                    quote(&name.replace('_', "-"))
                );
            }
            format!("highlevel.Target(r, {}, \"post\", {route}, \"record\", record.ID)", may(app, &model, name, "user, record"))
        } else {
            format!("highlevel.Target(r, {}, \"post\", {route})", may(app, &model, name, "user"))
        }
    }

    /// A form's target and what it starts with.
    fn form(&mut self, b: &Value) -> String {
        let app = self.app;
        let model = s(b, "model").to_string();
        let table = table_name(&model);
        let fields: Vec<&Value> = b["fields"].as_array().into_iter().flatten().collect();
        if s(b, "mode") == "update" {
            let values: Vec<String> = fields.iter().map(|f| entry(s(f, "name"), &shown(app, &model, s(f, "name"), "record", "r"))).collect();
            format!(
                "highlevel.Form(r, {}, \"patch\", {}, {}, \"record\", record.ID)",
                may(app, &model, "update", "user, record"),
                ordered(&values, 4),
                quote(&format!("highlevel.{table}.update"))
            )
        } else {
            // A record that belongs to a user starts out as the signed-in user's.
            let mine: Vec<String> = fields.iter().filter(|f| s(f, "options") == USER).map(|f| entry(s(f, "name"), "user.ID")).collect();
            let values = if mine.is_empty() { "nil".to_string() } else { format!("highlevel.Ordered{{{}}}", mine.join(", ")) };
            format!("highlevel.Form(r, {}, \"post\", {values}, {})", may(app, &model, "create", "user"), quote(&format!("highlevel.{table}.store")))
        }
    }

    // --------------------------------------------------------- a page

    /// A page's handlers and functions.
    fn page(&mut self, page: &PageInfo, place: &Place) {
        let app = self.app;
        let server: Vec<&Value> = page.server_blocks();
        let boards: Vec<&Value> = server.iter().copied().filter(|b| s(b, "type") == "kanban" && b["movable"] == json!(true)).collect();
        let record = page.record().map(str::to_string);
        let params = page_params(page);
        let args = page_args(page);
        let opens = own(place, "opens");

        // Who may open it.
        let (gate, about) = match (page.view.as_str(), page.model.as_deref()) {
            ("list", Some(m)) => (may(app, m, "list", "user"), "who opens the page".to_string()),
            ("create", Some(m)) => (may(app, m, "create", "user"), "who opens the page".to_string()),
            ("record", Some(m)) => {
                let shows = controller_of(app, m).is_some_and(|c| c.operations.iter().any(|o| o == "show"));
                (may(app, m, if shows { "show" } else { "update" }, "user, record"), format!("who opens the page and the {} it is about", words(m).to_lowercase()))
            }
            _ => (format!("policies.Open{}(user)", go_name(&page.name)), "who opens the page".to_string()),
        };
        let (opened, take) = match &record {
            Some(m) => (
                format!(
                    "\n// {opens} is {about}, or the answer when they may not.\nfunc {opens}(r *web.Request) (*models.User, *{}, *web.Response) {{\n\tuser := models.CurrentUser(r)\n\trecord, refused := found(r)\n\tif refused != nil {{\n\t\treturn nil, nil, refused\n\t}}\n\tif !{gate} {{\n\t\treturn nil, nil, highlevel.Forbidden()\n\t}}\n\treturn user, record, nil\n}}\n",
                    model_type(m)
                ),
                format!("\tuser, record, refused := {opens}(r)\n\tif refused != nil {{\n\t\treturn refused\n\t}}\n"),
            ),
            None => (
                format!(
                    "\n// {opens} is {about}, or the answer when they may not.\nfunc {opens}(r *web.Request) (*models.User, *web.Response) {{\n\tuser := models.CurrentUser(r)\n\tif !{gate} {{\n\t\treturn nil, highlevel.Forbidden()\n\t}}\n\treturn user, nil\n}}\n"
                ),
                format!("\tuser, refused := {opens}(r)\n\tif refused != nil {{\n\t\treturn refused\n\t}}\n"),
            ),
        };

        // Links and forms, decided as the page is drawn.
        let mut links: Vec<String> = Vec::new();
        let mut forms: Vec<String> = Vec::new();
        let block_params = |id: &str| if record.is_some() { format!(", \"record\", record.ID, \"block\", {}", quote(id)) } else { format!(", \"block\", {}", quote(id)) };
        for b in page.all_blocks() {
            let id = s(b, "id");
            match s(b, "type") {
                "header" => self.button_links(page, b, &mut links),
                "form" => forms.push(entry(id, &self.form(b))),
                "action" => forms.push(entry(id, &self.endpoint_target(page, b))),
                _ => {}
            }
            if component(s(b, "type")).is_some_and(|c| c.server) {
                links.push(entry(&format!("{id}.data"), &format!("highlevel.RouteTo(r, {}{})", quote(&format!("{}.data", place.route)), block_params(id))));
            }
        }
        for b in &boards {
            let id = s(b, "id");
            links.push(entry(&format!("{id}.move"), &format!("highlevel.RouteTo(r, {}{})", quote(&format!("{}.move", place.route)), block_params(id))));
        }
        let acting: Vec<&Value> = server.iter().copied().filter(|b| pages::acts(b)).collect();
        for b in &acting {
            let id = s(b, "id");
            links.push(entry(&format!("{id}.act"), &format!("highlevel.RouteTo(r, {}{})", quote(&format!("{}.act", place.route)), block_params(id))));
        }
        let importing: Vec<&Value> = server.iter().copied().filter(|b| pages::imports(b)).collect();
        for b in &importing {
            let id = s(b, "id");
            links.push(entry(
                &format!("{id}.import"),
                &format!("highlevel.Link(r, {}, {}{})", may(app, s(b, "model"), "create", "user"), quote(&format!("{}.import", place.route)), block_params(id)),
            ));
        }
        let exporting: Vec<&Value> = server.iter().copied().filter(|b| pages::exports(b)).collect();
        for b in &exporting {
            let id = s(b, "id");
            links.push(entry(&format!("{id}.export"), &format!("highlevel.RouteTo(r, {}{})", quote(&format!("{}.export", place.route)), block_params(id))));
        }
        // A table with nothing in it offers to make the first record, when the user may.
        for b in server.iter().filter(|b| s(b, "type") == "table" && b["create"] == json!(true)) {
            let model = s(b, "model").to_string();
            let table = table_name(&model);
            links.push(entry(&format!("{}.create", s(b, "id")), &format!("highlevel.Link(r, {}, {})", may(app, &model, "create", "user"), quote(&format!("highlevel.{table}.create")))));
            // A relation's table makes one in a dialog, sent where the model's own form is.
            if b["form"].is_object() {
                links.push(entry(&format!("{}.store", s(b, "id")), &format!("highlevel.Link(r, {}, {})", may(app, &model, "create", "user"), quote(&format!("highlevel.{table}.store")))));
            }
        }
        for m in pages::option_models(page) {
            links.push(entry(&format!("options.{m}"), &format!("highlevel.RouteTo(r, \"highlevel.options\", \"model\", {})", quote(&snake(&m)))));
        }

        // The page.
        let mut props = Vec::new();
        let mut shown_record = String::new();
        if let Some(m) = &record {
            let rows = self.linked_rows_func(&format!("{}Rows", own(place, "record")), m, &record_columns(page), &pages::record_links(app, page));
            shown_record = format!("\tshown, err := highlevel.One(r, *record, {rows})\n\tif err != nil {{\n\t\treturn highlevel.Broken(r, err)\n\t}}\n");
            props.push("\t\t\"record\": shown,\n".to_string());
        }
        // A page with no links has them as an empty list, as PHP writes an empty array.
        let links = if links.is_empty() { "[]any{}".to_string() } else { ordered(&links, 3) };
        props.push(format!("\t\t\"links\": {links},\n"));
        if !forms.is_empty() {
            props.push(format!("\t\t\"forms\": {},\n", ordered(&forms, 3)));
        }
        let blocks = own(place, "blocks");
        let block = own(place, "block");
        if !server.is_empty() {
            props.push(format!("\t\t\"data\": inertia.Defer(func(context.Context) (highlevel.Ordered, error) {{\n\t\t\treturn {blocks}({args})\n\t\t}}),\n"));
        }
        let doc = match page.view.as_str() {
            "list" => format!("is the table of {}, and what else its page shows.", words(&table_name(page.model.as_deref().unwrap_or_default())).to_lowercase()),
            "create" => format!("is the form for a new {}.", words(page.model.as_deref().unwrap_or_default()).to_lowercase()),
            "record" => format!("is one {}: what it is, and what can be done to it.", words(page.model.as_deref().unwrap_or_default()).to_lowercase()),
            _ => format!("is {}: {} blocks.", page.title, page.all_blocks().len()),
        };
        let render = studly(&place.render);
        self.push(&opens, opened);
        let props = props.concat();
        // A page whose links and blocks do not ask who is signed in leaves them out: Go refuses a name nothing reads.
        let take_render = if reads_word(&props, "user") { take.clone() } else { take.replacen("\tuser, ", "\t_, ", 1) };
        self.push(
            &render,
            format!(
                "\n{}func {render}(r *web.Request) *web.Response {{\n{take_render}{shown_record}\treturn inertia.Render({}, inertia.Props{{\n{props}\t}})\n}}\n",
                go::comment(&format!("{render} {doc}"), ""),
                quote(&place.page),
            ),
        );

        if !server.is_empty() {
            let ids: Vec<String> = server.iter().map(|b| s(b, "id").to_string()).collect();
            let cases: String = server.iter().map(|b| format!("\tcase {}:\n\t\treturn {}({args})\n", quote(s(b, "id")), block_func(place, s(b, "id")))).collect();
            self.push(
                &blocks,
                format!(
                    "\n// {blocks} is what every block that reads records shows, for the page's first paint.\nfunc {blocks}({params}) (highlevel.Ordered, error) {{\n\treturn highlevel.Blocks({}, func(id string) (highlevel.Ordered, error) {{\n\t\treturn {block}({args}, id)\n\t}})\n}}\n",
                    texts(&ids)
                ),
            );
            self.push(
                &block,
                format!("\n// {block} is one block of the page that reads records, by its id.\nfunc {block}({params}, id string) (highlevel.Ordered, error) {{\n\tswitch id {{\n{cases}\t}}\n\treturn nil, highlevel.ErrNoBlock\n}}\n"),
            );
            let data = handler(place, "data");
            self.push(
                &data,
                format!(
                    "\n// {data} is one block's records again, as JSON: when the user searches,\n// sorts, pages or sets the range.\nfunc {data}(r *web.Request) *web.Response {{\n{take}\tdata, err := {block}({args}, r.PathValue(\"block\"))\n\treturn highlevel.PageAnswer(r, data, err)\n}}\n"
                ),
            );
        }
        if !boards.is_empty() {
            let name = handler(place, "move");
            let cases: String = boards
                .iter()
                .map(|b| {
                    let model = s(b, "model");
                    format!(
                        "\tcase {}:\n\t\treturn highlevel.MoveCard({}, r, {}, {}, {}, func(record *{}) bool {{ return {} }})\n",
                        quote(s(b, "id")),
                        ctx_in(app, model, "r"),
                        quote(model),
                        quote(s(b, "column")),
                        texts(&texts_of(&b["values"])),
                        model_type(model),
                        may(app, model, "update", "user, record")
                    )
                })
                .collect();
            self.push(
                &name,
                format!(
                    "\n// {name} moves a card to another lane of a board: its field is set, when\n// the user may update the record.\nfunc {name}(r *web.Request) *web.Response {{\n{take}\tswitch r.PathValue(\"block\") {{\n{cases}\t}}\n\treturn highlevel.NotFound()\n}}\n"
                ),
            );
        }
        let table_cases = |list: &[&Value], call: &dyn Fn(&str, &Value) -> String| -> String {
            list.iter().map(|b| format!("\tcase {}:\n\t\treturn {}\n", quote(s(b, "id")), call(&block_func(place, s(b, "id")), b))).collect()
        };
        if !acting.is_empty() {
            let name = handler(place, "act");
            let ctx = |b: &Value| ctx_in(app, s(b, "model"), "r");
            let cases = table_cases(&acting, &|f, b| format!("highlevel.Act({}, r, {f}Query({args}), {f}Table({args}))", ctx(b)));
            self.push(
                &name,
                format!("\n// {name} does something to rows of a table: one, the ones chosen, or every\n// one that matches, each as its policy allows.\nfunc {name}(r *web.Request) *web.Response {{\n{take}\tswitch r.PathValue(\"block\") {{\n{cases}\t}}\n\treturn highlevel.NotFound()\n}}\n"),
            );
        }
        if !importing.is_empty() {
            let name = handler(place, "import");
            let cases = table_cases(&importing, &|f, b| format!("highlevel.ImportRows({}, r, {f}Table({args}))", ctx_in(app, s(b, "model"), "r")));
            self.push(
                &name,
                format!("\n// {name} makes records from the rows of a CSV file, or only checks them,\n// as the form for a new one checks them.\nfunc {name}(r *web.Request) *web.Response {{\n{take}\tswitch r.PathValue(\"block\") {{\n{cases}\t}}\n\treturn highlevel.NotFound()\n}}\n"),
            );
        }
        if !exporting.is_empty() {
            let name = handler(place, "export");
            let cases = table_cases(&exporting, &|f, b| format!("highlevel.ExportRows({}, r, {f}Query({args}), {f}Table({args}))", ctx_in(app, s(b, "model"), "r")));
            self.push(
                &name,
                format!("\n// {name} is a table's rows as a CSV or an Excel file: the ones that match,\n// or the ones chosen.\nfunc {name}(r *web.Request) *web.Response {{\n{take}\tswitch r.PathValue(\"block\") {{\n{cases}\t}}\n\treturn highlevel.NotFound()\n}}\n"),
            );
        }
        for b in &server {
            self.block(page, place, b);
        }
    }

    // --------------------------------------------------------- forms sent

    /// The handlers a model's forms are sent to, as the API's rules,
    /// policies and actions take them, answered with a toast and a redirect.
    fn screen(&mut self, c: &ControllerInfo, record_page: bool) {
        let app = self.app;
        let Some(e) = app.entity(&c.entity) else { return };
        let name = e.name.as_str();
        let ty = model_type(name);
        let ctx = ctx_in(app, name, "r");
        let one = words(name);
        let has = |op: &str| c.operations.iter().any(|o| o == op);
        let key = table_name(name);
        let route = |op: &str| format!("highlevel.{key}.{op}");
        let after_write = if record_page {
            format!("web.RedirectRoute({}, \"record\", record.ID)", quote(&route("show")))
        } else if has("list") {
            format!("web.RedirectRoute({})", quote(&route("index")))
        } else {
            "web.Back()".to_string()
        };
        let request_fields = |op: &str| -> Vec<&FieldInfo> {
            c.requests
                .get(op)
                .and_then(|r| app.requests.iter().find(|q| q.api == c.api && &q.name == r))
                .map(|q| q.fields.iter().filter_map(|f| e.field(f)).collect())
                .unwrap_or_default()
        };
        let sent = "\tsent, err := highlevel.Sent(r)\n\tif err != nil {\n\t\treturn highlevel.Broken(r, err)\n\t}\n";
        let checked = |rules: &str| format!("\tpassed, wrong := highlevel.Check(r, highlevel.Database{{}}, {rules}, sent)\n\tif wrong != nil {{\n\t\treturn highlevel.SendBack(r, wrong)\n\t}}\n");
        let lower = one.to_lowercase();
        let a_one = a_word(&lower);
        let gate = |op: &str, args: &str| format!("\tif !{} {{\n\t\treturn highlevel.Forbidden()\n\t}}\n", may(app, name, op, args));
        let find = "\trecord, refused := found(r)\n\tif refused != nil {\n\t\treturn refused\n\t}\n";

        if has("create") {
            let checks: Vec<go::GoRule> = request_fields("create").iter().filter_map(|f| go::field_rule(app, e, f, false)).collect();
            self.push("storeRules", go::rules_func("storeRules", &format!("are what a new {lower} must be sent with."), &checks));
            let defaults: Vec<String> = e
                .fields
                .iter()
                .filter(|f| f.column.is_some())
                .filter_map(|f| go::starting_value(f).map(|v| format!("{}: {v}", go_field(f.column.as_deref().unwrap_or_default()))))
                .collect();
            let then = if record_page { after_write.clone() } else { after_write.replace("record.ID", "record.ID") };
            self.push(
                "Store",
                format!(
                    "\n// Store keeps a new {lower}: its policy and its rules are the API's.\nfunc Store(r *web.Request) *web.Response {{\n\tuser := models.CurrentUser(r)\n{}{sent}{}{}\trecord := {ty}{{{}}}\n\trecord.Fill(passed)\n\tif err := model.Create({ctx}, &record); err != nil {{\n\t\treturn highlevel.Broken(r, err)\n\t}}\n\treturn highlevel.Done(r, sent, {}, {then})\n}}\n",
                    gate("create", "user"),
                    checked("storeRules(0)"),
                    go::kept_files(e),
                    defaults.join(", "),
                    quote(&format!("{one} created."))
                ),
            );
        }
        if has("update") {
            let checks: Vec<go::GoRule> = request_fields("update").iter().filter_map(|f| go::field_rule(app, e, f, true)).collect();
            self.push(
                "updateRules",
                go::rules_func("updateRules", &format!("are what {a_one} may be changed with; `except` is its id, which may keep its own values."), &checks),
            );
            self.push(
                "Update",
                format!(
                    "\n// Update changes {a_one}: its policy and its rules are the API's.\nfunc Update(r *web.Request) *web.Response {{\n\tuser := models.CurrentUser(r)\n{find}{}{sent}{}{}\t// Only what differs is written, and only then is the record's time changed.\n\tif err := model.Update({ctx}, record, record.Changes(passed)); err != nil {{\n\t\treturn highlevel.Broken(r, err)\n\t}}\n\treturn highlevel.Done(r, sent, {}, {after_write})\n}}\n",
                    gate("update", "user, record"),
                    checked("updateRules(record.ID)"),
                    go::kept_files(e),
                    quote(&format!("{one} saved."))
                ),
            );
        }
        if has("delete") {
            let away = if has("list") { format!("web.RedirectRoute({})", quote(&route("index"))) } else { "web.RedirectRoute(\"dashboard\")".to_string() };
            self.push(
                "Destroy",
                format!(
                    "\n// Destroy deletes {a_one}.\nfunc Destroy(r *web.Request) *web.Response {{\n\tuser := models.CurrentUser(r)\n{find}{}\tif err := model.Delete({ctx}, record); err != nil {{\n\t\treturn highlevel.Broken(r, err)\n\t}}\n\treturn highlevel.Done(r, nil, {}, {away})\n}}\n",
                    gate("delete", "user, record"),
                    quote(&format!("{one} deleted."))
                ),
            );
        }
        for ep in &c.endpoints {
            let Some(action) = app.action(&ep.action) else { continue };
            let on_record = ep.on == "record";
            let func = studly(&ep.name);
            let label = words(&ep.name);
            let mut body = String::from("\tuser := models.CurrentUser(r)\n");
            if on_record {
                body.push_str(find);
            }
            body.push_str(&gate(&ep.name, if on_record { "user, record" } else { "user" }));
            let mut args = vec!["r".to_string()];
            if on_record {
                args.push("record".to_string());
            }
            let inputs: Vec<&ParamInfo> = action.params.iter().skip(usize::from(on_record)).collect();
            if !inputs.is_empty() {
                let checks: Vec<go::GoRule> = inputs.iter().map(|p| go::input_rule(app, p)).collect();
                let rules_name = format!("{}Rules", go::lower_first(&func));
                self.push(&rules_name, go::rules_func(&rules_name, &format!("are what `{}` is sent with.", ep.name), &checks));
                body.push_str(sent);
                body.push_str(&checked(&format!("{rules_name}(0)")));
                for input in &inputs {
                    args.push(go::input_value(app, input, &mut body));
                }
            }
            let call = format!("logic.{}({})", studly(&action.name), args.join(", "));
            let done = |message: String, then: &str| format!("\treturn highlevel.Done(r, nil, {message}, {then})\n");
            let plain = quote(&format!("{label}: done."));
            match &action.returns {
                None => {
                    body.push_str(&format!("\tif err := {call}; err != nil {{\n\t\treturn highlevel.Refused(r, err)\n\t}}\n"));
                    body.push_str(&done(plain, "web.Back()"));
                }
                Some(ty) => {
                    let mut tail = String::new();
                    let record_kind = ty.kind == USER || app.entity(&ty.kind).is_some();
                    // In a call of more than one argument gofmt writes a sum without spaces.
                    let said = quote(&format!("{label}: "));
                    let (message, then) = if ty.kind == c.entity && !ty.list && record_page && !ty.optional {
                        (plain, format!("web.RedirectRoute({}, \"record\", result.ID)", quote(&route("show"))))
                    } else if ty.list {
                        (format!("{said}+highlevel.Counted(len(result))"), "web.Back()".to_string())
                    } else if ty.kind == "boolean" {
                        (format!("{said}+highlevel.YesNo(result)"), "web.Back()".to_string())
                    } else if record_kind {
                        (quote(&format!("{label}: done.")), "web.Back()".to_string())
                    } else {
                        (format!("{said}+highlevel.Said(result)"), "web.Back()".to_string())
                    };
                    tail.push_str(&done(message, &then));
                    if tail.contains("result") {
                        body.push_str(&format!("\tresult, err := {call}\n\tif err != nil {{\n\t\treturn highlevel.Refused(r, err)\n\t}}\n{tail}"));
                    } else {
                        body.push_str(&format!("\tif _, err := {call}; err != nil {{\n\t\treturn highlevel.Refused(r, err)\n\t}}\n{tail}"));
                    }
                }
            }
            let doc = format!("{func} is {label}: the {} action, as the `{}` endpoint of the API runs it.", action.name, ep.name);
            self.push(&func, format!("\n{}func {func}(r *web.Request) *web.Response {{\n{body}}}\n", go::comment(&doc, "")));
        }
    }

    /// The one handler of a model's endpoints on a record, by the name in the address.
    fn endpoint(&mut self, c: &ControllerInfo) {
        let app = self.app;
        if !crowded(app, &c.entity) {
            return;
        }
        let cases: String = c
            .endpoints
            .iter()
            .filter(|e| e.on == "record" && app.action(&e.action).is_some())
            .map(|e| format!("\tcase {}:\n\t\treturn {}(r)\n", quote(&e.name.replace('_', "-")), studly(&e.name)))
            .collect();
        self.imports.insert("net/http");
        self.push(
            "Endpoint",
            format!(
                "\n// Endpoint runs an endpoint on {}, by the name in the address.\nfunc Endpoint(r *web.Request) *web.Response {{\n\tswitch r.PathValue(\"endpoint\") {{\n{cases}\t}}\n\treturn web.Abort(http.StatusNotFound)\n}}\n",
                a_word(&words(&c.entity).to_lowercase())
            ),
        );
    }

    /// The record the address names, or the answer when there is none.
    fn found(&mut self, entity: &str) {
        let ty = model_type(entity);
        let ctx = ctx_in(self.app, entity, "r");
        self.push(
            "found",
            format!(
                "\n// found is the {} the address names, or the answer when there is none.\nfunc found(r *web.Request) (*{ty}, *web.Response) {{\n\tid, asked := highlevel.PathID(r, \"record\")\n\trecord, err := model.Find[{ty}]({ctx}, id)\n\tif db.IsNotFound(err) {{\n\t\treturn nil, highlevel.Missing({}, asked)\n\t}}\n\tif err != nil {{\n\t\treturn nil, highlevel.Broken(r, err)\n\t}}\n\treturn &record, nil\n}}\n",
                words(entity).to_lowercase(),
                quote(entity)
            ),
        );
    }
}

/// A value of a record as a page shows it, read from `recv`: a moment as an
/// ISO 8601 date, a file as its name and a link.
fn shown(app: &AppManifest, entity: &str, field: &str, recv: &str, ctx: &str) -> String {
    if entity == USER {
        return match field {
            "id" => format!("{recv}.ID"),
            "name" => format!("{recv}.Name"),
            "email" => format!("{recv}.Email"),
            "created_at" => format!("highlevel.ShownValue({recv}.CreatedAt)"),
            "updated_at" => format!("highlevel.ShownValue({recv}.UpdatedAt)"),
            "email_verified_at" => format!("highlevel.ShownValue({recv}.EmailVerifiedAt)"),
            "role" if app.uses_roles() => format!("{recv}.Role"),
            _ => "nil".to_string(),
        };
    }
    match field {
        "id" => return format!("{recv}.ID"),
        "created_at" => return format!("highlevel.ShownValue({recv}.CreatedAt)"),
        "updated_at" => return format!("highlevel.ShownValue({recv}.UpdatedAt)"),
        _ => {}
    }
    let Some(f) = app.entity(entity).and_then(|e| field_by(e, field)) else { return "nil".to_string() };
    let Some(column) = f.column.clone() else { return "nil".to_string() };
    match f.kind.as_str() {
        "file" | "image" => format!("highlevel.FileLink({ctx}, {recv}.{})", go_field(&column)),
        "date" | "datetime" => format!("highlevel.ShownValue({recv}.{})", go_field(&column)),
        _ => format!("{recv}.{}", go_field(&column)),
    }
}

/// A value of a record as it holds it, read from `recv`, for a file to write.
fn kept(app: &AppManifest, entity: &str, field: &str, recv: &str) -> String {
    match (entity, field) {
        (_, "id") => return format!("{recv}.ID"),
        (_, "created_at") => return format!("{recv}.CreatedAt"),
        (_, "updated_at") => return format!("{recv}.UpdatedAt"),
        (USER, "name") => return format!("{recv}.Name"),
        (USER, "email") => return format!("{recv}.Email"),
        (USER, "email_verified_at") => return format!("{recv}.EmailVerifiedAt"),
        (USER, "role") if app.uses_roles() => return format!("{recv}.Role"),
        (USER, _) => return "nil".to_string(),
        _ => {}
    }
    match app.entity(entity).and_then(|e| field_by(e, field)).and_then(|f| f.column.clone()) {
        Some(column) => format!("{recv}.{}", go_field(&column)),
        None => "nil".to_string(),
    }
}

/// The range a block covers: the page's control, for one that follows it;
/// what the user picked from its own menu, for one with a menu; or its own.
fn range(page: &PageInfo, b: &Value) -> String {
    let own: Vec<String> = texts_of(&b["ranges"]);
    match s(b, "range") {
        "page" => {
            let start = quote(page.range.as_deref().unwrap_or("30d"));
            if page.ranges.is_empty() {
                format!("highlevel.Range(r, {start})")
            } else {
                format!("highlevel.Range(r, {start}, {})", page.ranges.iter().map(|r| quote(r)).collect::<Vec<_>>().join(", "))
            }
        }
        r if !own.is_empty() => format!("highlevel.Pick(r, {}, {}, {})", quote(s(b, "id")), quote(r), texts(&own)),
        "" => quote("all"),
        r => quote(r),
    }
}

/// What a page's functions are given: the request, the user, and the record
/// of a record's page.
fn page_params(page: &PageInfo) -> String {
    match page.record() {
        Some(m) => format!("r *web.Request, user *models.User, record *{}", model_type(m)),
        None => "r *web.Request, user *models.User".to_string(),
    }
}

fn page_args(page: &PageInfo) -> String {
    if page.record().is_some() {
        "r, user, record".to_string()
    } else {
        "r, user".to_string()
    }
}

/// A word after "a" or "an", as it is said: `an order`, `a user`.
fn a_word(word: &str) -> String {
    format!("{} {word}", go::article(word))
}

fn lower_start(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        // A name stays as it is written: `Revenue` reads as a word, `PageView` as a name.
        Some(first) if chars.clone().next().is_some_and(char::is_lowercase) => first.to_lowercase().collect::<String>() + chars.as_str(),
        Some(first) => first.to_string() + chars.as_str(),
        None => String::new(),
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

pub fn generate(app: &AppManifest) -> Vec<GenFile> {
    let Some(ui) = &app.ui else { return Vec::new() };
    let mut files = Vec::new();
    for c in served(app) {
        let mut g = Gen::new(app);
        for page in app.pages.iter().filter(|p| p.model.as_deref() == Some(c.entity.as_str()) && !p.is_custom()) {
            let Some(place) = pages::place(app, page) else { continue };
            g.page(page, &place);
        }
        let record_page = has_record_page(c);
        g.screen(c, record_page);
        g.endpoint(c);
        if g.funcs.iter().any(|f| f.contains("found(r)")) {
            g.found(&c.entity);
        }
        let pkg = model_package(&c.entity);
        let about = format!(
            "Package {pkg} draws the pages of {}: its table, its forms and what can be done to one, each made of blocks. They take the same rules, policies and actions as the {} API.",
            words(&table_name(&c.entity)).to_lowercase(),
            c.api
        );
        files.push(g.file(format!("handlers/web/{pkg}/{pkg}_gen.go"), &pkg, &about).of("screens", &format!("{}/{}", c.api, c.name)));
    }
    for page in app.pages.iter().filter(|p| p.is_custom()) {
        let Some(place) = pages::place(app, page) else { continue };
        let mut g = Gen::new(app);
        g.page(page, &place);
        let pkg = page_package(page);
        let about = format!("Package {pkg} draws {}, at /{}: a page made of {} blocks, from highlevel/pages.", page.title, page.path, page.all_blocks().len());
        files.push(g.file(format!("handlers/web/pages/{pkg}/{pkg}_gen.go"), &pkg, &about).of("pages", &page.name));
    }
    files.push(shared(app));
    files.push(page_policies(app));
    files.push(routes(app, ui));
    files
}

/// What every page asks: the records a combobox chooses from, and the bell's notifications.
fn shared(app: &AppManifest) -> GenFile {
    let mut g = Gen::new(app);
    let mut models: Vec<String> = app.pages.iter().flat_map(pages::option_models).collect();
    models.sort();
    models.dedup();
    let mut cases = String::new();
    for m in &models {
        let label = label_column(app, m).unwrap_or_else(|| "id".into());
        if m == USER {
            cases.push_str(&format!(
                "\tcase {}:\n\t\t// A user who may not list users can still choose themself.\n\t\tvar self *highlevel.Option\n\t\tif user != nil {{\n\t\t\tself = &highlevel.Option{{Value: user.ID, Label: user.Name}}\n\t\t}}\n\t\treturn highlevel.Options[models.User](r, r, false, {}, self)\n",
                quote(&snake(m)),
                quote(&label)
            ));
        } else {
            cases.push_str(&format!(
                "\tcase {}:\n\t\treturn highlevel.Options[{}]({}, r, {}, {}, nil)\n",
                quote(&snake(m)),
                model_type(m),
                ctx_in(app, m, "r"),
                may(app, m, "list", "user"),
                quote(&label)
            ));
        }
    }
    let user_line = if cases.contains("user") { "\tuser := models.CurrentUser(r)\n" } else { "" };
    g.push(
        "Options",
        format!(
            "\n// Options are the records of a model a combobox chooses from, as the user\n// types: searched by their label, twenty to a page, and only for a user\n// who may list them.\nfunc Options(r *web.Request) *web.Response {{\n{user_line}\tswitch r.PathValue(\"model\") {{\n{cases}\t}}\n\treturn web.Abort(http.StatusNotFound)\n}}\n"
        ),
    );
    if has_bell(app) {
        g.push(
            "Notifications",
            "\n// Notifications are the signed-in user's notifications, newest first, twenty\n// at a time: `?unread=1` for the unread ones only.\nfunc Notifications(r *web.Request) *web.Response {\n\treturn highlevel.BellList(r, models.CurrentUser(r).Notified())\n}\n\n// ReadNotifications marks every unread one read.\nfunc ReadNotifications(r *web.Request) *web.Response {\n\treturn highlevel.BellReadAll(r, models.CurrentUser(r).Notified())\n}\n\n// MarkNotification marks one read, or unread again: `read` says which.\nfunc MarkNotification(r *web.Request) *web.Response {\n\treturn highlevel.BellMark(r, models.CurrentUser(r).Notified(), r.PathValue(\"notification\"))\n}\n\n// ForgetNotification deletes one.\nfunc ForgetNotification(r *web.Request) *web.Response {\n\treturn highlevel.BellForget(r, models.CurrentUser(r).Notified(), r.PathValue(\"notification\"))\n}\n".to_string(),
        );
    }
    g.file(
        "handlers/web/shared/shared_gen.go".into(),
        "shared",
        "Package shared answers what every page asks: the records a combobox chooses from, and the notifications of the bell in the header.",
    )
    .of("ui", "components")
}

/// Who may open each page of the app's own.
fn page_policies(app: &AppManifest) -> GenFile {
    let mut funcs = String::new();
    for page in app.pages.iter().filter(|p| p.is_custom()) {
        let body = go::rule_go(app, "", &page.allow, false);
        let param = if body == "true" || body == "false" { "_ *models.User" } else { "user *models.User" };
        funcs.push_str(&format!(
            "\n// Open{name}: {}.\nfunc Open{name}({param}) bool {{\n\treturn {body}\n}}\n",
            crate::app::rule_text(&page.allow),
            name = go_name(&page.name)
        ));
    }
    let content = if funcs.is_empty() {
        format!("{HEADER}package policies\n\n// The app has no pages of its own, so nobody needs to be let into one.\n")
    } else {
        format!("{HEADER}package policies\n\nimport \"app/models\"\n\n// Who may open the app's own pages.\n{funcs}")
    };
    GenFile::new("policies/pages_gen.go", content).of("pages", "policies")
}

/// The pages' routes: every model's, then the pages of the app's own, then
/// what every page asks, for signed-in users with a verified email, under
/// the prefix, each named under `highlevel.` as PHP names it.
fn routes(app: &AppManifest, ui: &crate::app::UiInfo) -> GenFile {
    let mut imports: Vec<(String, String)> = Vec::new();
    let mut lines = String::new();
    let line = |lines: &mut String, verb: &str, path: &str, handler: &str, name: &str| {
        lines.push_str(&format!("\tpages.{verb}({}, {handler}).Name({})\n", quote(&format!("/{path}")), quote(&format!("highlevel.{name}"))));
    };
    // The handlers a page's routes reach, as `pages::routes` names its methods.
    let page_routes = |pkg: &str, page: &PageInfo, place: &Place| -> Vec<(String, String, String, String)> {
        pages::routes(page, place)
            .into_iter()
            .map(|(verb, path, action, name)| {
                let method = action.rsplit(", '").next().unwrap_or_default().trim_end_matches("']").to_string();
                (studly(&verb), path, format!("{pkg}.{}", studly(&method)), name)
            })
            .collect()
    };
    for c in served(app) {
        let pkg = model_package(&c.entity);
        imports.push((pkg.clone(), format!("app/handlers/web/{pkg}")));
        let p = url_segment(&c.entity);
        let k = table_name(&c.entity);
        let has = |op: &str| c.operations.iter().any(|o| o == op);
        let has_page = |view: &str| app.pages.iter().any(|pg| pg.model.as_deref() == Some(c.entity.as_str()) && pg.view == view);
        let of_view = |view: &str| -> Vec<(String, String, String, String)> {
            app.pages
                .iter()
                .filter(|pg| pg.model.as_deref() == Some(c.entity.as_str()) && pg.view == view)
                .filter_map(|pg| pages::place(app, pg).map(|place| page_routes(&pkg, pg, &place)))
                .flatten()
                .collect()
        };
        // Paths without a record come first, so `/orders/create` is not read as an order.
        if has("list") && has_page("list") {
            line(&mut lines, "Get", &p, &format!("{pkg}.Index"), &format!("{k}.index"));
        }
        if has("create") {
            if has_page("create") {
                line(&mut lines, "Get", &format!("{p}/create"), &format!("{pkg}.Create"), &format!("{k}.create"));
            }
            line(&mut lines, "Post", &p, &format!("{pkg}.Store"), &format!("{k}.store"));
        }
        for e in c.endpoints.iter().filter(|e| e.on == "collection" && app.action(&e.action).is_some()) {
            line(&mut lines, "Post", &format!("{p}/{}", e.name.replace('_', "-")), &format!("{pkg}.{}", studly(&e.name)), &format!("{k}.{}", e.name));
        }
        for (verb, path, handler, name) in of_view("list").into_iter().chain(of_view("create")) {
            line(&mut lines, &verb, &path, &handler, &name);
        }
        if has_record_page(c) && has_page("record") {
            line(&mut lines, "Get", &format!("{p}/{{record}}"), &format!("{pkg}.Show"), &format!("{k}.show"));
        }
        if has("update") {
            line(&mut lines, "Patch", &format!("{p}/{{record}}"), &format!("{pkg}.Update"), &format!("{k}.update"));
        }
        if has("delete") {
            line(&mut lines, "Delete", &format!("{p}/{{record}}"), &format!("{pkg}.Destroy"), &format!("{k}.destroy"));
        }
        if crowded(app, &c.entity) {
            lines.push_str("\t// One route for the endpoints on a record, which Go's router could not tell from the table's.\n");
            line(&mut lines, "Post", &format!("{p}/{{record}}/{{endpoint}}"), &format!("{pkg}.Endpoint"), &format!("{k}.{ENDPOINT}"));
        } else {
            for e in c.endpoints.iter().filter(|e| e.on == "record" && app.action(&e.action).is_some()) {
                line(&mut lines, "Post", &format!("{p}/{{record}}/{}", e.name.replace('_', "-")), &format!("{pkg}.{}", studly(&e.name)), &format!("{k}.{}", e.name));
            }
        }
        for (verb, path, handler, name) in of_view("record") {
            line(&mut lines, &verb, &path, &handler, &name);
        }
    }
    let custom: Vec<(&PageInfo, Place)> = app.pages.iter().filter(|p| p.is_custom()).filter_map(|p| pages::place(app, p).map(|place| (p, place))).collect();
    if custom.iter().any(|(page, _)| !page.is_public()) {
        lines.push('\n');
    }
    // The pages open to anyone are served outside the signed-in pages, as PHP serves them.
    let mut open = String::new();
    for (page, place) in &custom {
        let pkg = page_package(page);
        let alias = format!("{pkg}page");
        imports.push((alias.clone(), format!("app/handlers/web/pages/{pkg}")));
        for (verb, path, handler, name) in page_routes(&alias, page, place) {
            if page.is_public() {
                open.push_str(&format!("\tanyone.{verb}({}, {handler}).Name({})\n", quote(&format!("/{path}")), quote(&format!("highlevel.{name}"))));
            } else {
                line(&mut lines, &verb, &path, &handler, &name);
            }
        }
    }
    imports.push(("shared".into(), "app/handlers/web/shared".into()));
    imports.push(("shell".into(), "app/handlers/web/shell".into()));
    if pages::options_open(app) {
        // A filter on a page open to anyone chooses from records too.
        open.push_str("\n\t// The records a combobox chooses from, as the user types: a visitor's\n\t// too, where the model's policy lets anyone list them.\n");
        open.push_str(&format!("\tanyone.Get({}, shared.Options).Name({})\n", quote("/_options/{model}"), quote("highlevel.options")));
    } else {
        lines.push_str("\n\t// The records a combobox chooses from, as the user types.\n");
        line(&mut lines, "Get", "_options/{model}", "shared.Options", "options");
    }
    if !open.is_empty() {
        let group = match ui.prefix.as_deref() {
            Some(prefix) => format!("route.Prefix({})", quote(&format!("/{prefix}"))),
            None => "route".to_string(),
        };
        open = format!("\n\t// The pages open to anyone, signed in or not.\n\tanyone := {group}\n{open}");
    }
    if has_bell(app) {
        lines.push_str("\n\t// The signed-in user's notifications, for the bell in the header.\n");
        line(&mut lines, "Get", "_notifications", "shared.Notifications", "notifications.index");
        line(&mut lines, "Patch", "_notifications", "shared.ReadNotifications", "notifications.read");
        line(&mut lines, "Patch", "_notifications/{notification}", "shared.MarkNotification", "notifications.update");
        line(&mut lines, "Delete", "_notifications/{notification}", "shared.ForgetNotification", "notifications.destroy");
    }
    // A form with files, and a file of rows to import, are read in the order they were sent, as PHP reads them.
    let files = app.entities.iter().any(|e| e.fields.iter().any(|f| f.is_file())) || app.pages.iter().any(|p| p.server_blocks().iter().any(|b| pages::imports(b)));
    // With every page open to anyone, there is no group for signed-in users.
    let signed_in = !lines.trim().is_empty();
    let files = files && signed_in;
    if files {
        imports.push(("highlevel".into(), "app/internal/highlevel".into()));
    }
    imports.sort_by(|a, b| a.1.cmp(&b.1));
    imports.dedup();
    let own: String = imports
        .iter()
        .map(|(alias, path)| if path.rsplit('/').next() == Some(alias.as_str()) { format!("\t\"{path}\"\n") } else { format!("\t{alias} \"{path}\"\n") })
        .collect();
    let middleware = if files { "auth.Authenticate{}, auth.RequireVerifiedEmail{}, highlevel.KeepForm{}" } else { "auth.Authenticate{}, auth.RequireVerifiedEmail{}" };
    let group = match ui.prefix.as_deref() {
        Some(prefix) => format!("route.Prefix({}).Middleware({middleware})", quote(&format!("/{prefix}"))),
        None => format!("route.Middleware({middleware})"),
    };
    // A function starts at its first line: no blank one before it.
    let lines = if signed_in { format!("\tpages := {group}\n{lines}") } else { String::new() };
    let open = if signed_in { open } else { open.trim_start_matches('\n').to_string() };
    let content = format!(
        "{HEADER}package routes\n\nimport (\n\t\"go.laravel.com/auth\"\n\t\"go.laravel.com/middleware\"\n\t\"go.laravel.com/routing\"\n\n{own})\n\n// HighlevelWeb adds the app's own pages, for signed-in users with a verified\n// email, beside the starter kit's, and the shell the PHP kit has around\n// them. Each page is named under `highlevel.`, so no route of your own\n// takes its name.\nfunc HighlevelWeb(route *routing.Router) {{\n{lines}{open}{shell}}}\n",
        shell = super::go_front::shell_routes()
    );
    GenFile::new("routes/highlevel_web_gen.go", content).of("ui", "routes")
}
