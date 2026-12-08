//! The database schema implied by the models, as language-neutral data, and
//! the difference between two versions of it.
//!
//! Highlevel has no migration engine of its own. It keeps the schema and each
//! batch of changes as JSON in `highlevel/`, and each language's emitter turns
//! a batch into a migration for that language's Laravel migrator to run.

use crate::app::AppManifest;
use crate::names::table_name;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "t", content = "v")]
pub enum Value {
    Num(String),
    Str(String),
    Bool(bool),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Column {
    pub name: String,
    /// integer, decimal, money, text, longtext, boolean, date, datetime, email, enum,
    /// `fk:<table>` (a foreign key), or `ref:<table>` (a reference to a table on
    /// another connection, which the database cannot enforce).
    pub kind: String,
    pub nullable: bool,
    pub unique: bool,
    pub default: Option<Value>,
    /// Whether the column has an index of its own, because clients filter or
    /// sort by it. A unique column and a `ref:` column are indexed already.
    #[serde(default, skip_serializing_if = "is_false")]
    pub index: bool,
}

fn is_false(b: &bool) -> bool {
    !*b
}

impl Column {
    pub fn references(&self) -> Option<&str> {
        self.kind.strip_prefix("fk:")
    }

    /// The table a relation column points to, enforced by the database or not.
    fn target(&self) -> Option<&str> {
        self.kind.strip_prefix("fk:").or_else(|| self.kind.strip_prefix("ref:"))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Table {
    pub name: String,
    /// The named connection the table lives on; absent for the default connection.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connection: Option<String>,
    pub columns: Vec<Column>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Schema {
    /// Database connections by name, with their driver. `default` is the app's own.
    #[serde(default)]
    pub connections: BTreeMap<String, String>,
    pub tables: BTreeMap<String, Table>,
}

/// The schema as of the last `apply`. Stored in `highlevel/state/schema.json`.
///
/// The batch records are the source of truth: replaying them gives the same
/// tables, so this file can always be checked against them and rebuilt.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct State {
    #[serde(flatten)]
    pub schema: Schema,
    /// Number of migration batches written so far.
    pub batch: u32,
    /// Whether the `role` column on `users` has been added.
    pub users_role: bool,
}

/// One batch of changes. Stored in `highlevel/state/migrations/<number>.json`,
/// written once and never changed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Batch {
    pub batch: u32,
    pub changes: Vec<Change>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "change", rename_all = "snake_case")]
#[allow(clippy::enum_variant_names)]
pub enum Change {
    AddUsersRole,
    /// A table under a new name, with its rows. `table` is the table as it was.
    RenameTable { table: Table, to: String },
    /// A column under a new name, with its values. `column` is the column as it was.
    RenameColumn {
        table: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        connection: Option<String>,
        column: Column,
        to: String,
    },
    /// A value of an enum under a new name, in every row that holds it.
    /// `column` is the column's name once the batch's renames are made.
    RenameValue {
        table: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        connection: Option<String>,
        column: String,
        from: String,
        to: String,
    },
    CreateTable { table: Table },
    AddColumn {
        table: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        connection: Option<String>,
        column: Column,
    },
    /// The same column with another type, optionality, default, uniqueness or index.
    ChangeColumn {
        table: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        connection: Option<String>,
        from: Column,
        to: Column,
    },
    DropColumn {
        table: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        connection: Option<String>,
        column: Column,
    },
    DropTable { table: Table },
}

/// How much a type can hold, for telling a widening from a narrowing.
fn holds(kind: &str) -> (&'static str, u8) {
    match kind {
        "integer" => ("number", 0),
        "money" => ("number", 1),
        "decimal" => ("number", 2),
        "date" => ("date", 0),
        "datetime" => ("date", 1),
        "text" | "email" | "enum" => ("text", 0),
        "longtext" | "richtext" => ("text", 1),
        // An image is a file; a file's path can be kept as text.
        "image" => ("file", 0),
        "file" => ("file", 1),
        "boolean" => ("boolean", 0),
        _ => ("other", 0),
    }
}

/// Whether every value of `from` survives as a value of `to`.
fn widens(from: &str, to: &str) -> bool {
    let (a, b) = (holds(from), holds(to));
    if a.0 == b.0 {
        return b.1 >= a.1;
    }
    // Any number, date or flag can be written out as text.
    b.0 == "text" && a.0 != "other" && a.0 != "text"
}

impl Change {
    /// A change that loses data and so needs explicit consent.
    pub fn destructive(&self) -> bool {
        match self {
            Change::DropColumn { .. } | Change::DropTable { .. } => true,
            Change::ChangeColumn { from, to, .. } => !widens(&from.kind, &to.kind),
            _ => false,
        }
    }

    /// The named connection the change is made on; `None` is the default connection.
    pub fn connection(&self) -> Option<&str> {
        match self {
            Change::AddUsersRole => None,
            Change::CreateTable { table } | Change::DropTable { table } | Change::RenameTable { table, .. } => {
                table.connection.as_deref()
            }
            Change::AddColumn { connection, .. }
            | Change::DropColumn { connection, .. }
            | Change::RenameColumn { connection, .. }
            | Change::RenameValue { connection, .. }
            | Change::ChangeColumn { connection, .. } => connection.as_deref(),
        }
    }

    /// The table an existing model reads after the change, if the change
    /// is to one of the app's tables: a renamed table by its new name.
    pub fn table(&self) -> Option<&str> {
        match self {
            Change::AddUsersRole | Change::CreateTable { .. } | Change::DropTable { .. } => None,
            Change::RenameTable { to, .. } => Some(to),
            Change::AddColumn { table, .. }
            | Change::DropColumn { table, .. }
            | Change::RenameColumn { table, .. }
            | Change::RenameValue { table, .. }
            | Change::ChangeColumn { table, .. } => Some(table),
        }
    }

    pub fn describe(&self) -> String {
        match self {
            Change::AddUsersRole => "add column users.role".into(),
            Change::RenameTable { table: t, to } => {
                format!("rename table {} to {to}{}", t.name, on(&t.connection))
            }
            Change::RenameColumn { table, connection, column, to } => {
                format!("rename column {table}.{} to {to}{}", column.name, on(connection))
            }
            Change::RenameValue { table, connection, column, from, to } => {
                format!("rename value {table}.{column} {from} to {to}{}", on(connection))
            }
            Change::CreateTable { table: t } => format!("create table {}{}", t.name, on(&t.connection)),
            Change::AddColumn { table, connection, column } => {
                format!("add column {table}.{}{}", column.name, on(connection))
            }
            Change::ChangeColumn { table, connection, from, to } => {
                let mut what = Vec::new();
                if from.kind != to.kind {
                    what.push(format!("{} to {}", from.kind, to.kind));
                }
                if from.nullable != to.nullable {
                    what.push(if to.nullable { "now optional".into() } else { "now required".into() });
                }
                if from.unique != to.unique {
                    what.push(if to.unique { "now unique".into() } else { "no longer unique".into() });
                }
                if from.default != to.default {
                    what.push(match &to.default {
                        Some(Value::Num(v)) | Some(Value::Str(v)) => format!("default {v}"),
                        Some(Value::Bool(v)) => format!("default {v}"),
                        None => "no default".into(),
                    });
                }
                if from.index != to.index {
                    what.push(if to.index { "add index".into() } else { "drop index".into() });
                }
                format!("change column {table}.{}: {}{}", to.name, what.join(", "), on(connection))
            }
            Change::DropColumn { table, connection, column } => {
                format!("drop column {table}.{}{}", column.name, on(connection))
            }
            Change::DropTable { table: t } => format!("drop table {}{}", t.name, on(&t.connection)),
        }
    }
}

/// Give a table its new name, in the list and in every column that points to it.
fn rename_table(tables: &mut BTreeMap<String, Table>, from: &str, to: &str) {
    if let Some(mut table) = tables.remove(from) {
        table.name = to.to_string();
        tables.insert(to.to_string(), table);
    }
    for table in tables.values_mut() {
        for column in &mut table.columns {
            if column.target() == Some(from) {
                let prefix = column.kind.split(':').next().unwrap_or("fk").to_string();
                column.kind = format!("{prefix}:{to}");
            }
        }
    }
}

/// Rebuild the state by replaying every batch record in order.
/// The connection list is not in the records; it comes from the app entry.
pub fn replay(batches: &[Batch]) -> State {
    let mut state = State::default();
    for batch in batches {
        state.batch = batch.batch;
        for change in &batch.changes {
            let tables = &mut state.schema.tables;
            match change {
                Change::AddUsersRole => state.users_role = true,
                Change::RenameTable { table, to } => rename_table(tables, &table.name, to),
                Change::RenameColumn { table, column, to, .. } => {
                    if let Some(c) = tables.get_mut(table).and_then(|t| t.columns.iter_mut().find(|c| c.name == column.name)) {
                        c.name = to.clone();
                    }
                }
                // The schema keeps no values: the rows changed, the columns did not.
                Change::RenameValue { .. } => {}
                Change::CreateTable { table } => {
                    tables.insert(table.name.clone(), table.clone());
                }
                Change::DropTable { table } => {
                    tables.remove(&table.name);
                }
                Change::AddColumn { table, column, .. } => {
                    if let Some(t) = tables.get_mut(table) {
                        t.columns.push(column.clone());
                    }
                }
                Change::ChangeColumn { table, to, .. } => {
                    if let Some(c) = tables.get_mut(table).and_then(|t| t.columns.iter_mut().find(|c| c.name == to.name)) {
                        *c = to.clone();
                    }
                }
                Change::DropColumn { table, column, .. } => {
                    if let Some(t) = tables.get_mut(table) {
                        t.columns.retain(|c| c.name != column.name);
                    }
                }
            }
        }
    }
    state
}

/// Same tables with the same columns, whatever order the columns are listed in.
fn same_tables(a: &Schema, b: &Schema) -> bool {
    a.tables.len() == b.tables.len()
        && a.tables.iter().all(|(name, table)| {
            b.tables.get(name).is_some_and(|other| {
                table.connection == other.connection
                    && table.columns.len() == other.columns.len()
                    && table.columns.iter().all(|c| other.columns.contains(c))
            })
        })
}

/// Check the stored schema against the batch records. Returns what is wrong.
pub fn verify(state: &State, batches: &[Batch]) -> Result<(), String> {
    let replayed = replay(batches);
    if state.batch != batches.len() as u32 {
        return Err(format!(
            "schema.json records {} of changes, but there {} in state/migrations/",
            plural(state.batch as usize),
            match batches.len() {
                1 => "is 1 batch record".to_string(),
                n => format!("are {n} batch records"),
            }
        ));
    }
    if !same_tables(&state.schema, &replayed.schema) || state.users_role != replayed.users_role {
        return Err("the tables in schema.json do not match what the batch records add up to".into());
    }
    Ok(())
}

fn plural(n: usize) -> String {
    if n == 1 {
        "1 batch".to_string()
    } else {
        format!("{n} batches")
    }
}

fn on(connection: &Option<String>) -> String {
    connection.as_ref().map(|c| format!(" (connection {c})")).unwrap_or_default()
}

/// The schema the app manifest implies.
pub fn from_app(app: &AppManifest) -> Schema {
    let mut schema = Schema { connections: app.connections.clone(), ..Schema::default() };
    for e in &app.entities {
        let connection = e.named_connection().map(str::to_string);
        // Clients look rows up by the fields they may filter and sort by.
        let looked_up = |field: &str| {
            app.controllers
                .iter()
                .filter(|c| c.entity == e.name)
                .any(|c| c.filters.iter().chain(&c.sorts).any(|f| f == field))
        };
        let mut columns = Vec::new();
        for f in &e.fields {
            let Some(name) = f.column.clone() else { continue };
            let kind = match (f.kind.as_str(), f.target.as_deref()) {
                // A database can only enforce a key within one connection.
                ("belongs_to", Some(target)) if app.connection_of(target) == connection.as_deref() => {
                    format!("fk:{}", table_name(target))
                }
                ("belongs_to", Some(target)) => format!("ref:{}", table_name(target)),
                (kind, _) => kind.to_string(),
            };
            let default = f.default.as_ref().and_then(|value| match value {
                serde_json::Value::Number(n) => Some(Value::Num(n.to_string())),
                serde_json::Value::String(s) => Some(Value::Str(s.clone())),
                serde_json::Value::Bool(b) => Some(Value::Bool(*b)),
                _ => None,
            });
            let index = looked_up(&f.name) && !f.unique && !kind.starts_with("ref:");
            // Not every database takes a default for JSON, so tags and pairs may be
            // empty in the table; the model starts each record with its default.
            let nullable = f.optional || matches!(f.kind.as_str(), "tags" | "keyvalue");
            columns.push(Column { name, kind, nullable, unique: f.unique, default, index });
        }
        schema.tables.insert(e.table.clone(), Table { name: e.table.clone(), connection, columns });
    }
    schema
}

/// Tables and columns that were given a new name, so that the change is a
/// rename that keeps the data, not a drop and an add.
#[derive(Debug, Default)]
pub struct Renames {
    /// New table name to old.
    pub tables: BTreeMap<String, String>,
    /// New table name and new column name, to the old column name.
    pub columns: BTreeMap<(String, String), String>,
    /// New table name and new column name, to the values of an enum the
    /// rows may still hold under an old name: (old value, new value).
    pub values: BTreeMap<(String, String), Vec<(String, String)>>,
}

/// The renames the entries ask for with `was` and `values_was`, beside the
/// app as last applied (`applied`): a value is renamed in the rows only
/// while the field was applied with the old value and not yet with the new.
pub fn renames(app: &AppManifest, applied: &AppManifest) -> Renames {
    let mut renames = Renames::default();
    for e in &app.entities {
        if let Some(was) = &e.was {
            renames.tables.insert(e.table.clone(), table_name(was));
        }
        // The entity as applied: under its table's name, or the one it had.
        let before = applied
            .entities
            .iter()
            .find(|a| a.table == e.table)
            .or_else(|| e.was.as_ref().and_then(|was| applied.entities.iter().find(|a| a.table == table_name(was))));
        for f in &e.fields {
            let Some(column) = &f.column else { continue };
            let old = f.was.as_ref().map(|was| if f.kind == "belongs_to" { format!("{was}_id") } else { was.clone() });
            if let Some(old) = &old {
                renames.columns.insert((e.table.clone(), column.clone()), old.clone());
            }
            if f.values_was.is_empty() {
                continue;
            }
            let applied_field = before.and_then(|b| {
                b.fields.iter().find(|a| a.column.as_ref() == Some(column)).or_else(|| b.fields.iter().find(|a| a.column.is_some() && a.column == old))
            });
            let Some(applied_field) = applied_field else { continue };
            for (to, from) in &f.values_was {
                let pending = applied_field.values.contains(from) && !applied_field.values.contains(to);
                if pending && f.values.contains(to) && !f.values.contains(from) {
                    renames.values.entry((e.table.clone(), column.clone())).or_default().push((from.clone(), to.clone()));
                }
            }
        }
    }
    renames
}

/// A change to the schema that cannot be made safely, with the table and
/// column it is about, so that it can be shown on the entry that asks for it.
#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    pub why: Why,
    pub table: String,
    /// `None` when it is about the table as a whole.
    pub column: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Why {
    /// The table is on another connection than it was applied on.
    Moved,
    /// A new column that rows already there would have no value for.
    NewRequired,
    /// A relation column that points to another table.
    Retargeted,
    /// An optional column made required, with nothing for the rows without a value.
    NowRequired,
}

impl Problem {
    fn new(why: Why, table: &str, column: Option<&str>, message: String) -> Problem {
        Problem { why, table: table.to_string(), column: column.map(str::to_string), message }
    }
}

/// Compare the applied schema with the one the models now imply.
///
/// Returns the changes to make, or the reasons the change cannot be made safely.
pub fn diff(state: &State, new: &Schema, uses_roles: bool, renames: &Renames) -> Result<Vec<Change>, Vec<Problem>> {
    // The applied tables, renamed step by step until only real differences are left.
    let mut old = state.schema.tables.clone();
    let mut renamed = Vec::new();
    let mut created = Vec::new();
    let mut added = Vec::new();
    let mut changed = Vec::new();
    let mut dropped = Vec::new();
    let mut errors = Vec::new();

    if uses_roles && !state.users_role {
        renamed.push(Change::AddUsersRole);
    }
    // A rename is taken only when the old name is there and the new one is not:
    // once applied, a `was` that stays in the entry asks for nothing.
    for (to, from) in &renames.tables {
        if new.tables.contains_key(to) && !new.tables.contains_key(from) && !old.contains_key(to) {
            if let Some(table) = old.get(from).cloned() {
                renamed.push(Change::RenameTable { table, to: to.clone() });
                rename_table(&mut old, from, to);
            }
        }
    }
    for (name, table) in &new.tables {
        let Some(before) = old.get_mut(name) else {
            created.push(Change::CreateTable { table: table.clone() });
            continue;
        };
        if before.connection != table.connection {
            errors.push(Problem::new(Why::Moved, name, None, format!(
                "`{name}` moved to another database connection. Moving a table between \
                 connections is not supported; create a new model and move the data."
            )));
            continue;
        }
        for column in &table.columns {
            let Some(from) = renames.columns.get(&(name.clone(), column.name.clone())) else { continue };
            let free = !before.columns.iter().any(|c| c.name == column.name)
                && !table.columns.iter().any(|c| &c.name == from);
            if let Some(prev) = before.columns.iter_mut().find(|c| &c.name == from).filter(|_| free) {
                renamed.push(Change::RenameColumn {
                    table: name.clone(),
                    connection: table.connection.clone(),
                    column: prev.clone(),
                    to: column.name.clone(),
                });
                prev.name = column.name.clone();
            }
        }
        // The rows of a column there already take the new names of its values.
        for column in &table.columns {
            let Some(values) = renames.values.get(&(name.clone(), column.name.clone())) else { continue };
            if !before.columns.iter().any(|c| c.name == column.name) {
                continue;
            }
            for (from, to) in values {
                renamed.push(Change::RenameValue {
                    table: name.clone(),
                    connection: table.connection.clone(),
                    column: column.name.clone(),
                    from: from.clone(),
                    to: to.clone(),
                });
            }
        }
        for column in &table.columns {
            let Some(prev) = before.columns.iter().find(|c| c.name == column.name) else {
                if !column.nullable && column.default.is_none() {
                    errors.push(Problem::new(Why::NewRequired, name, Some(&column.name), format!(
                        "new field `{name}.{}` is required but has no default, so existing \
                         rows would have no value. Make it optional or give it a default.",
                        column.name
                    )));
                } else {
                    added.push(Change::AddColumn {
                        table: name.clone(),
                        connection: table.connection.clone(),
                        column: column.clone(),
                    });
                }
                continue;
            };
            if prev == column {
                continue;
            }
            if prev.kind != column.kind && (prev.target().is_some() || column.target().is_some()) {
                errors.push(Problem::new(Why::Retargeted, name, Some(&column.name), format!(
                    "`{name}.{}` changed what it relates to. A relation cannot be pointed \
                     somewhere else in place; add a new field and move the data.",
                    column.name
                )));
            } else if prev.nullable && !column.nullable && column.default.is_none() {
                errors.push(Problem::new(Why::NowRequired, name, Some(&column.name), format!(
                    "`{name}.{}` is now required but has no default, so existing rows \
                     without a value would be rejected. Give it a default.",
                    column.name
                )));
            } else {
                changed.push(Change::ChangeColumn {
                    table: name.clone(),
                    connection: table.connection.clone(),
                    from: prev.clone(),
                    to: column.clone(),
                });
            }
        }
        for column in &before.columns {
            if !table.columns.iter().any(|c| c.name == column.name) {
                dropped.push(Change::DropColumn {
                    table: name.clone(),
                    connection: table.connection.clone(),
                    column: column.clone(),
                });
            }
        }
    }
    for (name, table) in &old {
        if !new.tables.contains_key(name) {
            dropped.push(Change::DropTable { table: table.clone() });
        }
    }

    if errors.is_empty() {
        Ok(renamed.into_iter().chain(created).chain(added).chain(changed).chain(dropped).collect())
    } else {
        Err(errors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn column(name: &str, kind: &str) -> Column {
        Column { name: name.into(), kind: kind.into(), nullable: false, unique: false, default: None, index: false }
    }

    fn table(name: &str, columns: Vec<Column>) -> Table {
        Table { name: name.into(), connection: None, columns }
    }

    fn schema(tables: Vec<Table>) -> Schema {
        Schema { connections: BTreeMap::new(), tables: tables.into_iter().map(|t| (t.name.clone(), t)).collect() }
    }

    fn state(tables: Vec<Table>) -> State {
        State { schema: schema(tables), batch: 1, users_role: false }
    }

    /// The state after one more batch, worked out from the records alone.
    fn replayed(before: &State, changes: Vec<Change>) -> State {
        let first = before.schema.tables.values().map(|t| Change::CreateTable { table: t.clone() }).collect();
        replay(&[Batch { batch: 1, changes: first }, Batch { batch: 2, changes }])
    }

    #[test]
    fn a_rename_keeps_the_data_and_is_asked_for_once() {
        let before = state(vec![
            table("orders", vec![column("number", "text")]),
            table("order_items", vec![column("order_id", "fk:orders")]),
        ]);
        let after = schema(vec![
            table("purchases", vec![column("reference", "text")]),
            table("order_items", vec![column("purchase_id", "fk:purchases")]),
        ]);
        let mut renames = Renames::default();
        renames.tables.insert("purchases".into(), "orders".into());
        renames.columns.insert(("purchases".into(), "reference".into()), "number".into());
        renames.columns.insert(("order_items".into(), "purchase_id".into()), "order_id".into());

        let changes = diff(&before, &after, false, &renames).unwrap();
        let said: Vec<String> = changes.iter().map(Change::describe).collect();
        assert_eq!(
            said,
            [
                "rename table orders to purchases",
                "rename column order_items.order_id to purchase_id",
                "rename column purchases.number to reference",
            ]
        );
        assert!(changes.iter().all(|c| !c.destructive()));

        // Replaying the batch gives the new schema, so the hints now ask for nothing.
        let applied = replayed(&before, changes);
        assert_eq!(applied.schema.tables, after.tables);
        assert!(diff(&applied, &after, false, &renames).unwrap().is_empty());
        // Without the hints the same edit is refused, or would lose the data.
        let blunt = diff(&before, &after, false, &Renames::default());
        assert!(blunt.map(|changes| changes.iter().any(Change::destructive)).unwrap_or(true));
    }

    #[test]
    fn a_renamed_value_changes_the_rows_and_not_the_schema() {
        let before = state(vec![table("orders", vec![column("status", "enum")])]);
        let after = schema(vec![table("orders", vec![column("state", "enum")])]);
        let mut renames = Renames::default();
        renames.columns.insert(("orders".into(), "state".into()), "status".into());
        renames.values.insert(("orders".into(), "state".into()), vec![("paid".into(), "settled".into())]);

        // The rows are changed once the column has its new name.
        let changes = diff(&before, &after, false, &renames).unwrap();
        let said: Vec<String> = changes.iter().map(Change::describe).collect();
        assert_eq!(said, ["rename column orders.status to state", "rename value orders.state paid to settled"]);
        assert!(changes.iter().all(|c| !c.destructive()));
        // The record reads back as it was written, and replays to the same schema.
        let record = serde_json::to_string(&changes).unwrap();
        assert!(record.contains(r#"{"change":"rename_value","table":"orders","column":"state","from":"paid","to":"settled"}"#), "{record}");
        let read: Vec<Change> = serde_json::from_str(&record).unwrap();
        assert_eq!(replayed(&before, read).schema.tables, after.tables);
    }

    #[test]
    fn a_column_can_change_and_narrowing_needs_consent() {
        let before = state(vec![table("orders", vec![column("note", "text"), column("total", "decimal")])]);
        let mut note = column("note", "longtext");
        note.nullable = true;
        note.index = true;
        let after = schema(vec![table("orders", vec![note, column("total", "integer")])]);
        let changes = diff(&before, &after, false, &Renames::default()).unwrap();
        assert_eq!(changes[0].describe(), "change column orders.note: text to longtext, now optional, add index");
        assert!(!changes[0].destructive());
        assert_eq!(changes[1].describe(), "change column orders.total: decimal to integer");
        assert!(changes[1].destructive());
        assert_eq!(replayed(&before, changes).schema.tables, after.tables);

        // Required again is possible only with a value for the rows that have none.
        let mut optional = column("note", "text");
        optional.nullable = true;
        let before = state(vec![table("orders", vec![optional])]);
        let errors = diff(&before, &schema(vec![table("orders", vec![column("note", "text")])]), false, &Renames::default())
            .unwrap_err();
        assert!(errors[0].message.contains("now required but has no default"), "{errors:?}");
        assert_eq!((errors[0].table.as_str(), errors[0].column.as_deref()), ("orders", Some("note")));
        let mut with_default = column("note", "text");
        with_default.default = Some(Value::Str("none".into()));
        assert!(diff(&before, &schema(vec![table("orders", vec![with_default])]), false, &Renames::default()).is_ok());
    }
}
