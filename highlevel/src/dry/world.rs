//! The pretend database of a dry run: every model's records, held in memory.
//! It starts from sample records that look like what the fields would hold,
//! or from records that are given, and nothing in it outlives the run.

use super::values::{date_text, day_text, number_json, parse_date};
use crate::app::{Allow, AppManifest, EntityInfo, FieldInfo};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

pub type Row = Map<String, Value>;

/// The users every app has. They are not an entity of the app's own.
pub const USER: &str = "User";

const PEOPLE: [(&str, &str); 6] = [
    ("Ada Lovelace", "ada@example.com"),
    ("Grace Hopper", "grace@example.com"),
    ("Alan Turing", "alan@example.com"),
    ("Katherine Johnson", "katherine@example.com"),
    ("Edsger Dijkstra", "edsger@example.com"),
    ("Barbara Liskov", "barbara@example.com"),
];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct World {
    pub tables: BTreeMap<String, Vec<Row>>,
}

pub fn id_of(row: &Row) -> u64 {
    row.get("id").and_then(Value::as_u64).unwrap_or(0)
}

impl World {
    pub fn rows(&self, model: &str) -> &[Row] {
        self.tables.get(model).map(Vec::as_slice).unwrap_or_default()
    }

    pub fn get(&self, model: &str, id: u64) -> Option<&Row> {
        self.rows(model).iter().find(|row| id_of(row) == id)
    }

    pub fn get_mut(&mut self, model: &str, id: u64) -> Option<&mut Row> {
        self.tables.get_mut(model)?.iter_mut().find(|row| id_of(row) == id)
    }

    pub fn next_id(&self, model: &str) -> u64 {
        self.rows(model).iter().map(id_of).max().unwrap_or(0) + 1
    }

    pub fn insert(&mut self, model: &str, row: Row) {
        self.tables.entry(model.to_string()).or_default().push(row);
    }

    pub fn remove(&mut self, model: &str, id: u64) {
        if let Some(rows) = self.tables.get_mut(model) {
            rows.retain(|row| id_of(row) != id);
        }
    }

    pub fn to_json(&self) -> Value {
        Value::Object(self.tables.iter().map(|(model, rows)| (model.clone(), Value::Array(rows.iter().cloned().map(Value::Object).collect()))).collect())
    }
}

/// The roles the app's policies speak of, in the order they first appear.
pub fn roles(app: &AppManifest) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for allow in app.policies.iter().flat_map(|p| p.rules.values().flatten()) {
        if let Allow::Role { role } = allow {
            if !out.contains(role) {
                out.push(role.clone());
            }
        }
    }
    out
}

/// What a field starts as when nothing is said of it: its default, or for
/// tags and pairs, none of them.
pub fn unsaid(field: &FieldInfo) -> Option<Value> {
    field.default.clone().or_else(|| match field.kind.as_str() {
        "tags" => Some(json!([])),
        "keyvalue" => Some(json!({})),
        _ => None,
    })
}

/// A value that looks like what a field would hold. `n` is which record it is
/// for, from 0: the first three are the sample records, later ones are new.
pub fn sample_value(field: &FieldInfo, n: usize, now: i64) -> Value {
    sample_of(&field.name, &field.kind, &field.values, n, now)
}

/// The same, for anything with a name and a type: a parameter, an input.
pub fn sample_of(name: &str, kind: &str, values: &[String], n: usize, now: i64) -> Value {
    let pick = |list: &[&str]| json!(list[n % list.len()]);
    match kind {
        "belongs_to" => json!(n % 3 + 1),
        "enum" if values.is_empty() => Value::Null,
        "enum" => json!(values[n % values.len()]),
        "money" => number_json([120.0, 48.5, 1299.0, 75.0][n % 4]),
        "decimal" => number_json([4.5, 12.25, 0.8, 2.5][n % 4]),
        "integer" => json!([3, 12, 1, 2][n % 4]),
        "boolean" => json!(n.is_multiple_of(2)),
        "date" => json!(day_text(now - [2, 10, 40, 0][n % 4] * 86_400)),
        "datetime" => json!(date_text(now - [1, 9, 39, 0][n % 4] * 86_400)),
        "email" => json!(PEOPLE[n % PEOPLE.len()].1),
        "longtext" => pick(&["Leave at the side door.", "Gift wrapped, please.", "Call on arrival.", "No rush."]),
        "richtext" => pick(&[
            "<p>Leave at the <strong>side door</strong>.</p>",
            "<p>Gift wrapped, please.</p><ul><li>Red ribbon</li><li>No price tag</li></ul>",
            "<p>Call on arrival.</p>",
            "<p><em>No rush.</em></p>",
        ]),
        "tags" if values.is_empty() => json!([vec!["new", "priority"], vec!["repeat"], vec![], vec!["priority"]][n % 4]),
        "tags" => json!(values.iter().skip(n % values.len()).take(1 + n % 2).collect::<Vec<_>>()),
        "keyvalue" => [json!({"color": "Oak", "size": "Large"}), json!({"color": "Walnut"}), json!({}), json!({"size": "Small"})][n % 4].clone(),
        // A file is where it is kept: a folder of its own, under the name it was sent with.
        "file" | "image" => {
            let ext = if kind == "image" { "jpg" } else { "pdf" };
            json!(format!("{}/{}/{}-{}.{ext}", name.replace('_', "-"), n + 1, name.replace('_', "-"), 1001 + n))
        }
        _ if name.ends_with("name") => json!(PEOPLE[n % PEOPLE.len()].0),
        _ if ["number", "code", "sku", "ref", "slug"].iter().any(|end| name.ends_with(end)) => json!(format!("A-{}", 1001 + n)),
        _ => {
            let words = name.replace('_', " ");
            let mut letters = words.chars();
            let words = letters.next().map(|first| first.to_uppercase().collect::<String>() + letters.as_str()).unwrap_or_default();
            json!(format!("{words} {}", n + 1))
        }
    }
}

fn sample_rows(entity: &EntityInfo, now: i64) -> Vec<Row> {
    (0..3)
        .map(|n| {
            let mut row = Row::new();
            row.insert("id".into(), json!(n + 1));
            for field in entity.fields.iter().filter(|f| f.column.is_some()) {
                row.insert(field.name.clone(), sample_value(field, n, now));
            }
            let made = date_text(now - (3 - n as i64) * 86_400);
            row.insert("created_at".into(), json!(made));
            row.insert("updated_at".into(), json!(made));
            row
        })
        .collect()
}

/// Three records of every model, and a user for every role plus one with none.
pub fn sample(app: &AppManifest, now: i64) -> World {
    let mut world = World::default();
    let roles = roles(app);
    let users = (0..roles.len().max(2) + 1)
        .map(|n| {
            let mut row = Row::new();
            row.insert("id".into(), json!(n + 1));
            row.insert("name".into(), json!(PEOPLE[n % PEOPLE.len()].0));
            row.insert("email".into(), json!(PEOPLE[n % PEOPLE.len()].1));
            if !roles.is_empty() {
                row.insert("role".into(), roles.get(n).map(|r| json!(r)).unwrap_or(Value::Null));
            }
            row
        })
        .collect();
    world.tables.insert(USER.to_string(), users);
    for entity in &app.entities {
        world.tables.insert(entity.name.clone(), sample_rows(entity, now));
    }
    world
}

/// A value as a field stores it: a number for a number, an id for a relation,
/// a moment in the one way moments are written.
pub fn stored(field: &FieldInfo, value: &Value) -> Value {
    let number = |v: &Value| match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        Value::Bool(b) => Some(f64::from(u8::from(*b))),
        _ => None,
    };
    if value.is_null() {
        return Value::Null;
    }
    match field.kind.as_str() {
        "integer" | "belongs_to" => number(value).map(|n| json!(n.trunc() as i64)).unwrap_or_else(|| value.clone()),
        "decimal" | "money" => number(value).map(number_json).unwrap_or_else(|| value.clone()),
        "boolean" => match value {
            Value::String(s) => json!(!(s.is_empty() || s == "0" || s == "false")),
            Value::Number(n) => json!(n.as_f64() != Some(0.0)),
            other => other.clone(),
        },
        "date" => value.as_str().and_then(parse_date).map(|at| json!(day_text(at))).unwrap_or_else(|| value.clone()),
        "datetime" => value.as_str().and_then(parse_date).map(|at| json!(date_text(at))).unwrap_or_else(|| value.clone()),
        _ => value.clone(),
    }
}

/// Put the records that were given in place of the sample ones, model by model.
pub fn give(app: &AppManifest, world: &mut World, records: &Map<String, Value>, now: i64) -> Result<(), String> {
    for (model, rows) in records {
        let entity = app.entity(model);
        if entity.is_none() && model != USER {
            return Err(format!("the records name `{model}`, which is not a model of the app"));
        }
        let Value::Array(rows) = rows else { return Err(format!("the records of {model} are a list")) };
        let mut table: Vec<Row> = Vec::new();
        for given in rows {
            let Value::Object(given) = given else { return Err(format!("a record of {model} is an object of its fields")) };
            let mut row = Row::new();
            let id = given.get("id").and_then(Value::as_u64).unwrap_or_else(|| table.iter().map(id_of).max().unwrap_or(0) + 1);
            if table.iter().any(|other| id_of(other) == id) {
                return Err(format!("two records of {model} have the id {id}"));
            }
            row.insert("id".into(), json!(id));
            match entity {
                Some(entity) => {
                    for field in entity.fields.iter().filter(|f| f.column.is_some()) {
                        // A relation can be given by its field or by its column: `customer` or `customer_id`.
                        let value = given.get(&field.name).or_else(|| field.column.as_ref().and_then(|c| given.get(c)));
                        let value = match value {
                            Some(value) => stored(field, value),
                            // What was not said is its default; where there has to be something, something plausible.
                            None => match unsaid(field) {
                                Some(start) => start,
                                None if field.optional => Value::Null,
                                None => sample_value(field, table.len(), now),
                            },
                        };
                        row.insert(field.name.clone(), value);
                    }
                    if let Some(unknown) = given.keys().find(|key| {
                        !matches!(key.as_str(), "id" | "created_at" | "updated_at") && !entity.fields.iter().any(|f| f.name == **key || f.column.as_deref() == Some(key.as_str()))
                    }) {
                        return Err(format!("{model} has no field `{unknown}`"));
                    }
                    for stamp in ["created_at", "updated_at"] {
                        let at = given.get(stamp).and_then(Value::as_str).and_then(parse_date).unwrap_or(now);
                        row.insert(stamp.into(), json!(date_text(at)));
                    }
                }
                None => {
                    for (key, value) in given {
                        row.insert(key.clone(), value.clone());
                    }
                }
            }
            table.push(row);
        }
        world.tables.insert(model.clone(), table);
    }
    if !records.is_empty() {
        held_by_keys(app, world, records)?;
    }
    Ok(())
}

/// The records a database could hold together. A sample record that points
/// to one that is not there goes, and so do those that pointed to it; a
/// given record that does is refused, as a foreign key would refuse it.
/// Relations across connections have no key, and are left as they are.
fn held_by_keys(app: &AppManifest, world: &mut World, records: &Map<String, Value>) -> Result<(), String> {
    loop {
        let mut gone: Vec<(String, u64)> = Vec::new();
        for entity in &app.entities {
            for field in entity.fields.iter().filter(|f| f.kind == "belongs_to") {
                let Some(target) = field.target.as_deref() else { continue };
                let across = app.entity(target).is_some_and(|t| t.connection != entity.connection) || (target == USER && entity.connection != "default");
                if across {
                    continue;
                }
                for row in world.rows(&entity.name) {
                    let Some(points) = row.get(&field.name).and_then(Value::as_u64) else { continue };
                    if world.get(target, points).is_some() {
                        continue;
                    }
                    if records.contains_key(&entity.name) {
                        return Err(format!("{} #{} points to {target} #{points}, which is not among the records", entity.name, id_of(row)));
                    }
                    gone.push((entity.name.clone(), id_of(row)));
                }
            }
        }
        if gone.is_empty() {
            return Ok(());
        }
        for (model, id) in gone {
            world.remove(&model, id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(name: &str, kind: &str) -> FieldInfo {
        serde_json::from_value(json!({"name": name, "type": kind, "column": name, "optional": false, "unique": false})).unwrap()
    }

    #[test]
    fn sample_values_look_like_the_field() {
        let now = parse_date("2026-03-14 09:00:00").unwrap();
        assert_eq!(sample_value(&field("number", "text"), 0, now), json!("A-1001"));
        assert_eq!(sample_value(&field("number", "text"), 3, now), json!("A-1004"));
        assert_eq!(sample_value(&field("name", "text"), 1, now), json!("Grace Hopper"));
        assert_eq!(sample_value(&field("total", "money"), 1, now), json!(48.5));
        assert_eq!(sample_value(&field("seen_at", "datetime"), 0, now), json!("2026-03-13 09:00:00"));
        assert_eq!(sample_value(&field("due", "date"), 3, now), json!("2026-03-14"));
        assert_eq!(sample_value(&field("customer", "belongs_to"), 4, now), json!(2));
    }

    #[test]
    fn a_value_is_stored_as_its_field_stores_it() {
        assert_eq!(stored(&field("total", "money"), &json!("48.50")), json!(48.5));
        assert_eq!(stored(&field("quantity", "integer"), &json!("3")), json!(3));
        assert_eq!(stored(&field("done", "boolean"), &json!("0")), json!(false));
        assert_eq!(stored(&field("due", "date"), &json!("2026-03-14T10:00:00Z")), json!("2026-03-14"));
        assert_eq!(stored(&field("seen_at", "datetime"), &json!("2026-03-14")), json!("2026-03-14 00:00:00"));
        assert_eq!(stored(&field("note", "text"), &Value::Null), Value::Null);
    }
}
