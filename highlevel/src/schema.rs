//! The database schema implied by the spec, as language-neutral data, and
//! the difference between two versions of it.
//!
//! Highlevel has no migration engine of its own. It keeps the schema and each
//! batch of changes as JSON in `highlevel/`, and each language's emitter turns
//! a batch into a migration for that language's Laravel migrator to run.

use crate::ast::{FieldType, Literal, Spec};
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
}

impl Column {
    pub fn references(&self) -> Option<&str> {
        self.kind.strip_prefix("fk:")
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
pub enum Change {
    AddUsersRole,
    CreateTable { table: Table },
    AddColumn {
        table: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        connection: Option<String>,
        column: Column,
    },
    DropColumn {
        table: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        connection: Option<String>,
        column: Column,
    },
    DropTable { table: Table },
}

impl Change {
    /// A change that loses data and so needs explicit consent.
    pub fn destructive(&self) -> bool {
        matches!(self, Change::DropColumn { .. } | Change::DropTable { .. })
    }

    /// The named connection the change is made on; `None` is the default connection.
    pub fn connection(&self) -> Option<&str> {
        match self {
            Change::AddUsersRole => None,
            Change::CreateTable { table } | Change::DropTable { table } => table.connection.as_deref(),
            Change::AddColumn { connection, .. } | Change::DropColumn { connection, .. } => {
                connection.as_deref()
            }
        }
    }

    pub fn describe(&self) -> String {
        match self {
            Change::AddUsersRole => "add column users.role".into(),
            Change::CreateTable { table: t } => format!("create table {}{}", t.name, on(&t.connection)),
            Change::AddColumn { table, connection, column } => {
                format!("add column {table}.{}{}", column.name, on(connection))
            }
            Change::DropColumn { table, connection, column } => {
                format!("drop column {table}.{}{}", column.name, on(connection))
            }
            Change::DropTable { table: t } => format!("drop table {}{}", t.name, on(&t.connection)),
        }
    }
}

/// Rebuild the state by replaying every batch record in order.
/// The connection list is not in the records; it comes from the spec.
pub fn replay(batches: &[Batch]) -> State {
    let mut state = State::default();
    for batch in batches {
        state.batch = batch.batch;
        for change in &batch.changes {
            match change {
                Change::AddUsersRole => state.users_role = true,
                Change::CreateTable { table } => {
                    state.schema.tables.insert(table.name.clone(), table.clone());
                }
                Change::DropTable { table } => {
                    state.schema.tables.remove(&table.name);
                }
                Change::AddColumn { table, column, .. } => {
                    if let Some(t) = state.schema.tables.get_mut(table) {
                        t.columns.push(column.clone());
                    }
                }
                Change::DropColumn { table, column, .. } => {
                    if let Some(t) = state.schema.tables.get_mut(table) {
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

pub fn from_spec(spec: &Spec) -> Schema {
    let mut schema = Schema::default();
    for p in spec.primitives.iter().filter(|p| p.name == "db") {
        let name = p.connection.clone().unwrap_or_else(|| "default".to_string());
        schema.connections.insert(name, p.provider.clone());
    }
    for e in &spec.entities {
        let connection = e.connection.as_ref().map(|(c, _)| c.clone());
        let mut columns = Vec::new();
        for f in &e.fields {
            let Some(name) = f.column() else { continue };
            let kind = match &f.ty {
                FieldType::Scalar(s) => s.name().to_string(),
                FieldType::Enum(_) => "enum".to_string(),
                // A database can only enforce a key within one connection.
                FieldType::BelongsTo(target) if spec.connection_of(target) == connection.as_deref() => {
                    format!("fk:{}", table_name(target))
                }
                FieldType::BelongsTo(target) => format!("ref:{}", table_name(target)),
                FieldType::HasMany(_) | FieldType::Unknown(_) => continue,
            };
            let default = f.default.as_ref().map(|(lit, _)| match lit {
                Literal::Num(n) => Value::Num(n.clone()),
                Literal::Str(s) | Literal::Ident(s) => Value::Str(s.clone()),
                Literal::Bool(b) => Value::Bool(*b),
            });
            columns.push(Column { name, kind, nullable: f.optional, unique: f.unique, default });
        }
        let name = table_name(&e.name);
        schema.tables.insert(name.clone(), Table { name, connection, columns });
    }
    schema
}

/// Compare the applied schema with the one the spec now implies.
///
/// Returns the changes to make, or the reasons the change cannot be made safely.
pub fn diff(state: &State, new: &Schema, uses_roles: bool) -> Result<Vec<Change>, Vec<String>> {
    let old = &state.schema;
    let mut changes = Vec::new();
    let mut errors = Vec::new();

    if uses_roles && !state.users_role {
        changes.push(Change::AddUsersRole);
    }
    for (name, table) in &new.tables {
        if !old.tables.contains_key(name) {
            changes.push(Change::CreateTable { table: table.clone() });
        }
    }
    for (name, table) in &new.tables {
        let Some(before) = old.tables.get(name) else { continue };
        if before.connection != table.connection {
            errors.push(format!(
                "`{name}` moved to another database connection. Moving a table between \
                 connections is not supported in v0.1; create a new entity and migrate the data."
            ));
            continue;
        }
        for column in &table.columns {
            match before.columns.iter().find(|c| c.name == column.name) {
                None => {
                    if !column.nullable && column.default.is_none() {
                        errors.push(format!(
                            "new field `{name}.{}` is required but has no default, so existing \
                             rows would have no value. Mark it optional with `?` or give it a \
                             default.",
                            column.name
                        ));
                    } else {
                        changes.push(Change::AddColumn {
                            table: name.clone(),
                            connection: table.connection.clone(),
                            column: column.clone(),
                        });
                    }
                }
                Some(prev) => {
                    if prev.kind != column.kind
                        || prev.nullable != column.nullable
                        || prev.unique != column.unique
                    {
                        errors.push(format!(
                            "`{name}.{}` changed its type or rules. Changing an existing column \
                             is not supported in v0.1; add a new field and migrate the data.",
                            column.name
                        ));
                    }
                }
            }
        }
        for column in &before.columns {
            if !table.columns.iter().any(|c| c.name == column.name) {
                changes.push(Change::DropColumn {
                    table: name.clone(),
                    connection: table.connection.clone(),
                    column: column.clone(),
                });
            }
        }
    }
    for (name, table) in &old.tables {
        if !new.tables.contains_key(name) {
            changes.push(Change::DropTable { table: table.clone() });
        }
    }

    if errors.is_empty() {
        Ok(changes)
    } else {
        Err(errors)
    }
}
