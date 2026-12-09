//! What can be done to a page's blocks beside reading them, as `pages`
//! writes it in PHP and `go_pages` in Go: a table's rows acted on (an
//! action, a delete, a field set from its cell), downloaded as a CSV or an
//! Excel file, or made from the rows of a CSV file; and a board's card
//! moved to another lane. Each block has a function of its own, which the
//! page's handler of its kind calls by the block's id, once it has found
//! the user and the record and let them in as the page does.

use super::super::go::{connection_of, field_rule, input_rule, table_of, GoRule, USER};
use super::super::pages::{acts, exports, file_name, imports, s, Place};
use super::super::rust_api::{array, call, comment, input_value, labeled_rules_static, lit, query_of, rules_static};
use super::super::rust_expr::{assigned, R};
use super::super::rust_steps::{action_fn, asks_user};
use super::super::screens::label_column;
use super::{a_word, allows, allows_each, block_fn, invoke, says, signature, texts, texts_of, Gen};
use crate::app::{ActionInfo, EndpointInfo, ParamInfo};
use crate::names::{snake, words};
use crate::pages::{column_of, controller_of, PageInfo};
use serde_json::{json, Value};
use std::collections::BTreeSet;

/// The kinds of what a page's blocks can have done to them, as the page's
/// handlers are named for them.
const KINDS: [&str; 4] = ["move", "act", "import", "export"];

impl Gen<'_> {
    /// What can be done to a table's rows beside reading them: `query` is
    /// the line that starts its records, `views` how its views narrow them.
    /// Nothing is acted on or downloaded of a table whose records Rust
    /// can't say yet.
    pub(super) fn table_acts(&mut self, page: &PageInfo, b: &Value, name: &str, spec: &str, query: Option<&str>, views: &str) {
        if let Some(query) = query.filter(|_| acts(b)) {
            self.act(page, b, name, spec, query, views);
        }
        if let Some(query) = query.filter(|_| exports(b)) {
            self.export(page, b, name, spec, query, views);
        }
        if imports(b) {
            self.import(page, b, name, spec);
        }
    }

    /// The parameters of a block's function: the request, the user, and the
    /// record of a record's page, each unused one named so.
    fn block_params(page: &PageInfo, request: &str, code: &str) -> Vec<String> {
        let name = |word: &str| if says(code, word, None) { word.to_string() } else { format!("_{word}") };
        let mut out = vec![format!("request: {request}"), format!("{}: Option<&User>", name("user"))];
        if let Some(m) = page.record() {
            out.push(format!("{}: &{m}", name("record")));
        }
        out
    }

    /// A block's function, with what it says it does.
    fn block_func(&mut self, page: &PageInfo, func: &str, about: &str, request: &str, body: &str) {
        let head = signature(&format!("async fn {func}"), &Self::block_params(page, request, body), "laravel::Result<Response>");
        self.push(func, format!("\n{}{head}\n{body}}}\n", comment(about, "", "/// ")));
    }

    // --------------------------------------------------------- act

    /// The rows of a table acted on: by an action of the model's, deleted,
    /// or a field set from its cell, each row as its policy allows.
    fn act(&mut self, page: &PageInfo, b: &Value, name: &str, spec: &str, query: &str, views: &str) {
        let app = self.app;
        let model = s(b, "model").to_string();
        let id = s(b, "id");
        let endpoints = controller_of(app, &model).map(|c| c.endpoints.clone()).unwrap_or_default();
        let mut calls: Vec<(String, Vec<String>)> = Vec::new();
        let mut asks = false;
        for a in b["actions"].as_array().into_iter().flatten() {
            let key = s(a, "key");
            match s(a, "kind") {
                "delete" => {
                    let run = self.delete_fn(&model);
                    calls.push((".action".into(), vec![lit(key), allows_each(app, &model, "delete", true), "&[]".into(), run]));
                }
                "endpoint" => {
                    let Some(e) = endpoints.iter().find(|e| e.name == key) else { continue };
                    let Some(action) = app.action(&e.action) else { continue };
                    let on_record = e.on == "record";
                    asks |= asks_user(&action.steps);
                    let (rules, run) = self.endpoint_run(&model, e, action);
                    calls.push((".action".into(), vec![lit(key), allows_each(app, &model, &e.name, on_record), rules, run]));
                }
                _ => {}
            }
        }
        let mut edits = Vec::new();
        for c in b["columns"].as_array().into_iter().flatten().filter(|c| c["editable"] == json!(true)) {
            let field = s(c, "field");
            let column = column_of(app, &model, field);
            let args = if s(c, "kind") == "boolean" {
                ("Edit::boolean", vec![lit(field), lit(&column)])
            } else {
                ("Edit::one_of", vec![lit(field), lit(&column), texts(&texts_of(&c["values"]), 8, 8, ",")])
            };
            edits.push(invoke(args.0, &args.1, 4, 4, 1));
        }
        if !edits.is_empty() {
            let edits_name = format!("{spec}_EDITS");
            let head = format!("static {edits_name}: [Edit; {}] = ", edits.len());
            let list = array(&edits, 0, head.len(), ";");
            self.push(&edits_name, format!("\n/// What a cell of the {id} table sets: its field, its column, and what it takes.\n{head}{list};\n"));
            let change = self.change_fn(&model);
            calls.push((".edits".into(), vec![format!("&{edits_name}"), allows_each(app, &model, "update", true), change]));
        }
        let mut body = query.to_string();
        // The actions that ask who the user is are told.
        if asks {
            self.steps.insert("runs_for".into());
            body.push_str("    runs_for(user.map(|user| user.id));\n");
        }
        let mut acts = R::call("Acts::new", vec![]);
        for (name, args) in &calls {
            acts = acts.method(name.trim_start_matches('.'), args.iter().map(|arg| R::atom(arg.clone())).collect());
        }
        body.push_str(&assigned("let acts =", &acts, ";", 4));
        let args = vec!["request".to_string(), "query".into(), format!("&{spec}"), views.to_string(), "&acts".into()];
        body.push_str(&call("", "act_on_rows", &args, ".await", 4));
        let about = format!("What can be done to rows of the {id} table: the ones chosen, or every one that matches, each as its policy allows.");
        self.block_func(page, &format!("{name}_act"), &about, "&mut Request", &body);
    }

    /// The function that runs an endpoint's action on a row, and the rules
    /// of its input, named under `input`.
    fn endpoint_run(&mut self, model: &str, e: &EndpointInfo, action: &ActionInfo) -> (String, String) {
        let app = self.app;
        let func = format!("{}_on_{}", snake(&e.name), snake(model));
        let on_record = e.on == "record";
        let inputs: Vec<&ParamInfo> = action.params.iter().skip(usize::from(on_record)).collect();
        let rules = if inputs.is_empty() {
            "&[]".to_string()
        } else {
            let rules_name = format!("{}_INPUT_RULES", func.to_uppercase());
            if self.written.insert(rules_name.clone()) {
                let checks: Vec<GoRule> = inputs
                    .iter()
                    .map(|p| {
                        let mut rule = input_rule(app, p);
                        rule.name = format!("input.{}", rule.name);
                        rule
                    })
                    .collect();
                let about = format!("What `{}` is given for the rows it runs on, under `input`.", e.name);
                self.rules.push_str(&rules_static(&rules_name, &about, &checks, &mut self.ruled));
            }
            format!("&{rules_name}")
        };
        if !self.written.contains(&func) {
            let mut lines = String::new();
            let mut used = BTreeSet::new();
            let mut models = BTreeSet::new();
            let mut args = Vec::new();
            if on_record {
                args.push("&mut record".to_string());
            }
            for input in &inputs {
                args.push(input_value(app, input, &mut lines, &mut used, &mut models, &mut self.steps));
            }
            // A record it is given that is not there stops the row, as the action's own refusal does.
            let lines = lines.replace("Err(error) => return Ok(failure(error)),", "Err(error) => return Err(error),");
            if !lines.contains("failure(") {
                used.remove("failure");
            }
            self.ruled.extend(used);
            let lines: String = lines.lines().map(|l| format!("    {l}\n")).collect();
            let run = call("", &format!("logic::{}", action_fn(&action.name)), &args, ".await?;", 8);
            let record = if on_record { "mut record" } else { "_record" };
            let passed = if inputs.is_empty() { "_passed" } else { "passed" };
            let about = format!("{}: the {} action, run on a row of a table as the `{}` endpoint runs it.", words(&e.name), action.name, e.name);
            self.push(
                &func,
                format!(
                    "\n{}fn {func}({record}: {model}, {passed}: Sent) -> Doing {{\n    doing(async move {{\n{lines}{run}        Ok(())\n    }})\n}}\n",
                    comment(&about, "", "/// ")
                ),
            );
        }
        (rules, func)
    }

    /// The function that sets the fields a cell or a board sets.
    fn change_fn(&mut self, model: &str) -> String {
        let func = format!("change_{}", snake(model));
        let one = a_word(&words(model).to_lowercase());
        self.push(
            &func,
            format!(
                "\n/// Sets the fields of {one} a cell or a board sets: only what differs is written.\nfn {func}(mut record: {model}, passed: Sent) -> Doing {{\n    doing(async move {{\n        {model}::changed(record.update(), &passed.values).await?;\n        Ok(())\n    }})\n}}\n"
            ),
        );
        func
    }

    /// The function that deletes a row's record.
    fn delete_fn(&mut self, model: &str) -> String {
        let func = format!("delete_{}", snake(model));
        let one = a_word(&words(model).to_lowercase());
        self.push(
            &func,
            format!(
                "\n/// Deletes {one}, as a table's rows are deleted.\nfn {func}(record: {model}, _passed: Sent) -> Doing {{\n    doing(async move {{\n        record.delete().await?;\n        Ok(())\n    }})\n}}\n"
            ),
        );
        func
    }

    // --------------------------------------------------------- export

    /// The rows of a table downloaded: the ones that match, or the ones
    /// chosen, by the columns of its file.
    fn export(&mut self, page: &PageInfo, b: &Value, name: &str, spec: &str, query: &str, views: &str) {
        let app = self.app;
        let model = s(b, "model").to_string();
        let id = s(b, "id");
        let list: Vec<&Value> = b["export"].as_array().into_iter().flatten().collect();
        let columns: Vec<String> =
            list.iter().map(|c| invoke("ExportColumn::new", &[lit(s(c, "key")), lit(s(c, "label")), lit(s(c, "kind"))], 8, 8, 1)).collect();
        let paths: Vec<String> = list.iter().map(|c| s(c, "key").to_string()).collect();
        let cells = self.cells_fn(&format!("{name}_cells"), &model, &paths);
        let export_name = format!("{spec}_EXPORT");
        let head = "    columns: &";
        self.push(
            &export_name,
            format!(
                "\n{}static {export_name}: Export<{model}> = Export {{\n{head}{},\n    file: {},\n    cells: {cells},\n}};\n",
                comment(&format!("What a file of the {id} table holds: its columns, what it is called, and the values of its rows."), "", "/// "),
                array(&columns, 4, head.len(), ","),
                lit(&file_name(b, &model))
            ),
        );
        let mut body = query.to_string();
        body.push_str(&format!("    let lists = {};\n", allows(app, &model, "list", "user")));
        let args = vec!["request".to_string(), "query".into(), format!("&{spec}"), views.to_string(), format!("&{export_name}"), "lists".into()];
        body.push_str(&call("", "export_rows", &args, ".await", 4));
        let about = format!("The rows of the {id} table as a CSV or an Excel file: the ones that match, or the ones chosen.");
        self.block_func(page, &format!("{name}_export"), &about, "&Request", &body);
    }

    // --------------------------------------------------------- import

    /// Records made from the rows of a file, checked by the rules of the
    /// model's own request for a new one, a field that names a record
    /// finding it by what it is called.
    fn import(&mut self, page: &PageInfo, b: &Value, name: &str, spec: &str) {
        let app = self.app;
        let model = s(b, "model").to_string();
        let id = s(b, "id");
        let Some(c) = controller_of(app, &model) else { return };
        let Some(e) = app.entity(&model) else { return };
        let fields: Vec<&Value> = b["import"]["fields"].as_array().into_iter().flatten().collect();
        // The rules of the model's request, each field called what the file calls it.
        let rules: Vec<(GoRule, String)> = c
            .requests
            .get("create")
            .and_then(|r| app.requests.iter().find(|q| q.api == c.api && &q.name == r))
            .map(|q| q.fields.iter().filter_map(|f| e.field(f)).filter_map(|f| field_rule(app, e, f, false)).collect::<Vec<_>>())
            .unwrap_or_default()
            .into_iter()
            .map(|rule| {
                let label = fields.iter().find(|f| s(f, "name") == rule.name).map(|f| s(f, "label").to_lowercase()).unwrap_or_default();
                // A field the file calls by its own name needs no label.
                let label = if label == rule.name.replace('_', " ") { String::new() } else { label };
                (rule, label)
            })
            .collect();
        let rules_name = format!("{spec}_IMPORT_RULES");
        let about = format!("What each row of a file the {id} table imports is checked by: the rules of a new {}.", words(&model).to_lowercase());
        self.rules.push_str(&labeled_rules_static(&rules_name, &about, &rules, &mut self.ruled));

        let mut list = Vec::new();
        for f in &fields {
            let (field, label) = (lit(s(f, "name")), lit(s(f, "label")));
            let made = match s(f, "kind") {
                "enum" => invoke("ImportField::one_of", &[field, label, texts(&texts_of(&f["values"]), 12, 12, ",")], 8, 8, 1),
                "belongs_to" => {
                    let target = s(f, "options");
                    let mut names: Vec<String> = label_column(app, target).into_iter().collect();
                    if let Some(t) = app.entity(target) {
                        names.extend(t.fields.iter().filter(|f| f.kind == "email").filter_map(|f| f.column.clone()));
                    } else if target == USER {
                        names.push("email".into());
                    }
                    names.dedup();
                    let (connection, table) = table_of(app, target);
                    let table = if connection.is_empty() { format!("Table::named({})", lit(&table)) } else { format!("Table::on({}, {})", lit(&connection), lit(&table)) };
                    invoke("ImportField::naming", &[field, label, table, texts(&names, 12, 12, ",")], 8, 8, 1)
                }
                kind => invoke("ImportField::new", &[field, label, lit(kind)], 8, 8, 1),
            };
            list.push(made);
        }
        let make = self.make_fn(&model);
        let import_name = format!("{spec}_IMPORT");
        let head = "    fields: &";
        self.push(
            &import_name,
            format!(
                "\n{}static {import_name}: Import = Import {{\n{head}{},\n    rules: &{rules_name},\n    connection: {},\n    make: {make},\n}};\n",
                comment(
                    &format!("How the {id} table makes records from the rows of a file: the fields a column can be matched to, the rules each row is checked by, and how one is made."),
                    "",
                    "/// "
                ),
                array(&list, 4, head.len(), ","),
                lit(&connection_of(app, &model))
            ),
        );
        // A table of a record's relation makes records of that record.
        let given = match b["relation"]["column"].as_str() {
            Some(column) if page.record().is_some() => format!("&[({}, json!(record.id))]", lit(column)),
            _ => "&[]".to_string(),
        };
        let mut body = format!("    let allowed = {};\n", allows(app, &model, "create", "user"));
        let args = vec!["request".to_string(), format!("&{import_name}"), "allowed".into(), given];
        body.push_str(&call("", "import_rows", &args, ".await", 4));
        let about = format!("Records of the {id} table made from the rows of a CSV file, or only checked, as the form for a new one checks them.");
        self.block_func(page, &format!("{name}_import"), &about, "&mut Request", &body);
    }

    /// The function that makes a record from a row of a file, as its form
    /// makes one, in the row's transaction.
    fn make_fn(&mut self, model: &str) -> String {
        let func = format!("make_{}", snake(model));
        let query = query_of(self.app, model, &mut BTreeSet::new());
        let create = if query.starts_with("on(") {
            format!("        let create = {query}.create();\n        {model}::filled(create, &passed.values).await?;\n")
        } else {
            format!("        {model}::filled({model}::create(), &passed.values).await?;\n")
        };
        let one = a_word(&words(model).to_lowercase());
        self.push(
            &func,
            format!("\n/// Makes {one} from a row of a file, as its form makes one.\nfn {func}(passed: Sent) -> Doing {{\n    doing(async move {{\n{create}        Ok(())\n    }})\n}}\n"),
        );
        func
    }

    // --------------------------------------------------------- move

    /// A board's card moved to another lane: its field set, when the user
    /// may update the record.
    pub(super) fn board_move(&mut self, page: &PageInfo, place: &Place, b: &Value) {
        let app = self.app;
        let model = s(b, "model").to_string();
        let id = s(b, "id");
        let change = self.change_fn(&model);
        let args = vec![
            "request".to_string(),
            query_of(app, &model, &mut BTreeSet::new()),
            lit(&model),
            lit(s(b, "column")),
            texts(&texts_of(&b["values"]), 8, 8, ","),
            allows_each(app, &model, "update", true),
            change,
        ];
        let body = call("", "move_card", &args, ".await", 4);
        let about = format!("Moves a card of the {id} board to another lane, when the user may update its {}.", words(&model).to_lowercase());
        self.block_func(page, &format!("{}_move", block_fn(place, id)), &about, "&mut Request", &body);
    }

    // --------------------------------------------------------- handlers

    /// The page's handlers of what its blocks can have done to them, each
    /// finding the block by its id: 404 for one it does not have.
    pub(super) fn handlers(&mut self, page: &PageInfo, place: &Place, server: &[&Value], opening: &str) {
        let given = if page.record().is_some() { "user.as_ref(), &record" } else { "user.as_ref()" };
        for kind in KINDS {
            let blocks: Vec<&Value> = server
                .iter()
                .copied()
                .filter(|b| match kind {
                    "move" => s(b, "type") == "kanban" && b["movable"] == json!(true),
                    "act" => acts(b),
                    "import" => imports(b),
                    _ => exports(b),
                })
                .collect();
            if blocks.is_empty() {
                continue;
            }
            let request = if kind == "export" { "&request" } else { "&mut request" };
            let mut arms = String::new();
            for b in &blocks {
                let func = format!("{}_{kind}", block_fn(place, s(b, "id")));
                if self.written.contains(&func) {
                    arms.push_str(&format!("        {} => {func}({request}, {given}).await,\n", lit(s(b, "id"))));
                }
            }
            let handler = handler_name(&place.stem, kind);
            let doc = match kind {
                "move" => "Moves a card of a board to another lane: its field is set, when the user may update the record.",
                "act" => "Does something to rows of a table: the ones chosen, or every one that matches, each as its policy allows.",
                "import" => "Makes records from the rows of a CSV file, or only checks them, as the form for a new one checks them.",
                _ => "A table's rows as a CSV or an Excel file: the ones that match, or the ones chosen.",
            };
            let mutable = if kind == "export" { "" } else { "mut " };
            self.push(
                &handler,
                format!(
                    "\n{}pub async fn {handler}({mutable}request: Request) -> laravel::Result<Response> {{\n{opening}    match path_param(&request, \"block\").as_str() {{\n{arms}        _ => Ok(message(404, \"\")),\n    }}\n}}\n",
                    comment(doc, "", "/// ")
                ),
            );
        }
    }
}

/// The handler of a page for what its blocks can have done to them:
/// `index_act`, or `act` on a page of the app's own, whose `move` is said
/// as a raw name.
pub(super) fn handler_name(stem: &str, kind: &str) -> String {
    match (stem, kind) {
        ("", "move") => "r#move".to_string(),
        ("", _) => kind.to_string(),
        (stem, _) => format!("{stem}_{kind}"),
    }
}
