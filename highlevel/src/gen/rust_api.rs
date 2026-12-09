//! The Rust app's own code, entry by entry, as the Go emitter writes the Go
//! app's: a model for each entity, a policy for each, the shape of each
//! resource, the handlers of each controller, signing in, the routes of the
//! APIs, the routes by their Laravel names, and what the entries add to the
//! kit's application. What has to read alike in every language is in the
//! bridges (`kit/rust`, copied into `src/highlevel/`).
//!
//! Every file is written as `rustfmt` (the kit's `max_width = 120`, edition
//! 2024) leaves it, so that a check of the app's format passes: imports in
//! version order, a list across lines once it is wider than rustfmt keeps on
//! one, a call's arguments one a line once they are.

use super::go::{field_rule, input_rule, list_rules, on_record, relations, GoRule, Loaded, HEADER, USER};
use super::GenFile;
use crate::app::{self, Allow, AppManifest, ApiInfo, ControllerInfo, EntityInfo, FieldInfo, ParamInfo, ResourceInfo, Route};
use crate::names::{snake, table_name, words};
use serde_json::Value;
use std::cmp::Ordering;
use std::collections::BTreeSet;

/// The widest line rustfmt keeps (the kit's rustfmt.toml).
pub(super) const WIDTH: usize = 120;
/// The widest a call's arguments, a list or a chain stay on one line, as
/// rustfmt scales its defaults (60) to the kit's width.
pub(super) const SMALL: usize = 72;

/// A string as a Rust literal.
pub(super) fn lit(text: &str) -> String {
    format!("{text:?}")
}

// ---------------------------------------------------------------- format

/// The order rustfmt (style 2024) sorts names in: `self` first, `_` before
/// digits and letters, capitals before small letters, numbers by value.
pub(super) fn version_cmp(a: &str, b: &str) -> Ordering {
    let rank = |s: &str| if s == "self" { 0 } else { 1 };
    rank(a).cmp(&rank(b)).then_with(|| {
        let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
        loop {
            match (x.peek().copied(), y.peek().copied()) {
                (None, None) => return Ordering::Equal,
                (None, Some(_)) => return Ordering::Less,
                (Some(_), None) => return Ordering::Greater,
                (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                    let mut m = String::new();
                    while let Some(c) = x.peek().copied().filter(char::is_ascii_digit) {
                        m.push(c);
                        x.next();
                    }
                    let mut n = String::new();
                    while let Some(d) = y.peek().copied().filter(char::is_ascii_digit) {
                        n.push(d);
                        y.next();
                    }
                    let order = m.parse::<u128>().unwrap_or(0).cmp(&n.parse::<u128>().unwrap_or(0));
                    if order != Ordering::Equal {
                        return order;
                    }
                }
                (Some(c), Some(d)) => {
                    let key = |c: char| if c == '_' { 0 } else { u32::from(c) + 1 };
                    let order = key(c).cmp(&key(d));
                    if order != Ordering::Equal {
                        return order;
                    }
                    x.next();
                    y.next();
                }
            }
        }
    })
}

/// The order rustfmt (style 2024) sorts `use` paths in: segment by
/// segment, `self`, `super` and `crate` before the crates, a segment before
/// a `{…}` group.
fn path_cmp(a: &str, b: &str) -> Ordering {
    let rank = |segment: &str| match segment {
        "self" => 0,
        "super" => 1,
        "crate" => 2,
        group if group.starts_with('{') => 4,
        _ => 3,
    };
    let (x, y): (Vec<&str>, Vec<&str>) = (a.split("::").collect(), b.split("::").collect());
    for (s, t) in x.iter().zip(&y) {
        let order = rank(s).cmp(&rank(t)).then_with(|| version_cmp(s, t));
        if order != Ordering::Equal {
            return order;
        }
    }
    x.len().cmp(&y.len())
}

/// The path a `use` of these names is sorted by.
fn use_path(path: &str, names: &BTreeSet<String>) -> String {
    match names.len() {
        1 => format!("{path}::{}", names.iter().next().map(String::as_str).unwrap_or_default()),
        _ => format!("{path}::{{}}"),
    }
}

/// `use path::{a, b};` as rustfmt writes it: one line while it fits, else
/// the names packed onto lines of their own.
pub(super) fn use_line(path: &str, names: &BTreeSet<String>) -> String {
    let mut names: Vec<&String> = names.iter().collect();
    names.sort_by(|a, b| version_cmp(a, b));
    if names.len() == 1 {
        return format!("use {path}::{};\n", names[0]);
    }
    let one = format!("use {path}::{{{}}};", names.iter().map(|n| n.as_str()).collect::<Vec<_>>().join(", "));
    // rustfmt keeps a list of names on one line two short of the width.
    if one.len() <= WIDTH - 2 {
        return format!("{one}\n");
    }
    let mut out = format!("use {path}::{{\n");
    let mut line = String::from("   ");
    let last = names.len() - 1;
    for (at, name) in names.into_iter().enumerate() {
        // A line of the list ends one short of the width, its comma in; the
        // last line's trailing comma may reach the width itself.
        let most = if at == last { WIDTH } else { WIDTH - 1 };
        if line.len() > 3 && line.len() + 1 + name.len() + 1 > most {
            out.push_str(&line);
            out.push('\n');
            line = String::from("   ");
        }
        line.push(' ');
        line.push_str(name);
        line.push(',');
    }
    out.push_str(&line);
    out.push_str("\n};\n");
    out
}

/// The `use` lines of a file: what it reads from crates, then from the app.
pub(super) fn uses(outside: &[(&str, &BTreeSet<String>)], inside: &[(&str, &BTreeSet<String>)]) -> String {
    let group = |list: &[(&str, &BTreeSet<String>)]| {
        let mut lines: Vec<(String, String)> =
            list.iter().filter(|(_, names)| !names.is_empty()).map(|(path, names)| (use_path(path, names), use_line(path, names))).collect();
        lines.sort_by(|a, b| path_cmp(&a.0, &b.0));
        lines.into_iter().map(|(_, line)| line).collect::<String>()
    };
    let (outside, inside) = (group(outside), group(inside));
    match (outside.is_empty(), inside.is_empty()) {
        (true, _) => inside,
        (_, true) => outside,
        _ => format!("{outside}\n{inside}"),
    }
}

/// A comment wrapped to the width, each line led by `lead` (`/// `, `//! `,
/// `// `) at an indent.
pub(super) fn comment(text: &str, indent: &str, lead: &str) -> String {
    let mut out = String::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() && indent.len() + lead.len() + line.len() + 1 + word.len() > WIDTH {
            out.push_str(&format!("{indent}{lead}{line}\n"));
            line.clear();
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        out.push_str(&format!("{indent}{lead}{line}\n"));
    }
    out
}

/// A list `[a, b]` as rustfmt writes it at a column, its closing bracket at
/// `indent`: on one line while it is narrow, a lone struct hugged by its
/// brackets, short items packed, others one a line.
pub(super) fn array(items: &[String], indent: usize, column: usize, after: &str) -> String {
    let pad = " ".repeat(indent);
    let inner = " ".repeat(indent + 4);
    let flat = items.iter().all(|i| !i.contains('\n'));
    let one = format!("[{}]", items.join(", "));
    if flat && one.len() <= SMALL && column + one.len() + after.len() <= WIDTH {
        return one;
    }
    if items.len() == 1 && !flat {
        return format!("[{}]", items[0]);
    }
    if flat && items.iter().all(|i| i.len() <= 10) {
        let mut out = String::from("[\n");
        let mut line = String::new();
        for item in items {
            if !line.is_empty() && indent + 4 + line.len() + 1 + item.len() + 1 > WIDTH {
                out.push_str(&format!("{inner}{line}\n"));
                line.clear();
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(item);
            line.push(',');
        }
        out.push_str(&format!("{inner}{line}\n{pad}]"));
        return out;
    }
    let mut out = String::from("[\n");
    for item in items {
        out.push_str(&format!("{inner}{item},\n"));
    }
    out.push_str(&pad);
    out.push(']');
    out
}

/// A call `name(a, b)` as rustfmt writes it, the line it starts on led by
/// `head` at `indent`, `tail` after it (`.await?;`): on one line while its
/// arguments are narrow and the line fits, else one argument a line.
pub(super) fn call(head: &str, name: &str, args: &[String], tail: &str, indent: usize) -> String {
    let pad = " ".repeat(indent);
    let joined = args.join(", ");
    let line = format!("{pad}{head}{name}({joined}){tail}");
    if joined.len() <= SMALL && line.len() <= WIDTH {
        return format!("{line}\n");
    }
    // A value set whose call fits on the next line goes there.
    let next = format!("{pad}    {name}({joined}){tail}");
    if joined.len() <= SMALL && head.ends_with("= ") && next.len() <= WIDTH {
        return format!("{pad}{}\n{next}\n", head.trim_end());
    }
    let mut out = format!("{pad}{head}{name}(\n");
    for arg in args {
        out.push_str(&format!("{pad}    {arg},\n"));
    }
    // A call that ends in `.await` keeps it on a line of its own.
    match tail.strip_prefix('.') {
        Some(chain) => out.push_str(&format!("{pad})\n{pad}.{chain}\n")),
        None => out.push_str(&format!("{pad}){tail}\n")),
    }
    out
}

/// A statement on one line, or, once it is wider than the line, its `||`
/// or `&&` parts each on a line of their own, as rustfmt breaks them.
pub(super) fn either(parts: &[String], op: &str, indent: usize, head: &str, tail: &str) -> String {
    let pad = " ".repeat(indent);
    let line = format!("{pad}{head}{}{tail}", parts.join(&format!(" {op} ")));
    if line.len() <= WIDTH {
        return format!("{line}\n");
    }
    let mut out = format!("{pad}{head}{}\n", parts[0]);
    for part in &parts[1..] {
        out.push_str(&format!("{pad}    {op} {part}\n"));
    }
    out.pop();
    out.push_str(tail);
    out.push('\n');
    out
}

// ---------------------------------------------------------------- names

/// Words a field of a model may not be named: Rust's, and the names the
/// `#[model]` macro and the generated models give their methods.
const RESERVED: [&str; 87] = [
    "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "crate", "do", "dyn", "else", "enum", "extern", "false",
    "final", "fn", "for", "gen", "if", "impl", "in", "let", "loop", "macro", "match", "mod", "move", "mut", "override", "priv", "pub", "ref",
    "return", "self", "static", "struct", "super", "trait", "true", "try", "type", "typeof", "unsafe", "unsized", "use", "virtual", "where",
    "while", "yield", "all", "create", "decrement", "delete", "delete_quietly", "destroy", "fill", "find", "find_many", "find_or_fail",
    "first_or_create", "first_where", "fresh", "has", "increment", "insert", "is", "is_not", "load", "load_count", "load_exists",
    "load_missing", "query", "quietly", "recycle", "refresh", "replicate", "update", "update_or_create", "update_values", "upsert",
    "without_relations", "filled", "changed", "record", "id",
];

/// The Rust name of a column's field: its own, or `{column}_value` where
/// that is a word it may not be.
pub(super) fn field_name(column: &str) -> String {
    if RESERVED.contains(&column) {
        format!("{column}_value")
    } else {
        column.to_string()
    }
}

/// The module and file of an entity's model: `order_item`.
pub(super) fn model_module(entity: &str) -> String {
    snake(entity)
}

/// The module of a controller's handlers: the entity's table, `order_items`.
pub(super) fn handler_module(entity: &str) -> String {
    table_name(entity)
}

/// `list_orders`, `show_order`, `pay_order`: the policy function of an operation.
pub(super) fn ability(entity: &str, op: &str) -> String {
    match op {
        "list" => format!("list_{}", table_name(entity)),
        other => format!("{}_{}", snake(other), snake(entity)),
    }
}

/// The folder of an API version's handlers.
fn api_dir(version: &str) -> String {
    format!("src/http/handlers/api/{version}")
}

pub(super) fn lower(entity: &str) -> String {
    words(entity).to_lowercase()
}

pub(super) fn article(word: &str) -> &'static str {
    super::go::article(word)
}

/// What a set of names starts from.
pub(super) fn set<const N: usize>(names: [&str; N]) -> BTreeSet<String> {
    names.iter().map(|n| n.to_string()).collect()
}

// ---------------------------------------------------------------- models

/// The Rust type of a field's column; nothing for a field with no column.
fn field_type(f: &FieldInfo) -> Option<String> {
    f.column.as_ref()?;
    let (plain, nullable) = match f.kind.as_str() {
        "integer" => ("i64", true),
        "belongs_to" => ("u64", true),
        "boolean" => ("bool", true),
        "decimal" => ("Decimal", false),
        "money" => ("Money", false),
        "date" => ("Day", false),
        "datetime" => ("Moment", false),
        "tags" => ("Tags", false),
        "keyvalue" => ("Pairs", false),
        // A file is the path it is kept at, and an upload may be left out.
        "file" | "image" => return Some("Option<String>".to_string()),
        _ => ("String", true),
    };
    Some(if f.optional && nullable { format!("Option<{plain}>") } else { plain.to_string() })
}

/// How a value that passed its check becomes what a field's column keeps.
fn converted(f: &FieldInfo, value: &str, used: &mut BTreeSet<String>) -> String {
    let optional = f.optional;
    let call = match f.kind.as_str() {
        "integer" if optional => "integer_or_nil",
        "integer" => "integer",
        "belongs_to" if optional => "key_or_nil",
        "belongs_to" => "key",
        "boolean" if optional => "boolean_or_nil",
        "boolean" => "boolean",
        "decimal" => "Decimal::of",
        "money" => "Money::of",
        "date" => "day_from",
        "datetime" => "moment_from",
        "tags" => "Tags::of",
        "keyvalue" => "Pairs::of",
        "file" | "image" => "text_or_nil",
        _ if optional => "text_or_nil",
        _ => "text",
    };
    used.insert(call.split("::").next().unwrap_or(call).to_string());
    format!("{call}({value})")
}

/// The value a new record's field starts with when it is not sent: its
/// default, and for tags and pairs with none, none of them, as every
/// language starts them.
fn starting_value(f: &FieldInfo, used: &mut BTreeSet<String>) -> Option<String> {
    let plain = !f.optional;
    match &f.default {
        Some(value) => Some(match (f.kind.as_str(), value) {
            ("integer", Value::Number(n)) if plain && n.is_i64() => format!("{n}_i64"),
            ("belongs_to", Value::Number(n)) if plain && n.is_u64() => format!("{n}_u64"),
            ("boolean", Value::Bool(b)) if plain => b.to_string(),
            ("text" | "longtext" | "email" | "enum" | "richtext", Value::String(s)) if plain => lit(s),
            _ => converted(f, &format!("&json!({value})"), used),
        }),
        None => match f.kind.as_str() {
            "tags" => Some(converted(f, "&json!([])", used)),
            "keyvalue" => Some(converted(f, "&json!({})", used)),
            _ => None,
        },
    }
}

fn model(app: &AppManifest, e: &EntityInfo) -> GenFile {
    let name = e.name.as_str();
    let columns: Vec<&FieldInfo> = e.fields.iter().filter(|f| f.column.is_some()).collect();
    let mut used: BTreeSet<String> = set(["Moment", "Ordered"]);
    let mut fields = String::from("    pub id: u64,\n");
    for f in &columns {
        let column = f.column.as_deref().unwrap_or_default();
        let ty = field_type(f).unwrap_or_default();
        for word in ["Decimal", "Money", "Day", "Moment", "Tags", "Pairs"] {
            if ty == word {
                used.insert(word.to_string());
            }
        }
        let field = field_name(column);
        if field != column {
            fields.push_str(&format!("    #[column({})]\n", lit(column)));
        }
        // An optional field whose type holds its own nothing (a moment, a decimal) may be left out of a
        // create, as PHP leaves it out, and the database keeps it empty.
        if f.optional && !ty.starts_with("Option<") {
            fields.push_str("    #[default]\n");
        }
        fields.push_str(&format!("    pub {field}: {ty},\n"));
    }
    fields.push_str("    pub created_at: Moment,\n    pub updated_at: Moment,\n");

    let one = lower(name);
    let mut starts = String::new();
    let mut fill = String::new();
    let mut change = String::new();
    for f in &columns {
        let column = f.column.as_deref().unwrap_or_default();
        let field = field_name(column);
        if let Some(value) = starting_value(f, &mut used) {
            starts.push_str(&format!("        create = create.{field}({value});\n"));
        }
        let value = converted(f, "value", &mut used);
        fill.push_str(&format!("                {} => create.{field}({value}),\n", lit(column)));
        change.push_str(&format!("                {} => update.{field}({value}),\n", lit(column)));
    }
    let filled = comment(
        &format!("A new {one} with the fields that were sent, as their columns keep them; the others start as they start in every language."),
        "    ",
        "/// ",
    );
    let changed = comment("The fields that were sent, as their columns keep them, for an update, which writes only those that differ.", "    ", "/// ");
    let methods = if columns.is_empty() {
        format!(
            "{filled}    pub fn filled(create: {name}Create, _passed: &Ordered) -> {name}Create {{\n        create\n    }}\n\n{changed}    pub fn changed<'a>(update: {name}Update<'a>, _passed: &Ordered) -> {name}Update<'a> {{\n        update\n    }}\n"
        )
    } else {
        format!(
            "{filled}    pub fn filled(mut create: {name}Create, passed: &Ordered) -> {name}Create {{\n{starts}        for (column, value) in passed {{\n            create = match column.as_str() {{\n{fill}                _ => create,\n            }};\n        }}\n        create\n    }}\n\n{changed}    pub fn changed<'a>(mut update: {name}Update<'a>, passed: &Ordered) -> {name}Update<'a> {{\n        for (column, value) in passed {{\n            update = match column.as_str() {{\n{change}                _ => update,\n            }};\n        }}\n        update\n    }}\n"
        )
    };
    let mut record = String::from("            \"id\": self.id,\n");
    for f in &columns {
        let column = f.column.as_deref().unwrap_or_default();
        record.push_str(&format!("            {}: self.{},\n", lit(column), field_name(column)));
    }
    record.push_str("            \"created_at\": self.created_at,\n            \"updated_at\": self.updated_at,\n");
    // The files a record holds, for the listeners that forget each once it is replaced or the record deleted.
    let held: Vec<String> = columns
        .iter()
        .filter(|f| f.is_file())
        .map(|f| {
            let column = f.column.as_deref().unwrap_or_default();
            format!("({}, self.{}.as_deref())", lit(column), field_name(column))
        })
        .collect();
    let holds = if held.is_empty() {
        String::new()
    } else {
        used.insert("Files".into());
        used.insert("HoldsFiles".into());
        let one_line = format!("vec![{}]", held.join(", "));
        let list = if 8 + one_line.len() <= WIDTH {
            one_line
        } else {
            format!("vec![\n{}        ]", held.iter().map(|h| format!("            {h},\n")).collect::<String>())
        };
        format!(
            "\n{}impl HoldsFiles for {name} {{\n    fn files(&self) -> Files<'_> {{\n        {list}\n    }}\n}}\n",
            comment(&format!("The files {} {one} holds, by the columns that hold them: each is forgotten once it is replaced, or the {one} is deleted.", article(&one)), "", "/// "),
        )
    };
    // Sent notifications: kept for it, and emailed at its email.
    let optional_email = e.fields.iter().any(|f| f.name == "email" && f.optional);
    let (receives, kit, notified) = notifiable(app, name, optional_email);
    used.extend(kit);
    let address = set(["Address"]);
    let mut crates = vec![("laravel::model", set(["model"]))];
    if receives.contains("ReceivesMail") {
        crates.push(("laravel::mail", address));
    }
    crates.push(("laravel::notification", receives));
    crates.push(("serde_json", set(["Value", "json"])));
    let crates: Vec<(&str, &BTreeSet<String>)> = crates.iter().map(|(path, names)| (*path, names)).collect();
    let imports = uses(&crates, &[("crate::highlevel", &used)]);
    let content = format!(
        "{HEADER}{imports}\n{about}#[model(table = {table})]\npub struct {name} {{\n{fields}}}\n\nimpl {name} {{\n{methods}\n    /// The {one} with every column, as Laravel answers with a model.\n    pub fn record(&self) -> Value {{\n        json!({{\n{record}        }})\n    }}\n}}\n{holds}{notified}",
        about = comment(&format!("A row of `{}`. Methods of your own go in {}.rs.", e.table, model_module(name)), "", "/// "),
        table = lit(&e.table),
    );
    GenFile::new(format!("src/models/{}_gen.rs", model_module(name)), content)
}

/// The half of a model that is yours: written once, never again.
fn model_own(e: &EntityInfo) -> GenFile {
    let content = format!(
        "{}\nuse super::{name};\n\nimpl {name} {{}}\n",
        comment(
            &format!(
                "Methods of your own for {name} go here. Highlevel writes this file once and leaves it to you; the struct is in {file}_gen.rs.",
                name = e.name,
                file = model_module(&e.name)
            ),
            "",
            "//! "
        ),
        name = e.name,
    );
    GenFile::new(format!("src/models/{}.rs", model_module(&e.name)), content).owned()
}

/// Whether a model is emailed as a recipient: it has an address.
pub(super) fn emailed(app: &AppManifest, model: &str) -> bool {
    model == USER || app.entity(model).is_some_and(|e| e.fields.iter().any(|f| f.name == "email" && f.column.is_some()))
}

/// How a model is sent the app's notifications: kept for it under the class
/// Laravel names it by, and emailed at its email, as `Notifiable` routes
/// them in PHP. What it uses from outside and from the kit, and the impls;
/// nothing for a model no notification is sent to.
fn notifiable(app: &AppManifest, model: &str, optional_email: bool) -> (BTreeSet<String>, BTreeSet<String>, String) {
    let sent: Vec<&app::NotificationInfo> = app.notifications.iter().filter(|n| n.to == model).collect();
    let (mut outside, mut kit, mut text) = (BTreeSet::new(), BTreeSet::new(), String::new());
    if sent.is_empty() {
        return (outside, kit, text);
    }
    let one = lower(model);
    let a = article(&one);
    kit.extend(set(["Notifiable", "Recipient"]));
    text.push_str(&format!(
        "\nimpl Notifiable for {model} {{\n    /// What the {one}'s notifications are kept under, as Laravel names {a} {one}.\n    fn notified(&self) -> Recipient {{\n        Recipient::new({}, self.id)\n    }}\n}}\n",
        lit(&super::php::model_class(app, model)),
    ));
    if sent.iter().any(|n| n.via.iter().any(|v| v == "database")) {
        outside.insert("Receives".to_string());
        kit.insert("Notices".to_string());
        text.push_str(&format!(
            "\nimpl Receives<Notices> for {model} {{\n    /// Where the notifications kept for the {one} are kept: under the {one}.\n    fn route(&self) -> Option<Recipient> {{\n        Some(self.notified())\n    }}\n}}\n",
        ));
    }
    if sent.iter().any(|n| n.via.iter().any(|v| v == "mail")) && emailed(app, model) {
        outside.insert("ReceivesMail".to_string());
        // An email that is empty has nowhere to go: nothing is sent, as PHP sends nothing.
        let email = if optional_email { "self.email.as_deref()?" } else { "self.email.as_str()" };
        text.push_str(&format!(
            "\nimpl ReceivesMail for {model} {{\n    /// Where the {one}'s emails go: the {one}'s email, where there is one.\n    fn mail_address(&self) -> Option<Address> {{\n        let email = {email};\n        (!email.is_empty()).then(|| Address::new(email))\n    }}\n}}\n",
        ));
    }
    (outside, kit, text)
}

/// The kit's own model of a user, as every answer reads it.
fn user_model(app: &AppManifest) -> GenFile {
    let role = if app.uses_roles() { "            \"role\": self.role,\n" } else { "" };
    // A user is sent notifications, kept under the class Laravel names a user by.
    let (outside, mut kit, notifiable) = notifiable(app, USER, false);
    kit.insert("stamp".to_string());
    let mut crates: Vec<(&str, &BTreeSet<String>)> = Vec::new();
    let address = set(["Address"]);
    if outside.contains("ReceivesMail") {
        crates.push(("laravel::mail", &address));
    }
    crates.push(("laravel::notification", &outside));
    let json = set(["Value", "json"]);
    crates.push(("serde_json", &json));
    let user = set(["User"]);
    let imports = uses(&crates, &[("crate::highlevel", &kit), ("crate::models", &user)]);
    let content = format!(
        "{HEADER}{imports}\nimpl User {{\n    /// The user as Laravel answers with one, without what is kept secret.\n    pub fn record(&self) -> Value {{\n        json!({{\n            \"id\": self.id,\n            \"name\": self.name,\n            \"email\": self.email,\n            \"email_verified_at\": stamp(self.email_verified_at),\n{role}            \"created_at\": stamp(Some(self.created_at)),\n            \"updated_at\": stamp(Some(self.updated_at)),\n        }})\n    }}\n}}\n{notifiable}"
    );
    GenFile::new("src/models/user_gen.rs", content)
}

/// The module of the app's models, which the kit's `models/mod.rs` declares.
fn models_module(app: &AppManifest) -> GenFile {
    let mut modules: Vec<String> = vec!["user_gen".to_string()];
    for e in &app.entities {
        modules.push(model_module(&e.name));
        modules.push(format!("{}_gen", model_module(&e.name)));
    }
    modules.sort_by(|a, b| version_cmp(a, b));
    let mods: String = modules.iter().map(|m| format!("#[path = \"{m}.rs\"]\nmod {m};\n")).collect();
    let mut exported: Vec<String> = app.entities.iter().map(|e| format!("{}_gen", model_module(&e.name))).collect();
    exported.sort_by(|a, b| version_cmp(a, b));
    let exports: String = exported.iter().map(|m| format!("pub use self::{m}::*;\n")).collect();
    let content = format!(
        "{HEADER}{}\n{mods}{}{exports}",
        comment("The app's models, as its entries describe them: each written by Highlevel in `{name}_gen.rs`, with the methods of your own in `{name}.rs`.", "", "//! "),
        if exports.is_empty() { "" } else { "\n" },
    );
    GenFile::new("src/models/highlevel.rs", content)
}

// ---------------------------------------------------------------- policies

/// A rule as Rust reads it, the record named `record`.
pub(super) fn rule_rs(app: &AppManifest, entity: &str, rule: &[Allow], has_record: bool) -> Vec<String> {
    let parts: Vec<String> = rule
        .iter()
        .map(|allow| match allow {
            Allow::Public => "true".to_string(),
            Allow::Authenticated => "user.is_some()".to_string(),
            Allow::Role { role } => format!("has_role(user, {})", lit(role)),
            Allow::Owner { field } if has_record => {
                let f = app.entity(entity).and_then(|e| e.field(field));
                let column = f.and_then(|f| f.column.clone()).unwrap_or_else(|| format!("{field}_id"));
                if f.is_some_and(|f| f.optional) {
                    format!("user.is_some_and(|user| record.{} == Some(user.id))", field_name(&column))
                } else {
                    format!("user.is_some_and(|user| record.{} == user.id)", field_name(&column))
                }
            }
            // Nobody owns what is not one record.
            Allow::Owner { .. } => "false".to_string(),
        })
        .collect();
    if parts.iter().any(|p| p == "true") {
        return vec!["true".to_string()];
    }
    let parts: Vec<String> = parts.into_iter().filter(|p| p != "false").collect();
    if parts.is_empty() {
        return vec!["false".to_string()];
    }
    parts
}

fn policy(app: &AppManifest, p: &app::PolicyInfo) -> GenFile {
    let entity = p.entity.as_str();
    let mut ops: Vec<String> = ["list", "show", "create", "update", "delete"].iter().map(|s| s.to_string()).collect();
    ops.extend(p.rules.keys().filter(|op| !ops.contains(op)).cloned().collect::<Vec<_>>());
    let mut funcs = String::new();
    let mut roles = false;
    let mut records = false;
    for op in &ops {
        let has_record = on_record(app, entity, op);
        let (said, parts) = match p.rules.get(op) {
            Some(rule) => (app::rule_text(rule), rule_rs(app, entity, rule, has_record)),
            None => ("no rule, so nobody may".to_string(), vec!["false".to_string()]),
        };
        let body = parts.join(" || ");
        roles |= body.contains("has_role(");
        let user = if body.contains("user") { "user" } else { "_user" };
        let params = if has_record {
            records = true;
            let record = if body.contains("record.") { "record" } else { "_record" };
            format!("{user}: Option<&User>, {record}: &{entity}")
        } else {
            format!("{user}: Option<&User>")
        };
        let name = ability(entity, op);
        let head = format!("pub fn {name}({params}) -> bool {{");
        let head = if head.len() > WIDTH {
            format!("pub fn {name}(\n    {},\n) -> bool {{", params.replace(", ", ",\n    "))
        } else {
            head
        };
        funcs.push_str(&format!(
            "\n/// {}: {said}.\n{head}\n{}}}\n",
            crate::names::studly(op),
            either(&parts, "||", 4, "", "")
        ));
    }
    let mut models = set(["User"]);
    if records {
        models.insert(entity.to_string());
    }
    let mut own = vec![("crate::models", &models)];
    let role = set(["has_role"]);
    if roles {
        own.push(("super", &role));
    }
    let imports = uses(&[], &own);
    let content = format!(
        "{HEADER}//! Who may do what with {what}.\n\n{imports}{funcs}",
        what = table_name(entity).replace('_', " "),
    );
    GenFile::new(format!("src/policies/{}.rs", model_module(entity)), content)
}

/// The entities whose policies are written: each with one, and each served without one, which lets nobody in.
fn policies(app: &AppManifest) -> Vec<app::PolicyInfo> {
    let mut out: Vec<app::PolicyInfo> = app
        .policies
        .iter()
        .map(|p| app::PolicyInfo { name: p.name.clone(), entity: p.entity.clone(), domain: p.domain.clone(), rules: p.rules.clone() })
        .collect();
    for e in app.entities.iter().filter(|e| !app.policies.iter().any(|p| p.entity == e.name)) {
        if app.controllers.iter().any(|c| c.entity == e.name) {
            out.push(app::PolicyInfo { name: format!("{}Policy", e.name), entity: e.name.clone(), domain: e.domain.clone(), rules: Default::default() });
        }
    }
    out
}

fn policies_module(app: &AppManifest, written: &[app::PolicyInfo]) -> GenFile {
    let mut modules: Vec<String> = written.iter().map(|p| model_module(&p.entity)).collect();
    // Who may open the app's own pages.
    if super::rust_pages::opens_pages(app) {
        modules.push("pages".to_string());
    }
    modules.sort_by(|a, b| version_cmp(a, b));
    modules.dedup();
    let mods: String = modules.iter().map(|m| format!("mod {m};\n")).collect();
    let exports: String = modules.iter().map(|m| format!("pub use self::{m}::*;\n")).collect();
    let role = if app.uses_roles() {
        "\n/// Whether the user has a role.\npub fn has_role(user: Option<&crate::models::User>, role: &str) -> bool {\n    user.is_some_and(|user| user.role.as_deref() == Some(role))\n}\n"
    } else {
        ""
    };
    let lists = if mods.is_empty() { String::new() } else { format!("\n{mods}\n{exports}") };
    let content = format!(
        "{HEADER}{}{lists}{role}",
        comment("Who may do what. Each operation of an entity's policy is a function that is given the user, `None` for a guest, and the record when the operation is on one.", "", "//! "),
    );
    GenFile::new("src/policies/mod.rs", content)
}

// ---------------------------------------------------------------- resources

/// The function a resource is: `order_resource`.
fn resource_fn(name: &str) -> String {
    snake(name)
}

/// How a field of an entity (or of a user) is answered, read from `recv`.
fn answer(app: &AppManifest, entity: &str, field: &str, recv: &str, used: &mut BTreeSet<String>) -> String {
    if entity == USER {
        return match field {
            "created_at" | "updated_at" => {
                used.insert("stamp".into());
                format!("stamp(Some({recv}.{field}))")
            }
            "email_verified_at" => {
                used.insert("stamp".into());
                format!("stamp({recv}.email_verified_at)")
            }
            "id" | "name" | "email" | "role" => format!("{recv}.{field}"),
            _ => "null".to_string(),
        };
    }
    if matches!(field, "id" | "created_at" | "updated_at") {
        return format!("{recv}.{field}");
    }
    let Some(f) = app.entity(entity).and_then(|e| e.field(field)) else { return "null".to_string() };
    let Some(column) = f.column.as_deref() else { return "null".to_string() };
    match f.kind.as_str() {
        "file" | "image" => {
            used.insert("file_link".into());
            format!("file_link({recv}.{}.as_deref()).await?", field_name(column))
        }
        _ => format!("{recv}.{}", field_name(column)),
    }
}

/// The column of an entity's field that holds a file, if it is one.
fn file_column<'a>(app: &'a AppManifest, entity: &str, field: &str) -> Option<&'a str> {
    let f = app.entity(entity)?.field(field)?;
    if f.is_file() { f.column.as_deref() } else { None }
}

/// What a loaded relation is kept in: `customer_by_id`, `items_of`.
pub(super) fn relation_var(l: &Loaded) -> String {
    if l.many {
        format!("{}_of", l.head)
    } else {
        format!("{}_by_id", l.head)
    }
}

/// A model's query, on its named connection if it has one.
pub(super) fn query_of(app: &AppManifest, model: &str, used: &mut BTreeSet<String>) -> String {
    let connection = if model == USER { String::new() } else { super::go::connection_of(app, model) };
    if connection.is_empty() {
        format!("{model}::query()")
    } else {
        used.insert("on".into());
        format!("on({model}::query(), {})", lit(&connection))
    }
}

/// The key a record holds of the one it belongs to, 0 for none.
pub(super) fn key_of(recv: &str, column: &str, optional: bool) -> String {
    if optional {
        format!("{recv}.{}.unwrap_or_default()", field_name(column))
    } else {
        format!("{recv}.{}", field_name(column))
    }
}

fn resource(app: &AppManifest, res: &ResourceInfo) -> GenFile {
    let entity = res.entity.as_str();
    let loaded = relations(app, entity, &res.fields);
    let mut used: BTreeSet<String> = BTreeSet::new();
    let mut models: BTreeSet<String> = set([entity]);
    let mut loads = String::new();
    for l in &loaded {
        let var = relation_var(l);
        let model = l.target.clone();
        models.insert(model.clone());
        let query = query_of(app, &model, &mut used);
        let query = if query.contains("on(") {
            loads.push_str(&format!("    let query = {query};\n"));
            "query".to_string()
        } else {
            query
        };
        if l.many {
            used.insert("children".into());
            loads.push_str("    let keys = records.iter().map(|record| record.id);\n");
            let key = format!("|child| {}", key_of("child", &l.column, l.optional));
            loads.push_str(&call(&format!("let {var} = "), "children", &[query, lit(&l.column), "keys".into(), key], ".await?;", 4));
        } else {
            used.insert("by_id".into());
            loads.push_str(&format!("    let keys = records.iter().map(|record| {});\n", key_of("record", &l.column, l.optional)));
            loads.push_str(&call(&format!("let {var} = "), "by_id", &[query, "keys".into(), "|related| related.id".into()], ".await?;", 4));
        }
    }
    let mut rows = String::new();
    let mut done: Vec<&str> = Vec::new();
    for path in &res.fields {
        let parts: Vec<&str> = path.split('.').collect();
        let head = parts[0];
        let relation = loaded.iter().find(|l| l.head == head);
        let var = relation.map(relation_var).unwrap_or_default();
        match (parts.len(), relation) {
            (1, Some(l)) if l.many => rows.push_str(&format!(
                "            {}: {var}.get(&record.id).map_or_else(Vec::new, |found| found.iter().map({}::record).collect()),\n",
                lit(head),
                l.target
            )),
            (1, Some(l)) => rows.push_str(&format!(
                "            {}: {var}.get(&{}).map({}::record),\n",
                lit(head),
                key_of("record", &l.column, l.optional),
                l.target
            )),
            (1, None) => rows.push_str(&format!("            {}: {},\n", lit(head), answer(app, entity, head, "record", &mut used))),
            (_, Some(l)) if !l.many => {
                if done.contains(&head) {
                    continue;
                }
                done.push(head);
                let key = key_of("record", &l.column, l.optional);
                let mut inner = String::new();
                for p in res.fields.iter().map(|f| f.split('.').collect::<Vec<_>>()).filter(|p| p.len() == 2 && p[0] == head) {
                    // A file's link is made outside the closure, which can't wait for it.
                    if let Some(column) = file_column(app, &l.target, p[1]) {
                        used.insert("file_link".into());
                        inner.push_str(&format!(
                            "                {}: file_link({var}.get(&{key}).and_then(|related| related.{}.as_deref())).await?,\n",
                            lit(p[1]),
                            field_name(column)
                        ));
                        continue;
                    }
                    inner.push_str(&format!(
                        "                {}: {var}.get(&{key}).map(|related| json!({})),\n",
                        lit(p[1]),
                        answer(app, &l.target, p[1], "related", &mut used)
                    ));
                }
                rows.push_str(&format!("            {}: {{\n{inner}            }},\n", lit(head)));
            }
            _ => rows.push_str(&format!("            {}: null,\n", lit(path))),
        }
    }
    let said: Vec<String> = res.fields.iter().map(|f| f.replace('.', "'s ").replace('_', " ")).collect();
    let imports = uses(&[("serde_json", &set(["Value", "json"]))], &[("crate::highlevel", &used), ("crate::models", &models)]);
    let name = resource_fn(&res.name);
    let content = format!(
        "{HEADER}{imports}\n{about}///\n/// # Errors\n///\n/// Fails when the records it reads can't be read.\npub async fn {name}(records: &[{entity}]) -> laravel::Result<Vec<Value>> {{\n{loads}    let mut shaped = Vec::with_capacity(records.len());\n    for record in records {{\n        shaped.push(json!({{\n{rows}        }}));\n    }}\n    Ok(shaped)\n}}\n",
        about = comment(&format!("How the {} API answers with {}: {}.", res.api, table_name(entity).replace('_', " "), said.join(", ")), "", "/// "),
    );
    GenFile::new(format!("{}/resources/{name}.rs", api_dir(&res.api)), content)
}

fn resources_module(app: &AppManifest, version: &str) -> Option<GenFile> {
    let mut names: Vec<String> = app.resources.iter().filter(|r| r.api == version).map(|r| resource_fn(&r.name)).collect();
    if names.is_empty() {
        return None;
    }
    names.sort_by(|a, b| version_cmp(a, b));
    let mods: String = names.iter().map(|m| format!("mod {m};\n")).collect();
    let exports: String = names.iter().map(|m| format!("pub use self::{m}::{m};\n")).collect();
    let content = format!("{HEADER}//! How the {version} API answers with each model.\n\n{mods}\n{exports}");
    Some(GenFile::new(format!("{}/resources/mod.rs", api_dir(version)), content))
}

// ---------------------------------------------------------------- checks

/// A rule as the bridge holds it: `Rule::new("note", Kind::Text)`, or a
/// struct of what differs from that, at an indent.
fn rule_lit(rule: &GoRule, except: &str, indent: usize) -> String {
    labeled_rule(rule, except, indent, "")
}

/// A rule whose field is called something of its own in its messages.
fn labeled_rule(rule: &GoRule, except: &str, indent: usize, label: &str) -> String {
    let kind = match rule.kind.as_str() {
        "HTML" => "Html".to_string(),
        other => other.to_string(),
    };
    let base = format!("Rule::new({}, Kind::{kind})", lit(&rule.name));
    let pad = " ".repeat(indent + 4);
    let mut fields: Vec<String> = Vec::new();
    if rule.required {
        fields.push("required: true".into());
    }
    if rule.nullable {
        fields.push("nullable: true".into());
    }
    if rule.most > 0 {
        fields.push(format!("most: {}", rule.most));
    }
    let list = |name: &str, items: &[String]| {
        let quoted: Vec<String> = items.iter().map(|v| lit(v)).collect();
        let head = format!("{name}: &");
        format!("{head}{}", array(&quoted, indent + 4, indent + 4 + head.len(), ","))
    };
    if !rule.values.is_empty() {
        fields.push(list("values", &rule.values));
    }
    let number = |n: f64| format!("{n:?}");
    if let Some(min) = rule.min {
        fields.push(format!("min: Some({})", number(min)));
    }
    if let Some(max) = rule.max {
        fields.push(format!("max: Some({})", number(max)));
    }
    let table = |connection: &str, name: &str| {
        if connection.is_empty() {
            format!("Table::named({})", lit(name))
        } else {
            format!("Table::on({}, {})", lit(connection), lit(name))
        }
    };
    if let Some((connection, name)) = &rule.within {
        fields.push(format!("within: {}", table(connection, name)));
    }
    if let Some((connection, name, column)) = &rule.unique {
        fields.push(format!("unique: Some(Unique::on({}, {}, {except}))", table(connection, name), lit(column)));
    }
    if !rule.accept.is_empty() {
        fields.push(list("accept", &rule.accept));
    }
    if !label.is_empty() {
        fields.push(format!("label: {}", lit(label)));
    }
    if fields.is_empty() {
        return base;
    }
    let mut out = String::from("Rule {\n");
    for field in fields {
        out.push_str(&format!("{pad}{field},\n"));
    }
    out.push_str(&format!("{pad}..{base}\n{}}}", " ".repeat(indent)));
    out
}

/// What a check uses of the bridges, for its rules.
fn rule_names<'r>(rules: impl IntoIterator<Item = &'r GoRule>, used: &mut BTreeSet<String>) {
    let rules: Vec<&GoRule> = rules.into_iter().collect();
    if rules.is_empty() {
        used.insert("Rule".into());
        return;
    }
    used.insert("Rule".into());
    used.insert("Kind".into());
    if rules.iter().any(|r| r.within.is_some() || r.unique.is_some()) {
        used.insert("Table".into());
    }
    if rules.iter().any(|r| r.unique.is_some()) {
        used.insert("Unique".into());
    }
}

/// Rules as a table of their own: `static NAME: [Rule; n] = [...];`.
pub(super) fn rules_static(name: &str, about: &str, rules: &[GoRule], used: &mut BTreeSet<String>) -> String {
    rule_names(rules, used);
    let head = format!("static {name}: [Rule; {}] = ", rules.len());
    let single = rules.len() == 1;
    let items: Vec<String> = rules.iter().map(|r| rule_lit(r, "0", if single { 0 } else { 4 })).collect();
    format!("\n{}{head}{};\n", comment(about, "", "/// "), array(&items, 0, head.len(), ";"))
}

/// Rules as a table of their own, each field called in its messages what
/// it is given beside it, or its own name where that is empty.
pub(super) fn labeled_rules_static(name: &str, about: &str, rules: &[(GoRule, String)], used: &mut BTreeSet<String>) -> String {
    rule_names(rules.iter().map(|(rule, _)| rule), used);
    let head = format!("static {name}: [Rule; {}] = ", rules.len());
    let single = rules.len() == 1;
    let items: Vec<String> = rules.iter().map(|(r, label)| labeled_rule(r, "0", if single { 0 } else { 4 }, label)).collect();
    format!("\n{}{head}{};\n", comment(about, "", "/// "), array(&items, 0, head.len(), ";"))
}

/// Rules that name the record which may keep its own values.
pub(super) fn rules_fn(name: &str, about: &str, rules: &[GoRule], used: &mut BTreeSet<String>) -> String {
    rule_names(rules, used);
    let single = rules.len() == 1;
    let items: Vec<String> = rules.iter().map(|r| rule_lit(r, "except", if single { 4 } else { 8 })).collect();
    format!(
        "\n{}fn {name}(except: u64) -> [Rule; {}] {{\n    {}\n}}\n",
        comment(about, "", "/// "),
        rules.len(),
        array(&items, 4, 4, "")
    )
}

// ---------------------------------------------------------------- handlers

/// How a handler knows who calls: a required token is checked before the
/// handler runs; an optional one is read here; otherwise nobody is known.
fn caller(route: &Route, used: &mut BTreeSet<String>, models: &mut BTreeSet<String>) -> String {
    match route.auth.as_str() {
        "token" => {
            models.insert(USER.into());
            "    let user: Option<User> = request.user().await?;\n".to_string()
        }
        "optional" => {
            used.insert("token_user".into());
            "    let user = token_user(&request).await?;\n".to_string()
        }
        _ => {
            models.insert(USER.into());
            "    let user: Option<User> = None;\n".to_string()
        }
    }
}

fn found(app: &AppManifest, entity: &str, mutable: bool, used: &mut BTreeSet<String>) -> String {
    used.insert("path_key".into());
    used.insert("missing".into());
    let query = query_of(app, entity, used);
    format!(
        "    let (key, asked) = path_key(&request);\n    let Some({}record) = {query}.find(key).await? else {{\n        return Ok(missing({}, &asked));\n    }};\n",
        if mutable { "mut " } else { "" },
        lit(entity)
    )
}

fn allowed(entity: &str, op: &str, with_record: bool, used: &mut BTreeSet<String>) -> String {
    used.insert("forbidden".into());
    let args = if with_record { "user.as_ref(), &record" } else { "user.as_ref()" };
    format!("    if !policies::{}({args}) {{\n        return Ok(forbidden());\n    }}\n", ability(entity, op))
}

fn checked(rules: &str, used: &mut BTreeSet<String>) -> String {
    for name in ["sent", "check", "Database", "refuse"] {
        used.insert(name.into());
    }
    format!(
        "    let sent = sent(&mut request).await?;\n    let (passed, wrong) = check(&Database, {rules}, &sent).await?;\n    if let Some(wrong) = wrong {{\n        return Ok(refuse(&wrong));\n    }}\n"
    )
}

/// Keeps the files a request sent for a record of an entity that holds any,
/// before the record holds where they are.
pub(super) fn kept_files(entity: &EntityInfo, used: &mut BTreeSet<String>) -> String {
    if !entity.fields.iter().any(FieldInfo::is_file) {
        return String::new();
    }
    used.insert("keep_files".into());
    format!(
        "    // The files sent are kept first; the record holds where they are.\n    let mut passed = passed;\n    keep_files({}, &mut passed).await?;\n",
        lit(&entity.table)
    )
}

/// Names a handler holds already, or calls, which an input does not take.
const HANDLER_NAMES: [&str; 28] = [
    "request", "user", "key", "asked", "record", "sent", "passed", "wrong", "result", "shaped", "error", "records", "logic", "policies",
    "text", "text_or_nil", "integer", "integer_or_nil", "boolean", "boolean_or_nil", "given", "data", "failure", "as_fixed", "written", "id",
    "refused", "done",
];

/// An endpoint's input as its action takes it, from what passed the check,
/// in a line of its own: the name it is passed by. A record is found first,
/// and one that is not there is answered so.
pub(super) fn input_value(
    app: &AppManifest,
    input: &ParamInfo,
    body: &mut String,
    used: &mut BTreeSet<String>,
    models: &mut BTreeSet<String>,
    steps: &mut BTreeSet<String>,
) -> String {
    let mut name = snake(&input.name);
    if HANDLER_NAMES.contains(&name.as_str()) || super::rust_steps::is_reserved(&name) {
        name.push_str("_sent");
    }
    used.insert("given".into());
    let sent = format!("given(&passed.values, {})", lit(&input.name));
    let maybe = input.optional;
    let call = |f: &str, used: &mut BTreeSet<String>| {
        used.insert(f.into());
        format!("{f}({sent})")
    };
    let value = match input.kind.as_str() {
        "integer" if maybe => call("integer_or_nil", used),
        "integer" => call("integer", used),
        "boolean" if maybe => call("boolean_or_nil", used),
        "boolean" => call("boolean", used),
        "text" | "longtext" | "email" if maybe => call("text_or_nil", used),
        "text" | "longtext" | "email" => call("text", used),
        // A decimal keeps the text it was sent as, as PHP's string parameter does.
        "decimal" | "money" => {
            steps.insert("as_fixed".into());
            format!("as_fixed({sent})")
        }
        "date" => call("day_from", used),
        "datetime" => call("moment_from", used),
        model => {
            models.insert(model.to_string());
            let query = query_of(app, model, used);
            if maybe {
                used.insert("key_or_nil".into());
                steps.insert("related".into());
                body.push_str(&format!("    let mut {name} = related({query}, key_or_nil({sent})).await?;\n"));
                return format!("{name}.as_mut()");
            }
            steps.insert("find_or_fail".into());
            used.insert("failure".into());
            body.push_str(&format!(
                "    let mut {name} = match find_or_fail({query}, {}, {sent}).await {{\n        Ok(found) => found,\n        Err(error) => return Ok(failure(error)),\n    }};\n",
                lit(model)
            ));
            return format!("&mut {name}");
        }
    };
    body.push_str(&format!("    let {name} = {value};\n"));
    name
}

fn shaped(shape: &str, status: u16, used: &mut BTreeSet<String>) -> String {
    used.insert("data".into());
    format!("    let shaped = {shape}(&[record]).await?;\n    Ok(data({status}, &shaped[0]))\n")
}

fn list_filter(entity: &EntityInfo, name: &str, used: &mut BTreeSet<String>) -> String {
    let f = entity.field(name);
    let column = lit(&f.and_then(|f| f.column.clone()).unwrap_or_else(|| name.to_string()));
    used.insert("given".into());
    let mut value = |call: &str| {
        used.insert(call.split("::").next().unwrap_or(call).to_string());
        format!("{call}(value)")
    };
    let condition = match f.map(|f| f.kind.as_str()).unwrap_or_default() {
        "integer" | "belongs_to" => format!("col({column}).eq({})", value("integer")),
        "decimal" | "money" => format!("col({column}).eq({}.unwrap_or_default())", value("number")),
        "boolean" => format!("col({column}).eq({})", value("boolean")),
        // A date or a moment asked for is a day: the records of that day, in UTC.
        "date" | "datetime" => format!("col({column}).date().eq({}.text().unwrap_or_default())", value("day_from")),
        // Tags are a list: a record is kept when one of its tags is the one asked for.
        "tags" => format!("col({column}).json_contains({})", value("text")),
        _ => format!("col({column}).eq({})", value("text")),
    };
    format!("    let value = given(&passed, {});\n    if !value.is_null() {{\n        query = query.filter({condition});\n    }}\n", lit(name))
}

fn controller(app: &AppManifest, c: &ControllerInfo) -> Option<GenFile> {
    let entity = app.entity(&c.entity)?;
    let name = entity.name.as_str();
    let shape = resource_fn(&c.resource);
    let routes: Vec<&Route> = app.routes.iter().filter(|r| r.api == c.api && r.controller == c.name && r.action.is_none()).collect();
    let route = |op: &str| routes.iter().find(|r| r.operation == op).copied();
    let mut used: BTreeSet<String> = BTreeSet::new();
    let mut models: BTreeSet<String> = set([name]);
    let mut funcs = String::new();
    let mut rules = String::new();
    let mut consts = String::new();
    let mut uses_col = false;
    let what = table_name(name).replace('_', " ");
    let one = lower(name);
    let a = article(&one);

    if let Some(route) = route("list") {
        let mut body = caller(route, &mut used, &mut models);
        body.push_str(&allowed(name, "list", false, &mut used));
        let checks = list_rules(app, route);
        rules.push_str(&rules_static("LIST_RULES", "What a list may be asked.", &checks, &mut used));
        body.push_str(&checked("&LIST_RULES", &mut used));
        body.push_str("    let passed = passed.values;\n");
        let searched = route.search && !entity.searchable.is_empty();
        let changed = searched || !route.filters.is_empty();
        let query = query_of(app, name, &mut used);
        body.push_str(&format!("    let {}query = {query};\n", if changed { "mut " } else { "" }));
        for filter in &route.filters {
            uses_col = true;
            body.push_str(&list_filter(entity, filter, &mut used));
        }
        used.insert("given".into());
        used.insert("text".into());
        used.insert("sorted".into());
        if searched {
            used.insert("searched".into());
            let columns: Vec<String> =
                entity.searchable.iter().map(|s| lit(&entity.field(s).and_then(|f| f.column.clone()).unwrap_or_else(|| s.clone()))).collect();
            let head = format!("const SEARCHED: [&str; {}] = ", columns.len());
            consts.push_str(&format!(
                "\n/// The columns a search looks in: the text as it is, anywhere in one of them, case ignored.\n{head}{};\n",
                array(&columns, 0, head.len(), ";")
            ));
            body.push_str("    let search = text(given(&passed, \"search\"));\n    if !search.is_empty() {\n        query = searched(query, &SEARCHED, &search);\n    }\n");
        }
        let sorts: Vec<String> = route.sorts.iter().map(|s| lit(s)).collect();
        let head = format!("const SORTS: [&str; {}] = ", sorts.len());
        consts.push_str(&format!("\n/// The columns a list may be sorted by.\n{head}{};\n", array(&sorts, 0, head.len(), ";")));
        body.push_str(&format!(
            "    let sort = text(given(&passed, \"sort\"));\n    let query = sorted(query, &sort, &SORTS, {});\n",
            if searched { "!search.is_empty()" } else { "false" }
        ));
        for name in ["page_asked", "list_url", "paginate", "answer"] {
            used.insert(name.into());
        }
        body.push_str(&format!(
            "    let (per_page, page) = page_asked(&passed);\n    let total = query.count().await?;\n    let records = query.for_page(page, per_page).get().await?;\n    let shaped = {shape}(&records).await?;\n    let url = list_url(&request);\n    let raw_query = request.uri().query().unwrap_or_default();\n    Ok(answer(200, &paginate(&url, raw_query, page, per_page, total, shaped)))\n"
        ));
        funcs.push_str(&format!("\n/// Lists {what}, a page at a time.\npub async fn index(mut request: Request) -> laravel::Result<Response> {{\n{body}}}\n"));
    }
    if let Some(route) = route("show") {
        let mut body = caller(route, &mut used, &mut models);
        body.push_str(&found(app, name, false, &mut used));
        body.push_str(&allowed(name, "show", true, &mut used));
        body.push_str(&shaped(&shape, 200, &mut used));
        funcs.push_str(&format!("\n/// Answers with one {one}.\npub async fn show(request: Request) -> laravel::Result<Response> {{\n{body}}}\n"));
    }
    let request_fields = |op: &str| -> Vec<&FieldInfo> {
        c.requests
            .get(op)
            .and_then(|r| app.requests.iter().find(|q| q.api == c.api && &q.name == r))
            .map(|q| q.fields.iter().filter_map(|f| entity.field(f)).collect())
            .unwrap_or_default()
    };
    if let Some(route) = route("create") {
        let checks: Vec<GoRule> = request_fields("create").iter().filter_map(|f| field_rule(app, entity, f, false)).collect();
        rules.push_str(&rules_static("STORE_RULES", &format!("What a new {one} must be sent with."), &checks, &mut used));
        let mut body = caller(route, &mut used, &mut models);
        body.push_str(&allowed(name, "create", false, &mut used));
        body.push_str(&checked("&STORE_RULES", &mut used));
        body.push_str(&kept_files(entity, &mut used));
        let query = query_of(app, name, &mut used);
        let create = if query.starts_with("on(") {
            body.push_str(&format!("    let create = {query}.create();\n"));
            "create".to_string()
        } else {
            format!("{name}::create()")
        };
        body.push_str(&format!("    let record = {name}::filled({create}, &passed.values).await?;\n"));
        body.push_str(&shaped(&shape, 201, &mut used));
        funcs.push_str(&format!("\n/// Keeps a new {one}.\npub async fn store(mut request: Request) -> laravel::Result<Response> {{\n{body}}}\n"));
    }
    if let Some(route) = route("update") {
        let checks: Vec<GoRule> = request_fields("update").iter().filter_map(|f| field_rule(app, entity, f, true)).collect();
        let named = checks.iter().any(|r| r.unique.is_some());
        let call_rules = if named {
            rules.push_str(&rules_fn(
                "update_rules",
                &format!("What {a} {one} may be changed with; `except` is its id, which may keep its own values."),
                &checks,
                &mut used,
            ));
            "&update_rules(record.id)"
        } else {
            rules.push_str(&rules_static("UPDATE_RULES", &format!("What {a} {one} may be changed with."), &checks, &mut used));
            "&UPDATE_RULES"
        };
        let mut body = caller(route, &mut used, &mut models);
        body.push_str(&found(app, name, true, &mut used));
        body.push_str(&allowed(name, "update", true, &mut used));
        body.push_str(&checked(call_rules, &mut used));
        body.push_str(&kept_files(entity, &mut used));
        body.push_str(&format!(
            "    // Only what differs is written, and only then is the record's time changed.\n    {name}::changed(record.update(), &passed.values).await?;\n"
        ));
        body.push_str(&shaped(&shape, 200, &mut used));
        funcs.push_str(&format!("\n/// Changes {a} {one}.\npub async fn update(mut request: Request) -> laravel::Result<Response> {{\n{body}}}\n"));
    }
    if let Some(route) = route("delete") {
        let mut body = caller(route, &mut used, &mut models);
        body.push_str(&found(app, name, false, &mut used));
        body.push_str(&allowed(name, "delete", true, &mut used));
        used.insert("answer".into());
        body.push_str("    record.delete().await?;\n    Ok(answer(204, &()))\n");
        funcs.push_str(&format!("\n/// Deletes {a} {one}.\npub async fn destroy(request: Request) -> laravel::Result<Response> {{\n{body}}}\n"));
    }
    // The endpoints of the controller's own, each served by an action: the
    // record found, the caller allowed, the input checked, then the action,
    // whose failure is answered as Laravel renders it.
    let mut uses_logic = false;
    let mut shapes: BTreeSet<String> = set([shape.as_str()]);
    let mut steps_used: BTreeSet<String> = BTreeSet::new();
    for e in &c.endpoints {
        let Some(action) = app.action(&e.action) else { continue };
        let Some(route) =
            app.routes.iter().find(|r| r.api == c.api && r.controller == c.name && r.action.is_some() && r.operation == e.name)
        else {
            continue;
        };
        uses_logic = true;
        let on_record = e.on == "record";
        let func = endpoint_fn(&e.name);
        let inputs: Vec<&ParamInfo> = action.params.iter().skip(usize::from(on_record)).collect();
        let mut body = caller(route, &mut used, &mut models);
        // The steps that ask who the user is are told.
        if super::rust_steps::asks_user(&action.steps) {
            steps_used.insert("runs_for".into());
            body.push_str("    runs_for(user.as_ref().map(|user| user.id));\n");
        }
        if on_record {
            body.push_str(&found(app, name, true, &mut used));
        }
        body.push_str(&allowed(name, &e.name, on_record, &mut used));
        let mut args = Vec::new();
        if on_record {
            args.push("&mut record".to_string());
        }
        if !inputs.is_empty() {
            let checks: Vec<GoRule> = inputs.iter().map(|p| input_rule(app, p)).collect();
            let rules_name = format!("{}_RULES", func.to_uppercase());
            rules.push_str(&rules_static(&rules_name, &format!("What `{}` is sent with.", e.name), &checks, &mut used));
            body.push_str(&checked(&format!("&{rules_name}"), &mut used));
            for input in &inputs {
                args.push(input_value(app, input, &mut body, &mut used, &mut models, &mut steps_used));
            }
        }
        let call = super::rust_expr::R::call(
            format!("logic::{}", super::rust_steps::action_fn(&action.name)),
            args.iter().map(super::rust_expr::R::atom).collect(),
        )
        .method("await", vec![]);
        // `.await` is a field, not a call: written as one.
        let call = match call {
            super::rust_expr::R::Method(x, _, _) => super::rust_expr::R::Await(x),
            other => other,
        };
        used.insert("failure".into());
        // What the action gives back is answered in the shape its type has in
        // this API, at 200 whatever the action did.
        match &action.returns {
            None => {
                used.insert("answer".into());
                body.push_str(&super::rust_expr::opening("if let Err(error) =", &call, 4));
                body.push_str("        return Ok(failure(error));\n    }\n    Ok(answer(204, &()))\n");
            }
            Some(ty) => {
                body.push_str(&super::rust_expr::opening("let result = match", &call, 4));
                body.push_str("        Ok(result) => result,\n        Err(error) => return Ok(failure(error)),\n    };\n");
                used.insert("data".into());
                let resource = app.resources.iter().find(|x| x.api == c.api && x.entity == ty.kind && (x.entity != c.entity || x.name == c.resource));
                let record = ty.kind == USER || app.entity(&ty.kind).is_some();
                match resource {
                    Some(res) if ty.list => {
                        let shape = resource_fn(&res.name);
                        body.push_str(&format!("    let shaped = {shape}(&result).await?;\n    Ok(data(200, &shaped))\n"));
                        shapes.insert(shape);
                    }
                    Some(res) => {
                        let shape = resource_fn(&res.name);
                        if ty.optional {
                            body.push_str("    let Some(result) = result else {\n        return Ok(data(200, &()));\n    };\n");
                        }
                        body.push_str(&format!("    let shaped = {shape}(&[result]).await?;\n    Ok(data(200, &shaped[0]))\n"));
                        shapes.insert(shape);
                    }
                    // A record no resource shapes is answered with every column, as Laravel answers a model.
                    None if record && ty.list => {
                        body.push_str("    let records: Vec<_> = result.iter().map(|record| record.record()).collect();\n    Ok(data(200, &records))\n");
                    }
                    None if record => {
                        if ty.optional {
                            body.push_str("    let Some(result) = result else {\n        return Ok(data(200, &()));\n    };\n");
                        }
                        body.push_str("    Ok(data(200, &result.record()))\n");
                    }
                    None => body.push_str("    Ok(data(200, &result))\n"),
                }
            }
        }
        let doc = match super::php::term(app, &action.name) {
            Some(text) => format!("`{} {}`: {}", route.method.to_uppercase(), route.path, super::go::lower_first(&text)),
            None => format!("`{} {}`, served by the action `{}`.", route.method.to_uppercase(), route.path, action.name),
        };
        let request = if inputs.is_empty() { "request" } else { "mut request" };
        funcs.push_str(&format!("\n{}pub async fn {func}({request}: Request) -> laravel::Result<Response> {{\n{body}}}\n", comment(&doc, "", "/// ")));
    }
    if funcs.is_empty() {
        return None;
    }
    let mut outside: Vec<(&str, &BTreeSet<String>)> = Vec::new();
    let col = set(["col"]);
    if uses_col {
        outside.push(("laravel::db", &col));
    }
    let http = set(["Request", "Response"]);
    outside.push(("laravel::http", &http));
    let policies = if uses_logic { set(["logic", "policies"]) } else { set(["policies"]) };
    let imports = uses(
        &outside,
        &[
            ("crate::highlevel", &used),
            ("crate::highlevel::steps", &steps_used),
            ("crate::models", &models),
            ("crate", &policies),
            ("super::resources", &shapes),
        ],
    );
    let mut ops: Vec<&str> = routes.iter().map(|r| r.operation.as_str()).collect();
    if uses_logic {
        ops.push("endpoints");
    }
    let content = format!(
        "{HEADER}{}\n{imports}{consts}{funcs}{rules}",
        comment(
            &format!("The {what} of the {} API: {}, each as the policy of {what} allows.", c.api, operations_said(&ops, &one, a)),
            "",
            "//! "
        ),
    );
    Some(GenFile::new(format!("{}/{}.rs", api_dir(&c.api), handler_module(name)), content))
}

/// What a controller serves, in words.
fn operations_said(ops: &[&str], one: &str, a: &str) -> String {
    let said: Vec<String> = ops
        .iter()
        .filter_map(|op| match *op {
            "list" => Some("the list, a page at a time".to_string()),
            "show" => Some(format!("one {one}")),
            "create" => Some(format!("a new {one}")),
            "update" => Some(format!("a change to {a} {one}")),
            "delete" => Some(format!("the deletion of {a} {one}")),
            _ => None,
        })
        .collect();
    match said.as_slice() {
        [] => "nothing yet".to_string(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

// ---------------------------------------------------------------- signing in

fn signing(app: &AppManifest, api: &ApiInfo) -> GenFile {
    let role = if app.uses_roles() { "        \"role\": user.role,\n" } else { "" };
    let mut used = set(["Database", "Invalid", "Kind", "Ordered", "Rule", "check", "data", "end_token", "given", "issue_token", "password_matches", "refuse", "sent", "text", "unauthenticated"]);
    let register = if api.register {
        for name in ["Table", "Unique", "confirm_password"] {
            used.insert(name.into());
        }
        "\n/// Makes an account and signs it in.\npub async fn register(mut request: Request) -> laravel::Result<Response> {\n    let sent = sent(&mut request).await?;\n    let (passed, wrong) = check(&Database, &REGISTER_RULES, &sent).await?;\n    // The password is confirmed, then long enough, then no longer than bcrypt reads.\n    if let Some(wrong) = confirm_password(wrong, &sent.values) {\n        return Ok(refuse(&wrong));\n    }\n    let passed = passed.values;\n    let user = User::create()\n        .name(text(given(&passed, \"name\")))\n        .email(text(given(&passed, \"email\")))\n        .password(text(given(&passed, \"password\")))\n        .await?;\n    signed_in(&user, &passed, 201).await\n}\n\n/// What a new account must be sent with.\nstatic REGISTER_RULES: [Rule; 5] = [\n    Rule {\n        required: true,\n        most: 255,\n        ..Rule::new(\"name\", Kind::Text)\n    },\n    Rule {\n        required: true,\n        unique: Some(Unique::on(Table::named(\"users\"), \"email\", 0)),\n        ..Rule::new(\"email\", Kind::Email)\n    },\n    Rule {\n        required: true,\n        min: Some(8.0),\n        ..Rule::new(\"password\", Kind::Text)\n    },\n    Rule {\n        nullable: true,\n        ..Rule::new(\"password_confirmation\", Kind::Text)\n    },\n    Rule {\n        nullable: true,\n        most: 255,\n        ..Rule::new(\"device_name\", Kind::Text)\n    },\n];\n"
    } else {
        ""
    };
    used.insert("answer".into());
    let imports = uses(
        &[("laravel::db", &set(["col"])), ("laravel::http", &set(["Request", "Response"])), ("serde_json", &set(["Value", "json"]))],
        &[("crate::highlevel", &used), ("crate::models", &set([USER]))],
    );
    let content = format!(
        "{HEADER}{}\n{imports}{register}\n/// Signs a caller in with an email and a password.\npub async fn login(mut request: Request) -> laravel::Result<Response> {{\n    let sent = sent(&mut request).await?;\n    let (passed, wrong) = check(&Database, &LOGIN_RULES, &sent).await?;\n    if let Some(wrong) = wrong {{\n        return Ok(refuse(&wrong));\n    }}\n    let passed = passed.values;\n    let email = text(given(&passed, \"email\"));\n    let password = text(given(&passed, \"password\"));\n    let user = User::query().filter(col(\"email\").eq(email)).first().await?;\n    if let Some(user) = user\n        && password_matches(&password, user.password.as_str()).await\n    {{\n        return signed_in(&user, &passed, 200).await;\n    }}\n    let mut wrong = Invalid::default();\n    wrong.add(\"email\", \"These credentials do not match our records.\");\n    Ok(refuse(&wrong))\n}}\n\n/// What signing in must be sent with.\nstatic LOGIN_RULES: [Rule; 3] = [\n    Rule {{\n        required: true,\n        ..Rule::new(\"email\", Kind::Email)\n    }},\n    Rule {{\n        required: true,\n        ..Rule::new(\"password\", Kind::Text)\n    }},\n    Rule {{\n        nullable: true,\n        most: 255,\n        ..Rule::new(\"device_name\", Kind::Text)\n    }},\n];\n\n/// Ends the token the request came with; other devices stay signed in.\npub async fn logout(request: Request) -> laravel::Result<Response> {{\n    end_token(&request).await?;\n    Ok(answer(204, &()))\n}}\n\n/// Answers with the user who calls.\npub async fn me(request: Request) -> laravel::Result<Response> {{\n    let user: Option<User> = request.user().await?;\n    let Some(user) = user else {{\n        return Ok(unauthenticated());\n    }};\n    Ok(data(200, &profile(&user)))\n}}\n\n/// Gives the user a token named for the device, and answers with both.\nasync fn signed_in(user: &User, passed: &Ordered, status: u16) -> laravel::Result<Response> {{\n    let mut device = text(given(passed, \"device_name\"));\n    if device.is_empty() {{\n        device = \"api\".to_string();\n    }}\n    let token = issue_token(user.id.cast_signed(), &device).await?;\n    Ok(data(status, &json!({{ \"token\": token, \"user\": profile(user) }})))\n}}\n\n/// The user as signing in answers with one.\nfn profile(user: &User) -> Value {{\n    json!({{\n        \"id\": user.id,\n        \"name\": user.name,\n        \"email\": user.email,\n{role}    }})\n}}\n",
        comment(
            &format!("Signs callers in and out of the {} API. A caller signs in with an email and a password, is given a token, and sends it as `Authorization: Bearer`. The tokens are Laravel Sanctum's, so the apps of every language read each other's.", api.version),
            "",
            "//! "
        ),
    );
    GenFile::new(format!("{}/signing.rs", api_dir(&api.version)), content)
}

/// The module of an API version's handlers.
fn version_module(app: &AppManifest, api: &ApiInfo, written: &[GenFile]) -> GenFile {
    let dir = format!("{}/", api_dir(&api.version));
    let mut modules: Vec<String> = written
        .iter()
        .filter_map(|f| f.path.strip_prefix(&dir))
        .map(|rest| rest.split('/').next().unwrap_or(rest).trim_end_matches(".rs").to_string())
        .collect();
    modules.sort_by(|a, b| version_cmp(a, b));
    modules.dedup();
    let mods: String = modules.iter().map(|m| format!("pub mod {m};\n")).collect();
    let _ = app;
    let content = format!("{HEADER}//! The {} API's handlers, by the table each answers for.\n\n{mods}", api.version);
    GenFile::new(format!("{dir}mod.rs"), content)
}

fn api_module(app: &AppManifest) -> GenFile {
    let mut versions: Vec<&str> = app.apis.iter().map(|a| a.version.as_str()).collect();
    versions.sort_by(|a, b| version_cmp(a, b));
    let mods: String = versions.iter().map(|v| format!("pub mod {v};\n")).collect();
    GenFile::new("src/http/handlers/api/mod.rs", format!("{HEADER}//! The handlers of the app's APIs, by version.\n\n{mods}"))
}

/// The kit's functions a handler module can bring in by name.
const KIT_FNS: &[&str] = &[
    "act_on_rows", "answer", "asked", "board", "boolean", "by_field", "by_id", "check", "children", "choices", "confirm_password", "data",
    "day_from", "doing", "done", "end_token", "export_rows", "failure", "file_link", "first_paint", "forbidden", "form", "given", "go_to",
    "import_rows", "integer", "issue_token", "keep_files", "key_or_nil", "link", "list_url", "loading", "may", "message", "missing",
    "move_card", "no_block", "no_views", "on", "one", "one_for", "over_time", "page_answer", "page_asked", "paginate", "password_matches",
    "path_key", "path_param", "pick", "progress", "range", "read_table", "record_link", "refuse", "refused", "route_link", "rows_of",
    "runs_for", "searched", "send_back", "sent", "shown_moment", "sorted", "stamp", "stat", "target", "text", "token_user",
    "unauthenticated",
];

/// The handler of an endpoint an action serves: its name, or, when that is
/// a function the kit brings into the module, its name with `_endpoint`.
fn endpoint_fn(name: &str) -> String {
    let func = snake(name);
    if KIT_FNS.contains(&func.as_str()) || super::rust_steps::is_reserved(&func) {
        format!("{func}_endpoint")
    } else {
        func
    }
}

// ---------------------------------------------------------------- routes

/// The handler of a route, and the name Laravel PHP gives it; nothing for
/// a route not served yet (the endpoints served by an action).
fn served(app: &AppManifest, api: &ApiInfo, route: &Route) -> Option<(String, String)> {
    let v = &api.version;
    if route.controller == app::AUTH_CONTROLLER {
        let func = match route.operation.as_str() {
            "register" if api.register => "register",
            "login" => "login",
            "logout" => "logout",
            "me" => "me",
            _ => return None,
        };
        return Some((format!("{v}::signing::{func}"), format!("highlevel.api.{v}.auth.{func}")));
    }
    // An endpoint an action serves: the handler named by it, as PHP names its route.
    if route.action.is_some() {
        let c = app.controllers.iter().find(|c| c.api == *v && c.name == route.controller)?;
        let e = c.endpoints.iter().find(|e| e.name == route.operation)?;
        app.action(&e.action)?;
        return Some((
            format!("{v}::{}::{}", handler_module(&route.entity), endpoint_fn(&route.operation)),
            format!("highlevel.api.{v}.{}.{}", table_name(&route.entity), route.operation),
        ));
    }
    let (func, named) = match route.operation.as_str() {
        "list" => ("index", "index"),
        "show" => ("show", "show"),
        "create" => ("store", "store"),
        "update" => ("update", "update"),
        "delete" => ("destroy", "destroy"),
        _ => return None,
    };
    app.controllers.iter().find(|c| c.api == *v && c.name == route.controller)?;
    Some((format!("{v}::{}::{func}", handler_module(&route.entity)), format!("highlevel.api.{v}.{}.{named}", table_name(&route.entity))))
}

/// A route's path within its version, its record named `{record}`.
fn route_path(route: &Route, version: &str) -> String {
    route.path.trim_start_matches(&format!("/api/{version}")).replace("{id}", "{record}")
}

fn routes(app: &AppManifest) -> GenFile {
    let mut body = String::new();
    let mut throttles = false;
    let mut tokens = false;
    for api in &app.apis {
        let v = &api.version;
        let mut open = String::new();
        let mut signed = String::new();
        let mut throttled = String::new();
        for route in app.routes.iter().filter(|r| &r.api == v) {
            let Some((handler, _)) = served(app, api, route) else { continue };
            let line = format!("route.{}({}, {handler});\n", route.method.to_lowercase(), lit(&route_path(route, v)));
            if route.auth == "token" {
                signed.push_str(&format!("            {line}"));
            } else if route.middleware.iter().any(|m| m == app::THROTTLE) {
                throttled.push_str(&format!("            {line}"));
            } else {
                open.push_str(&format!("        {line}"));
            }
        }
        let mut group = String::new();
        if !throttled.is_empty() {
            throttles = true;
            group.push_str(&format!(
                "        // Taking a password: more than 6 tries a minute from one address is refused, with 429.\n        route.middleware(Throttle {{ max: 6, seconds: 60 }}).group(|route| {{\n{throttled}        }});\n"
            ));
        }
        group.push_str(&open);
        if !signed.is_empty() {
            tokens = true;
            group.push_str(&format!(
                "        // A token is needed: without one, the answer is 401.\n        route.middleware(Authenticate::via::<Tokens>()).group(|route| {{\n{signed}        }});\n"
            ));
        }
        body.push_str(&format!(
            "    // A form with files is read in the order it was sent, as PHP reads it.\n    route.prefix(\"/{v}\").middleware(KeepForm).group(|route| {{\n{group}    }});\n"
        ));
    }
    let mut outside: Vec<(&str, &BTreeSet<String>)> = Vec::new();
    let auth = set(["Authenticate"]);
    if tokens {
        outside.push(("laravel::auth", &auth));
    }
    let routing = set(["Router"]);
    outside.push(("laravel::routing", &routing));
    let mut bridges = BTreeSet::new();
    if !app.apis.is_empty() {
        bridges.insert("KeepForm".to_string());
    }
    if throttles {
        bridges.insert("Throttle".to_string());
    }
    if tokens {
        bridges.insert("Tokens".to_string());
    }
    let versions: BTreeSet<String> = app.apis.iter().map(|a| a.version.clone()).collect();
    let imports = uses(&outside, &[("crate::highlevel", &bridges), ("crate::http::handlers::api", &versions)]);
    let content = format!(
        "{HEADER}//! The routes of the app's APIs, as its entries describe them.\n\n{imports}\n{}pub fn api(route: &mut Router) {{\n{body}}}\n",
        comment("The routes of the app's APIs, under `/api`, as the kit's `api` routes are. Each has the name Laravel PHP gives it in `crate::highlevel::named`.", "", "/// "),
    );
    GenFile::new("src/routes/highlevel.rs", content)
}

/// The app's routes by the names Laravel PHP gives them.
fn named(app: &AppManifest) -> GenFile {
    let mut rows: Vec<(String, String)> = Vec::new();
    for api in &app.apis {
        for route in app.routes.iter().filter(|r| r.api == api.version) {
            let Some((_, name)) = served(app, api, route) else { continue };
            rows.push((name, route.path.replace("{id}", "{record}")));
        }
    }
    // The routes of the app's pages, as PHP names them.
    rows.extend(super::rust_pages::named_routes(app));
    // The bell's, where the app has one: its count links to them.
    rows.extend(super::rust_front::bell_named(app));
    // One route is hugged by the brackets, as rustfmt writes a lone struct.
    let indent = if rows.len() == 1 { "" } else { "    " };
    let items: Vec<String> = rows
        .iter()
        .map(|(name, path)| format!("Named {{\n{indent}    name: {},\n{indent}    path: {},\n{indent}}}", lit(name), lit(path)))
        .collect();
    let table = format!("&{}", array(&items, 0, 0, ";"));
    let content = format!(
        "{HEADER}//! The app's routes by the names Laravel PHP gives them, for [`route`](super::route).\n\nuse super::routes::Named;\n\n/// Each named route of the app, and the path it answers.\npub static NAMED: &[Named] = {table};\n"
    );
    GenFile::new("src/highlevel/named.rs", content)
}

/// What the app's entries add to the kit's application.
fn boot(app: &AppManifest) -> GenFile {
    let named = app.named_connections();
    let mut connects = String::new();
    for (name, driver) in &named {
        connects.push_str(&format!("            connect(config, env, {}, {});\n", lit(name), lit(driver)));
    }
    let mut routing = String::new();
    if !app.apis.is_empty() {
        routing.push_str("            routing.api(crate::routes::highlevel::api);\n");
    }
    // The models that hold files: their files are served on a signed link, and forgotten once replaced or deleted.
    let holders: BTreeSet<String> = app.entities.iter().filter(|e| e.fields.iter().any(FieldInfo::is_file)).map(|e| e.name.clone()).collect();
    let mut events = String::new();
    if !holders.is_empty() {
        routing.push_str("            // A record's file, through a link that is signed and works for an hour.\n            routing.routes(super::files::routes);\n");
        let listeners: String = holders
            .iter()
            .map(|m| format!("            events.listen(forget_replaced::<{m}>);\n            events.listen(forget_held::<{m}>);\n"))
            .collect();
        events = format!(
            "        .with_events(|events, _| {{\n            // A record's files are forgotten once they are replaced, or the record is deleted.\n{listeners}        }})\n"
        );
    }
    let routes = if routing.is_empty() { String::new() } else { format!("        .with_routing(|routing, _| {{\n{routing}        }})\n") };
    let connect_fn = if named.is_empty() {
        ""
    } else {
        "\n/// A named connection on the database its setting `DB_{NAME}_URL` gives, unless the app's config has it already;\n/// outside tests, a SQLite connection given none is the file `database/{name}.sqlite`. While the app runs its tests, a\n/// named connection given no database of its own is the test database.\nfn connect(config: &mut Config, env: &Env, name: &str, driver: &str) {\n    if config.database.connections.contains_key(name) {\n        return;\n    }\n    let setting = format!(\"DB_{}_URL\", name.to_uppercase());\n    let url = match env.get::<String>(&setting).filter(|url| !url.is_empty()) {\n        Some(url) => url,\n        None if driver == \"sqlite\" && config.app.env != Environment::Testing => {\n            format!(\"sqlite://database/{name}.sqlite?mode=rwc\")\n        }\n        None => return,\n    };\n    config.database.add_connection(name, ConnectionConfig::new(url));\n}\n"
    };
    let mut outside: Vec<(&str, BTreeSet<String>)> = vec![("laravel::foundation", set(["ApplicationBuilder"]))];
    if !named.is_empty() {
        outside.push(("laravel::config", set(["Config", "Env"])));
        outside.push(("laravel::config::app", set(["Environment"])));
        outside.push(("laravel::config::database", set(["ConnectionConfig"])));
    }
    let outside: Vec<(&str, &BTreeSet<String>)> = outside.iter().map(|(p, s)| (*p, s)).collect();
    let forget = if holders.is_empty() { BTreeSet::new() } else { set(["forget_held", "forget_replaced"]) };
    let imports = uses(
        &outside,
        &[
            ("crate::models", &holders),
            ("super::files", &forget),
            ("super::notices", &set(["keep_site"])),
            ("super::web", &set(["ErrorPages", "MethodNotAllowed", "answer_errors"])),
        ],
    );
    let content = format!(
        "{HEADER}{}\n{imports}\n{}pub fn with_highlevel(builder: ApplicationBuilder) -> ApplicationBuilder {{\n    builder\n        .with_config(|config, env| {{\n            // The app's address as `APP_URL` gives it, which its emails print as it is.\n            keep_site(config, env);\n{connects}            for connection in config.database.connections.values_mut() {{\n                connection.time_precision = 0;\n            }}\n        }})\n{events}        .with_errors(|errors, config| answer_errors(errors, config.app.debug))\n{routes}        .with_middleware(|middleware, _| {{\n            middleware.append(MethodNotAllowed);\n            // An error the app answers in JSON is Laravel's error page to a browser.\n            middleware.append(ErrorPages);\n        }})\n}}\n{connect_fn}",
        comment("What the app's entries add to the starter kit's application. The kit's `configure()` passes its builder through `with_highlevel`.", "", "//! "),
        comment("The kit's application with what the entries add: the named connections, every connection keeping moments to the second as the app does in every language, the routes of the APIs, and the answers Laravel PHP gives to what goes wrong, a method a route does not take among them, and its error page to a browser.", "", "/// "),
    );
    GenFile::new("src/highlevel/boot.rs", content)
}

// ---------------------------------------------------------------- the app

/// The app's own Rust: its models, policies, resources, handlers, signing
/// in, routes, named routes and what it adds to the kit's application.
pub(super) fn generate(app: &AppManifest) -> Vec<GenFile> {
    let mut out = Vec::new();
    for e in &app.entities {
        out.push(model(app, e).of("models", &e.name));
        out.push(model_own(e).of("models", &e.name));
    }
    out.push(user_model(app));
    out.push(models_module(app));
    let written = policies(app);
    for p in &written {
        let file = policy(app, p);
        out.push(if app.policies.iter().any(|q| q.name == p.name) { file.of("policies", &p.name) } else { file });
    }
    out.push(policies_module(app, &written));
    for r in &app.resources {
        out.push(resource(app, r).of("resources", &r.name));
    }
    for api in &app.apis {
        if let Some(file) = resources_module(app, &api.version) {
            out.push(file);
        }
    }
    for c in &app.controllers {
        if let Some(file) = controller(app, c) {
            out.push(file.of("controllers", &c.name));
        }
    }
    for api in app.apis.iter().filter(|a| a.auth == "token") {
        out.push(signing(app, api));
    }
    if !app.apis.is_empty() {
        let mut modules = Vec::new();
        for api in &app.apis {
            modules.push(version_module(app, api, &out));
        }
        out.extend(modules);
        out.push(api_module(app));
    }
    out.push(routes(app));
    out.push(named(app));
    out.push(boot(app));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_sorted_as_rustfmt_sorts_them() {
        let mut names = vec!["ab", "a_b", "aB", "A_B", "AB", "Ab", "self", "a1", "a10", "a2", "by_id", "Value", "json", "Database"];
        names.sort_by(|a, b| version_cmp(a, b));
        assert_eq!(names, ["self", "A_B", "AB", "Ab", "Database", "Value", "a_b", "a1", "a2", "a10", "aB", "ab", "by_id", "json"]);
        let mut modules = vec!["orders", "order_items", "customers"];
        modules.sort_by(|a, b| version_cmp(a, b));
        assert_eq!(modules, ["customers", "order_items", "orders"]);
    }

    #[test]
    fn a_long_import_is_packed_as_rustfmt_packs_it() {
        let names: BTreeSet<String> = (0..30).map(|i| format!("name_{i:02}")).collect();
        let text = use_line("crate::highlevel", &names);
        assert!(text.starts_with("use crate::highlevel::{\n    name_00, name_01,"), "{text}");
        assert!(text.lines().all(|l| l.len() <= WIDTH), "{text}");
        assert!(text.ends_with(",\n};\n"), "{text}");
        // The last line's trailing comma may reach the width, as rustfmt lets it.
        let models: BTreeSet<String> = ["Bookable", "Booking", "Comment", "Coupon", "Flag", "Membership", "Order", "Plan", "Review", "Subscription", "Team", "Ticket", "User", "Wallet"].iter().map(|s| s.to_string()).collect();
        let text = use_line("app::models", &models);
        assert_eq!(text, "use app::models::{\n    Bookable, Booking, Comment, Coupon, Flag, Membership, Order, Plan, Review, Subscription, Team, Ticket, User, Wallet,\n};\n");
        assert_eq!(use_line("serde_json", &set(["json", "Value"])), "use serde_json::{Value, json};\n");
        let mut paths = vec!["laravel::config::{}", "crate::models::{}", "super::has_role", "crate::policies", "laravel::config::app::Environment", "self::x"];
        paths.sort_by(|a, b| path_cmp(a, b));
        assert_eq!(paths, ["self::x", "super::has_role", "crate::models::{}", "crate::policies", "laravel::config::app::Environment", "laravel::config::{}"]);
    }

    #[test]
    fn a_call_too_wide_takes_a_line_an_argument() {
        let args: Vec<String> = ["query", "\"order_id\"", "keys", "|child| child.order_id_of_a_rather_long_name.unwrap_or_default()"].iter().map(|s| s.to_string()).collect();
        let text = call("let items_of = ", "children", &args, ".await?;", 4);
        assert_eq!(text, "    let items_of = children(\n        query,\n        \"order_id\",\n        keys,\n        |child| child.order_id_of_a_rather_long_name.unwrap_or_default(),\n    )\n    .await?;\n");
        assert_eq!(call("let x = ", "f", &["a".into()], ";", 4), "    let x = f(a);\n");
        // A value set whose call fits on the next line goes there, as rustfmt puts it.
        let args: Vec<String> = ["text(&args[\"variant\"])", "text(&args[\"email\"])", "text(&args[\"reference\"])"].iter().map(|s| s.to_string()).collect();
        assert_eq!(
            call("let returned_from_the_checkout = ", "lemon_checkout", &args, ".await?;", 12),
            "            let returned_from_the_checkout =\n                lemon_checkout(text(&args[\"variant\"]), text(&args[\"email\"]), text(&args[\"reference\"])).await?;\n"
        );
    }

    #[test]
    fn a_reserved_column_is_given_a_field_of_its_own() {
        assert_eq!(field_name("type"), "type_value");
        assert_eq!(field_name("query"), "query_value");
        assert_eq!(field_name("total"), "total");
    }
}
