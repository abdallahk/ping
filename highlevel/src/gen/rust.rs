//! The Rust emitter: the app on the shadcn starter kit's `rust-react`, on
//! Laravel for Rust (`laravel-rust` 0.2). Written as the Go emitter is, from
//! the same manifest, so a database migrated in one language is known in the
//! others and the app answers alike in each.
//!
//! So far: the migrations. Each batch of the app's schema is one migration
//! per database connection, under the name Laravel PHP records it by, on the
//! port's schema builder.

use super::GenFile;
use crate::app::AppManifest;
use crate::schema::{self, Change, Column, Table};

/// A string as a Rust literal.
pub(super) fn lit(text: &str) -> String {
    format!("{text:?}")
}

// ---------------------------------------------------------------- migrations

/// A value as a row is given it: typed, so every database binds it.
fn value_rs(v: &schema::Value) -> String {
    match v {
        schema::Value::Num(n) => n.clone(),
        schema::Value::Str(s) => lit(s),
        schema::Value::Bool(b) => b.to_string(),
    }
}

/// A column's default as Laravel PHP writes it into the table: quoted, a
/// yes or no as `'1'` or `'0'`, so the tables are the same in every language.
fn default_rs(v: &schema::Value) -> String {
    match v {
        schema::Value::Num(n) => lit(n),
        schema::Value::Str(s) => lit(s),
        schema::Value::Bool(b) => lit(if *b { "1" } else { "0" }),
    }
}

/// A column as the schema builder adds it, the same column Laravel PHP makes:
/// moments to the second, as PHP keeps them, whatever the connection's precision.
fn column(c: &Column) -> String {
    let name = lit(&c.name);
    let mut s = match c.kind.as_str() {
        "integer" => format!("table.integer({name})"),
        "decimal" => format!("table.decimal({name}, 12, 4)"),
        "money" => format!("table.decimal({name}, 12, 2)"),
        "longtext" | "richtext" => format!("table.text({name})"),
        "tags" | "keyvalue" => format!("table.json({name})"),
        "boolean" => format!("table.boolean({name})"),
        "date" => format!("table.date({name})"),
        "datetime" => format!("table.date_time({name}).precision(0)"),
        k if k.starts_with("fk:") => format!("table.foreign_id({name})"),
        // The other table is on another connection: keep the id, index it, no constraint.
        k if k.starts_with("ref:") => format!("table.big_integer({name}).unsigned().index()"),
        _ => format!("table.string({name})"),
    };
    if c.nullable {
        s.push_str(".nullable()");
    }
    if c.unique {
        s.push_str(".unique()");
    }
    if c.index {
        s.push_str(".index()");
    }
    if let Some(v) = &c.default {
        s.push_str(&format!(".default({})", default_rs(v)));
    }
    s
}

/// The column alone, as `.change()` redefines it: no index, and a key as the
/// integer it is.
fn column_base(c: &Column) -> String {
    let bare = Column { kind: if c.kind.contains(':') { "id".to_string() } else { c.kind.clone() }, unique: false, index: false, ..c.clone() };
    let text = column(&bare);
    if bare.kind == "id" {
        text.replacen("table.string(", "table.big_integer(", 1).replacen(')', ").unsigned()", 1)
    } else {
        text
    }
}

fn index_name(table: &str, column: &str, kind: &str) -> String {
    lit(&format!("{table}_{column}_{kind}"))
}

/// One statement of the schema builder, run on the migration's transaction.
fn statement(call: &str) -> String {
    format!("    tx.schema().{call}.await?;\n")
}

fn alter(table: &str, lines: &[String]) -> String {
    let body: String = lines.iter().map(|l| format!("            {l};\n")).collect();
    format!("    tx.schema()\n        .alter({}, |table| {{\n{body}        }})\n        .await?;\n", lit(table))
}

fn foreign(c: &Column) -> Option<String> {
    c.references().map(|on| format!("table.foreign([{}]).references({}, [\"id\"])", lit(&c.name), lit(on)))
}

fn create_table(t: &Table) -> String {
    let mut body = String::from("            table.id();\n");
    for c in &t.columns {
        body.push_str(&format!("            {};\n", column(c)));
    }
    // A foreign key is made with its table: SQLite cannot add one later.
    for c in &t.columns {
        if let Some(fk) = foreign(c) {
            body.push_str(&format!("            {fk};\n"));
        }
    }
    body.push_str("            table.timestamps().precision(0);\n");
    format!("    tx.schema()\n        .create({}, |table| {{\n{body}        }})\n        .await?;\n", lit(&t.name))
}

fn rename_column(table: &str, c: &Column, to: &str) -> Vec<String> {
    let mut steps = Vec::new();
    if c.references().is_some() {
        steps.push(alter(table, &[format!("table.drop_foreign({})", index_name(table, &c.name, "foreign"))]));
    }
    steps.push(alter(table, &[format!("table.rename_column({}, {})", lit(&c.name), lit(to))]));
    let mut indexes = Vec::new();
    if c.unique {
        indexes.push(format!("table.rename_index({}, {})", index_name(table, &c.name, "unique"), index_name(table, to, "unique")));
    }
    if c.index || c.kind.starts_with("ref:") {
        indexes.push(format!("table.rename_index({}, {})", index_name(table, &c.name, "index"), index_name(table, to, "index")));
    }
    if !indexes.is_empty() {
        steps.push(alter(table, &indexes));
    }
    let renamed = Column { name: to.to_string(), ..c.clone() };
    if let Some(fk) = foreign(&renamed) {
        steps.push(alter(table, &[fk]));
    }
    steps
}

fn rename_table(t: &Table, to: &str) -> Vec<String> {
    let mut steps = Vec::new();
    let drops: Vec<String> = t.columns.iter().filter(|c| c.references().is_some()).map(|c| format!("table.drop_foreign({})", index_name(&t.name, &c.name, "foreign"))).collect();
    if !drops.is_empty() {
        steps.push(alter(&t.name, &drops));
    }
    steps.push(statement(&format!("rename({}, {})", lit(&t.name), lit(to))));
    let mut indexes = Vec::new();
    for c in &t.columns {
        if c.unique {
            indexes.push(format!("table.rename_index({}, {})", index_name(&t.name, &c.name, "unique"), index_name(to, &c.name, "unique")));
        }
        if c.index || c.kind.starts_with("ref:") {
            indexes.push(format!("table.rename_index({}, {})", index_name(&t.name, &c.name, "index"), index_name(to, &c.name, "index")));
        }
    }
    if !indexes.is_empty() {
        steps.push(alter(to, &indexes));
    }
    let fks: Vec<String> = t.columns.iter().filter_map(foreign).collect();
    if !fks.is_empty() {
        steps.push(alter(to, &fks));
    }
    steps
}

fn change_column(table: &str, from: &Column, to: &Column) -> Vec<String> {
    let name = lit(&to.name);
    let mut steps = Vec::new();
    // A column that may no longer be empty takes its default where it was.
    if from.nullable && !to.nullable {
        if let Some(v) = &to.default {
            steps.push(format!(
                "    db::table({})\n        .filter(col({name}).is_null())\n        .update(values! {{ {name}: {} }})\n        .await?;\n",
                lit(table),
                value_rs(v)
            ));
        }
    }
    let mut before = Vec::new();
    if from.unique && !to.unique {
        before.push(format!("table.drop_unique({})", index_name(table, &to.name, "unique")));
    }
    if from.index && !to.index {
        before.push(format!("table.drop_index({})", index_name(table, &to.name, "index")));
    }
    if !before.is_empty() {
        steps.push(alter(table, &before));
    }
    if column_base(from) != column_base(to) {
        steps.push(alter(table, &[format!("{}.change()", column_base(to))]));
    }
    let mut after = Vec::new();
    if !from.unique && to.unique {
        after.push(format!("table.unique([{name}])"));
    }
    if !from.index && to.index {
        after.push(format!("table.index([{name}])"));
    }
    if !after.is_empty() {
        steps.push(alter(table, &after));
    }
    steps
}

/// The name a batch's migration runs under: the one Laravel PHP records, so
/// a database migrated in one language is known in the others. The port
/// records a migration by its file's name.
fn migration_name(batch: u32, connection: &Option<String>) -> String {
    let suffix = connection.as_ref().map(|c| format!("_{c}")).unwrap_or_default();
    format!("2026_01_01_{batch:06}_highlevel_batch_{batch}{suffix}")
}

/// The migrations of one batch: one per database connection, as in PHP.
pub fn migrations(changes: &[Change], batch: u32) -> Vec<GenFile> {
    let mut connections: Vec<Option<String>> = Vec::new();
    for change in changes {
        let connection = change.connection().map(str::to_string);
        if !connections.contains(&connection) {
            connections.push(connection);
        }
    }
    connections.sort();
    connections
        .iter()
        .map(|connection| {
            let own: Vec<&Change> = changes.iter().filter(|c| c.connection() == connection.as_deref()).collect();
            migration(&own, batch, connection)
        })
        .collect()
}

fn migration(changes: &[&Change], batch: u32, connection: &Option<String>) -> GenFile {
    let mut up: Vec<String> = Vec::new();
    let mut keys: Vec<String> = Vec::new();
    // Tables are made first, those another points to before it.
    let mut creates: Vec<&Table> = changes.iter().filter_map(|c| if let Change::CreateTable { table } = c { Some(table) } else { None }).collect();
    let mut ordered: Vec<&Table> = Vec::new();
    while !creates.is_empty() {
        let ready = creates
            .iter()
            .position(|t| t.columns.iter().filter_map(|c| c.references()).all(|on| on == t.name || !creates.iter().any(|other| other.name == on)))
            .unwrap_or(0);
        ordered.push(creates.remove(ready));
    }
    for t in ordered {
        up.push(create_table(t));
    }
    for change in changes.iter().copied() {
        match change {
            Change::AddUsersRole => up.push(
                "    if !tx.schema().has_column(\"users\", \"role\").await? {\n        tx.schema()\n            .alter(\"users\", |table| {\n                table.string(\"role\").nullable();\n            })\n            .await?;\n    }\n".to_string(),
            ),
            Change::RenameTable { table, to } => up.extend(rename_table(table, to)),
            Change::RenameColumn { table, column: c, to, .. } => up.extend(rename_column(table, c, to)),
            Change::ChangeColumn { table, from, to, .. } => up.extend(change_column(table, from, to)),
            Change::CreateTable { .. } => {}
            Change::AddColumn { table, column: c, .. } => {
                up.push(alter(table, &[column(c)]));
                if let Some(fk) = foreign(c) {
                    keys.push(alter(table, &[fk]));
                }
            }
            Change::DropColumn { table, column: c, .. } => {
                let mut lines = Vec::new();
                if c.references().is_some() {
                    lines.push(format!("table.drop_foreign({})", index_name(table, &c.name, "foreign")));
                }
                lines.push(format!("table.drop_column({})", lit(&c.name)));
                up.push(alter(table, &lines));
            }
            Change::DropTable { table: t } => up.push(statement(&format!("drop_if_exists({})", lit(&t.name)))),
        }
    }
    up.extend(keys);
    let body = up.join("\n");
    let uses_db = body.contains("db::table(");
    let name = migration_name(batch, connection);
    let content = match connection {
        // The port runs a migration on the default connection, in a
        // transaction of its own; a named connection's tables are made in
        // one of that connection's. While the app runs its tests, a named
        // connection given no database of its own is the test database
        // (`boot.rs`), so the batch runs on the migration's transaction.
        Some(c) => format!(
            "// Written by Highlevel from highlevel/state/migrations/{batch:06}.json.\n// Migrations are written once and never regenerated.\n\nuse laravel::db::{{self, AnyTransaction{}}};\n\n/// Batch {batch} of the app's schema. It runs on the `{c}` connection, in a\n/// transaction of its own; while the app runs its tests, on the test\n/// database, unless the connection is given one of its own.\npub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {{\n    if !crate::highlevel::has_connection({name}) {{\n        return batch(tx).await;\n    }}\n    let connection = db::connection({name})?;\n    connection.transaction(async |tx| batch(tx).await).await\n}}\n\nasync fn batch(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {{\n{body}\n    Ok(())\n}}\n",
            if uses_db { ", col, values" } else { "" },
            name = lit(c),
        ),
        None => format!(
            "// Written by Highlevel from highlevel/state/migrations/{batch:06}.json.\n// Migrations are written once and never regenerated.\n\n{}\n/// Batch {batch} of the app's schema.\npub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {{\n{body}\n    Ok(())\n}}\n",
            if uses_db { "use laravel::db::{self, AnyTransaction, col, values};\n" } else { "use laravel::db::AnyTransaction;\n" },
        ),
    };
    GenFile { path: format!("database/migrations/{name}.rs"), content, frozen: true, owned: false, from: None }
}

/// The tables Laravel's packages keep that the port has no migration of:
/// Sanctum's tokens, where an API signs callers in, and the notifications
/// kept for the bell. Each is made unless the app made it already in another
/// language, under the name PHP records it by.
pub fn framework_migrations(app: &AppManifest) -> Vec<GenFile> {
    let mut out = Vec::new();
    let made = |name: &str, table: &str, about: &str, body: &str| GenFile {
        path: format!("database/migrations/{name}.rs"),
        content: format!(
            "// Written by Highlevel. Migrations are written once and never regenerated.\n\nuse laravel::db::AnyTransaction;\n\n/// {about}, unless the app made it\n/// already in another language.\npub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {{\n    if tx.schema().has_table({table}).await? {{\n        return Ok(());\n    }}\n    tx.schema()\n        .create({table}, |table| {{\n{body}        }})\n        .await\n}}\n",
            table = lit(table),
        ),
        frozen: true,
        owned: false,
        from: None,
    };
    if app.apis.iter().any(|a| a.auth == "token") {
        out.push(made(
            "0001_01_01_000003_create_personal_access_tokens_table",
            "personal_access_tokens",
            "The table Laravel Sanctum keeps its tokens in",
            "            table.id();\n            table.morphs(\"tokenable\");\n            table.text(\"name\");\n            table.string(\"token\").length(64).unique();\n            table.text(\"abilities\").nullable();\n            table.timestamp(\"last_used_at\").precision(0).nullable();\n            table.timestamp(\"expires_at\").precision(0).nullable().index();\n            table.timestamps().precision(0);\n",
        ));
    }
    if app.stores_notifications() {
        out.push(made(
            "2026_01_01_000000_highlevel_notifications",
            "notifications",
            "The table Laravel keeps stored notifications in",
            "            table.uuid(\"id\").primary();\n            table.string(\"type\");\n            table.morphs(\"notifiable\");\n            table.text(\"data\");\n            table.timestamp(\"read_at\").precision(0).nullable();\n            table.timestamps().precision(0);\n",
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn col(name: &str, kind: &str) -> Column {
        Column { name: name.into(), kind: kind.into(), nullable: false, unique: false, default: None, index: false }
    }

    #[test]
    fn a_table_is_made_as_php_makes_it() {
        let table = Table { name: "orders".into(), columns: vec![Column { unique: true, ..col("number", "text") }, col("total", "money"), col("customer_id", "fk:customers"), Column { nullable: true, ..col("placed_at", "datetime") }], connection: None };
        let files = migrations(&[Change::CreateTable { table }], 1);
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].path, "database/migrations/2026_01_01_000001_highlevel_batch_1.rs");
        let text = &files[0].content;
        for line in [
            "use laravel::db::AnyTransaction;\n",
            "pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {\n",
            "        .create(\"orders\", |table| {\n            table.id();\n            table.string(\"number\").unique();\n            table.decimal(\"total\", 12, 2);\n            table.foreign_id(\"customer_id\");\n            table.date_time(\"placed_at\").precision(0).nullable();\n            table.foreign([\"customer_id\"]).references(\"customers\", [\"id\"]);\n            table.timestamps().precision(0);\n        })\n        .await?;\n",
        ] {
            assert!(text.contains(line), "{line}\n---\n{text}");
        }
    }

    #[test]
    fn a_column_that_may_no_longer_be_empty_takes_its_default() {
        let from = Column { nullable: true, ..col("status", "text") };
        let to = Column { default: Some(schema::Value::Str("draft".into())), ..col("status", "text") };
        let files = migrations(&[Change::ChangeColumn { table: "orders".into(), connection: None, from, to }], 2);
        let text = &files[0].content;
        assert!(text.contains("use laravel::db::{self, AnyTransaction, col, values};"), "{text}");
        assert!(text.contains("    db::table(\"orders\")\n        .filter(col(\"status\").is_null())\n        .update(values! { \"status\": \"draft\" })\n        .await?;\n"), "{text}");
        assert!(text.contains("table.string(\"status\").default(\"draft\").change();"), "{text}");
    }

    #[test]
    fn a_named_connection_has_a_migration_of_its_own() {
        let table = Table { name: "page_views".into(), columns: vec![col("path", "text"), col("user_id", "ref:users")], connection: Some("analytics".into()) };
        let changes = [Change::CreateTable { table }, Change::DropColumn { table: "orders".into(), connection: None, column: col("note", "text") }];
        let files = migrations(&changes, 3);
        let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, ["database/migrations/2026_01_01_000003_highlevel_batch_3.rs", "database/migrations/2026_01_01_000003_highlevel_batch_3_analytics.rs"]);
        let named = &files[1].content;
        assert!(named.contains("    if !crate::highlevel::has_connection(\"analytics\") {\n        return batch(tx).await;\n    }\n    let connection = db::connection(\"analytics\")?;\n    connection.transaction(async |tx| batch(tx).await).await\n}\n"), "{named}");
        assert!(named.contains("async fn batch(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {\n    tx.schema()\n        .create(\"page_views\", |table| {"), "{named}");
        assert!(named.contains("table.big_integer(\"user_id\").unsigned().index();"), "{named}");
        assert!(files[0].content.contains(".alter(\"orders\", |table| {\n            table.drop_column(\"note\");\n        })"), "{}", files[0].content);
    }
}
