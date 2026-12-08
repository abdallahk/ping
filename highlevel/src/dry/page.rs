//! `highlevel page data`: what each block of a page would read.
//!
//! A page's blocks are played as the generated controller plays them: the
//! page's own check, then for each block that reads records the policy, its
//! `where`, its range and what it computes, in the shapes `Blocks.php` gives.
//! They read a pretend database held in memory: about a hundred records of
//! every model, spread over the past year and most of them lately so that
//! charts have a shape, or the records given. Nothing is touched and no PHP
//! is run.

use super::steps::{Run, Vars};
use super::values::{civil, date_text, days_from_civil, number_json, parse_date, V};
use super::world::{self, id_of, sample_of, Row, World, USER};
use super::{caller_of, lets_in, object, person, sent_value, who_text};
use crate::app::{Allow, AppManifest, EntityInfo, FieldInfo};
use crate::logic::{self, Does};
use crate::pages::{self, PageInfo};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

use crate::pages::PAGE_RANGES;

mod ops;
pub use ops::{csv_line, table_op, Upload};

/// Records of every model in the pretend database of a page.
const SAMPLES: usize = 120;

const DAY: i64 = 86_400;

/// What to read, and how.
#[derive(Debug, Default)]
pub struct PageScenario {
    /// `Overview`, `Order.list`, `Order.record`.
    pub page: String,
    /// The record of a record's page (default: the first).
    pub record: Option<u64>,
    /// The range the page is set to (default: the page's own).
    pub range: Option<String>,
    /// Who opens it: `guest`, a user's id, or a role.
    pub who: Option<String>,
    /// The records to start from, model by model.
    pub records: Option<Value>,
    /// The moment it is read at.
    pub now: Option<String>,
    /// What a block is asked, by its id: `{"orders": {"search": "ada", "filter": {"status": ["paid"]}, "sort": "-total", "page": 2}}`.
    pub query: Option<Value>,
    /// Only this block.
    pub block: Option<String>,
    /// Whether a queued job runs as it is handed over, as on Laravel's `sync`
    /// queue, rather than once the work is done.
    pub sync_queue: bool,
}

/// The page a name names: `Overview`, `Order.list`, or `order.list` in any case.
pub fn find<'a>(app: &'a AppManifest, name: &str) -> Result<&'a PageInfo, String> {
    app.pages.iter().find(|p| p.name == name).or_else(|| app.pages.iter().find(|p| p.name.eq_ignore_ascii_case(name))).ok_or_else(|| {
        let names: Vec<&str> = app.pages.iter().map(|p| p.name.as_str()).collect();
        if names.is_empty() {
            "the app has no pages. Turn them on with `highlevel add ui`".to_string()
        } else {
            format!("there is no page `{name}`; pages: {}", names.join(", "))
        }
    })
}

/// A page opened by someone: the pretend database it reads, who opens it,
/// and whether they may.
struct Opened<'a> {
    page: &'a PageInfo,
    now: i64,
    /// The range the page is set to.
    range: Option<String>,
    /// What each block is asked, by its id.
    asked: Map<String, Value>,
    run: Run<'a>,
    user: Option<Row>,
    record: Option<(String, u64)>,
    opens: bool,
    why: Option<String>,
    rule_text: String,
}

/// Open a page as the scenario says: the records it starts from, at its
/// moment, by its user, and the page's own check of them.
fn open<'a>(app: &'a AppManifest, scenario: &PageScenario) -> Result<Opened<'a>, String> {
    let page = find(app, &scenario.page)?;
    let now = match &scenario.now {
        Some(text) => parse_date(text).ok_or_else(|| format!("`{text}` is not a moment. Write it as 2026-03-14 or 2026-03-14 09:30"))?,
        None => std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0),
    };
    let offered: Vec<&str> = if page.ranges.is_empty() { PAGE_RANGES.to_vec() } else { page.ranges.iter().map(String::as_str).collect() };
    let range = match scenario.range.as_deref() {
        Some(r) if offered.contains(&r) => Some(r.to_string()),
        Some(r) => return Err(format!("`{r}` is not a range the page offers; it offers {}", offered.join(", "))),
        None => page.range.clone(),
    };
    let asked = object(&scenario.query, "--query")?;
    if let Some(block) = &scenario.block {
        if page.block(block).is_none() {
            let ids: Vec<&str> = page.all_blocks().iter().filter_map(|b| b["id"].as_str()).collect();
            return Err(format!("the page {} has no block `{block}`; blocks: {}", page.name, ids.join(", ")));
        }
    }

    // The models the scenario gives replace their samples whole, so those are not made.
    let given = object(&scenario.records, "--records")?;
    let mut world = sized(app, now, SAMPLES, &given);
    world::give(app, &mut world, &given, now)?;

    // The record of a record's page.
    let record = match page.record() {
        Some(model) => {
            let id = scenario.record.or_else(|| world.rows(model).first().map(id_of));
            let found = id.filter(|id| world.get(model, *id).is_some());
            match found {
                Some(id) => Some((model.to_string(), id)),
                None => return Err(format!("no {model} has the id {}", id.unwrap_or(0))),
            }
        }
        None => None,
    };
    let record_row = record.as_ref().and_then(|(m, id)| world.get(m, *id).cloned());

    // Who may open the page.
    let (rule, rule_text): (Option<Vec<Allow>>, String) = match (page.view.as_str(), page.model.as_deref()) {
        ("custom", _) => (Some(page.allow.clone()), crate::app::rule_text(&page.allow)),
        (view, Some(model)) => {
            let op = match view {
                "list" => "list",
                "create" => "create",
                _ => "show",
            };
            let rule = policy(app, model, op).cloned();
            let text = rule.as_ref().map(|r| crate::app::rule_text(r)).unwrap_or_else(|| "nobody: the policy has no rule".into());
            (rule, text)
        }
        _ => (None, String::new()),
    };
    let caller = caller_of(&world, scenario.who.as_deref(), rule.as_deref(), record_row.as_ref(), false)?;
    let mut run = Run::new(app, world, now, caller, Map::new());
    run.sync_queue = scenario.sync_queue;
    let user = caller.and_then(|id| run.world.get(USER, id).cloned());
    let opens = rule.as_ref().is_some_and(|r| r.iter().any(|allow| lets_in(allow, user.as_ref(), record_row.as_ref())));
    let why = if opens {
        None
    } else {
        let who = user.as_ref().map(person).unwrap_or_else(|| "nobody signed in".to_string());
        Some(match &rule {
            Some(r) if !r.is_empty() => format!("{who} is not {}", r.iter().map(who_text).collect::<Vec<_>>().join(" or ")),
            _ => "the policy has no rule for it, so nobody may".to_string(),
        })
    };
    Ok(Opened { page, now, range, asked, run, user, record, opens, why, rule_text })
}

/// Read a page's blocks against sample records.
pub fn page_data(app: &AppManifest, scenario: &PageScenario) -> Result<Value, String> {
    let Opened { page, now, range, asked, mut run, user, record, opens, why, rule_text } = open(app, scenario)?;
    let mut blocks = Map::new();
    if opens {
        let reader = Reader { app, page, now, range: range.clone(), user: user.clone(), record: record.clone() };
        for b in page.server_blocks() {
            let id = b["id"].as_str().unwrap_or_default().to_string();
            if scenario.block.as_ref().is_some_and(|only| *only != id) {
                continue;
            }
            let query = asked.get(&id).and_then(Value::as_object).cloned().unwrap_or_default();
            blocks.insert(id, reader.block(&mut run, b, &query));
        }
    }

    let shown = match (&record, page.record()) {
        (Some((model, id)), Some(_)) => {
            let columns = crate::gen::pages::record_columns(page);
            let links = crate::gen::pages::record_links(app, page);
            Some(row_of(&run, app, model, *id, &columns, &links, None, user.as_ref()))
        }
        _ => None,
    };
    let title = match &shown {
        Some(row) => fill(&page.title, row),
        None => page.title.clone(),
    };
    let address = match &record {
        Some((_, id)) => pages::url(app, page).replace("{record}", &id.to_string()),
        None => pages::url(app, page),
    };
    let users: Vec<Value> = run.world.rows(USER).iter().map(|u| json!({ "id": id_of(u), "name": person(u) })).collect();
    let counts: Map<String, Value> = run.world.tables.iter().map(|(m, rows)| (m.clone(), json!(rows.len()))).collect();
    Ok(json!({
        "ok": true,
        "page": page.name,
        "title": title,
        "url": address,
        "view": page.view,
        "as": user.as_ref().map(|u| json!({ "id": id_of(u), "name": person(u) })),
        "opens": opens,
        "why": why,
        "for": rule_text,
        "range": range,
        "record": shown,
        "blocks": blocks,
        "scenario": {
            "now": date_text(now),
            "users": users,
            "records": counts,
            "given": scenario.records.is_some(),
        },
    }))
}

/// `Order {number}`, with the record's fields put in.
fn fill(template: &str, row: &Value) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            out.push_str(&rest[open..]);
            return out;
        };
        let mut at = row;
        for part in after[..close].split('.') {
            at = at.get(part).unwrap_or(&Value::Null);
        }
        out.push_str(&match at {
            Value::String(s) => s.clone(),
            Value::Null => String::new(),
            other => other.to_string(),
        });
        rest = &after[close + 1..];
    }
    out.push_str(rest);
    out
}

fn policy<'a>(app: &'a AppManifest, model: &str, op: &str) -> Option<&'a Vec<Allow>> {
    app.policies.iter().find(|p| p.entity == model).and_then(|p| p.rules.get(op))
}

/// Whether the user may do `op` to a model, or to one record of it.
fn may(app: &AppManifest, model: &str, op: &str, user: Option<&Row>, row: Option<&Row>) -> bool {
    policy(app, model, op).is_some_and(|rule| rule.iter().any(|allow| lets_in(allow, user, row)))
}

struct Reader<'p> {
    app: &'p AppManifest,
    page: &'p PageInfo,
    now: i64,
    /// The range the page is set to.
    range: Option<String>,
    user: Option<Row>,
    record: Option<(String, u64)>,
}

impl Reader<'_> {
    fn block(&self, run: &mut Run, b: &Value, asked: &Map<String, Value>) -> Value {
        let kind = s(b, "type");
        let model = s(b, "model").to_string();
        let mut out = json!({ "type": kind, "model": model });
        if let Some(title) = b.get("title").or_else(|| b.get("label")) {
            out["title"] = title.clone();
        }
        if !may(self.app, &model, "list", self.user.as_ref(), None) {
            let who = self.user.as_ref().map(person).unwrap_or_else(|| "nobody signed in".to_string());
            let why = match policy(self.app, &model, "list") {
                Some(rule) if !rule.is_empty() => format!("{who} may not list {}: it is for {}", model, rule.iter().map(who_text).collect::<Vec<_>>().join(" or ")),
                _ => format!("the policy of {model} has no rule for listing, so nobody may"),
            };
            out["data"] = Value::Null;
            out["hidden"] = json!(why);
            return out;
        }
        let ids = match self.base(run, b, &model, matches!(kind, "list" | "timeline" | "kanban")) {
            Ok(ids) => ids,
            Err(message) => {
                out["data"] = Value::Null;
                out["error"] = json!(message);
                return out;
            }
        };
        let range = self.range_of(b, asked);
        let data = match kind {
            "stat" => self.stat(run, b, &model, &ids, &range),
            "progress" => {
                let measure = s(b, "measure");
                let (from, to) = window(&range, 0, self.now);
                let inside = within(run, &model, &ids, s(b, "date"), from, to);
                json!({ "value": measure_of(run, &model, &inside, measure), "target": b.get("target").cloned().unwrap_or(json!(100)), "range": range })
            }
            "chart" if s(b, "by") == "date" => {
                let series = b.get("series").and_then(Value::as_str);
                let values = strings(b.get("series_values"));
                over_time(run, &model, &ids, s(b, "measure"), s(b, "x"), &range, series, &values, self.now)
            }
            "chart" => self.by_field(run, b, &model, &ids, &range),
            "table" => self.table(run, b, &model, ids, asked),
            "list" | "timeline" => {
                let mut columns: Vec<String> = Vec::new();
                for key in ["show", "description", "meta", "badge", "date"] {
                    if let Some(k) = b.get(key).and_then(|c| c.get("key")).and_then(Value::as_str) {
                        columns.push(k.to_string());
                    }
                }
                let limit = b["limit"].as_u64().unwrap_or(5) as usize;
                let link = b.get("link").and_then(Value::as_str);
                let links = crate::gen::pages::row_links(self.app, &model, b);
                let rows: Vec<Value> = ids.iter().take(limit).map(|id| row_of(run, self.app, &model, *id, &columns, &links, link, self.user.as_ref())).collect();
                json!({ "rows": rows })
            }
            "kanban" => {
                let group = s(b, "group");
                let columns: Vec<String> = keys(b.get("card"));
                let limit = b["limit"].as_u64().unwrap_or(20) as usize;
                let link = b.get("link").and_then(Value::as_str);
                let links = crate::gen::pages::row_links(self.app, &model, b);
                let movable = b["movable"] == json!(true);
                let lanes: Vec<Value> = strings(b.get("values"))
                    .iter()
                    .map(|value| {
                        let inside: Vec<u64> = ids.iter().copied().filter(|id| run.world.get(&model, *id).and_then(|r| r.get(group)).and_then(Value::as_str) == Some(value.as_str())).collect();
                        let rows: Vec<Value> = inside
                            .iter()
                            .take(limit)
                            .map(|id| {
                                let mut row = row_of(run, self.app, &model, *id, &columns, &links, link, self.user.as_ref());
                                let record = run.world.get(&model, *id);
                                row["_move"] = json!(movable && may(self.app, &model, "update", self.user.as_ref(), record));
                                row
                            })
                            .collect();
                        json!({ "value": value, "count": inside.len(), "rows": rows })
                    })
                    .collect();
                json!({ "lanes": lanes })
            }
            _ => Value::Null,
        };
        out["data"] = data;
        out
    }

    /// The records a block starts from: its model's, that meet its `where`,
    /// in its order.
    fn base(&self, run: &mut Run, b: &Value, model: &str, sorted: bool) -> Result<Vec<u64>, String> {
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
        let sorts: Vec<logic::Sort> = sorts.into_iter().map(|s| logic::Sort { field: field_name(self.app, model, &s.field), desc: s.desc }).collect();
        let mut vars = Vars::new();
        if let Some((m, id)) = &self.record {
            vars.insert("record".into(), V::Rec(m.clone(), *id));
        }
        if let Some(user) = &self.user {
            vars.insert("user".into(), V::Rec(USER.into(), id_of(user)));
        }
        let at = format!("block {}", s(b, "id"));
        run.matching(model, &conds, &sorts, &vars, &at).map_err(|f| f.message)
    }

    /// The range a block covers: the page's when it follows it, what the
    /// user picked from its own menu, or its own.
    fn range_of(&self, b: &Value, asked: &Map<String, Value>) -> String {
        let own = strings(b.get("ranges"));
        match s(b, "range") {
            "page" => self.range.clone().or_else(|| self.page.range.clone()).unwrap_or_else(|| "30d".into()),
            r if !own.is_empty() => asked.get("range").and_then(Value::as_str).filter(|a| own.iter().any(|o| o == a)).unwrap_or(r).to_string(),
            "" => "all".into(),
            r => r.to_string(),
        }
    }

    fn stat(&self, run: &Run, b: &Value, model: &str, ids: &[u64], range: &str) -> Value {
        let measure = s(b, "measure");
        let date = s(b, "date");
        let (from, to) = window(range, 0, self.now);
        let inside = within(run, model, ids, date, from, to);
        let mut out = json!({ "value": measure_of(run, model, &inside, measure), "range": range });
        if b["compare"] == json!(true) && from.is_some() {
            let (before, start) = window(range, 1, self.now);
            let earlier = within(run, model, ids, date, before, start);
            out["previous"] = measure_of(run, model, &earlier, measure);
        }
        if b["trend"] == json!(true) && from.is_some() {
            let trend = over_time(run, model, ids, measure, date, range, None, &[], self.now);
            out["trend"] = trend["series"][0]["values"].clone();
        }
        out
    }

    fn by_field(&self, run: &Run, b: &Value, model: &str, ids: &[u64], range: &str) -> Value {
        let measure = s(b, "measure");
        let how = measure.split_once(':').map(|(h, _)| h);
        let x = s(b, "x");
        let kind = s(b, "x_kind");
        let (from, to) = window(range, 0, self.now);
        let inside = within(run, model, ids, "created_at", from, to);
        let mut groups: BTreeMap<String, Vec<u64>> = BTreeMap::new();
        for id in &inside {
            let raw = run.world.get(model, *id).and_then(|r| r.get(x)).cloned().unwrap_or(Value::Null);
            groups.entry(name(&raw, kind == "boolean")).or_default().push(*id);
        }
        let found: BTreeMap<String, Value> = groups.iter().map(|(k, list)| (k.clone(), measure_of(run, model, list, measure))).collect();
        let values = strings(b.get("x_values"));
        let (keys, names): (Vec<String>, Vec<String>) = if kind == "boolean" {
            (vec!["yes".into(), "no".into()], vec!["Yes".into(), "No".into()])
        } else if !values.is_empty() {
            (values.clone(), values)
        } else {
            // A relation: the twelve with the most, by their label.
            let mut ranked: Vec<(&String, f64)> = found.iter().filter(|(k, _)| !k.is_empty()).map(|(k, v)| (k, v.as_f64().unwrap_or(f64::MIN))).collect();
            ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
            let keys: Vec<String> = ranked.into_iter().take(12).map(|(k, _)| k.clone()).collect();
            let target = b.get("x_target").and_then(Value::as_str).unwrap_or_default();
            let label = field_name(self.app, target, b.get("x_label").and_then(Value::as_str).unwrap_or("id"));
            let names = keys
                .iter()
                .map(|k| {
                    let named = k.parse::<u64>().ok().and_then(|id| run.world.get(target, id)).and_then(|r| r.get(&label)).cloned();
                    match named {
                        Some(Value::String(s)) => s,
                        Some(Value::Null) | None => format!("#{k}"),
                        Some(other) => other.to_string(),
                    }
                })
                .collect();
            (keys, names)
        };
        let out: Vec<Value> = keys.iter().map(|k| found.get(k).cloned().unwrap_or_else(|| if matches!(how, None | Some("sum")) { json!(0) } else { Value::Null })).collect();
        json!({ "keys": keys, "labels": names, "range": range, "series": [{ "name": "value", "values": out }] })
    }

    /// A table as `Blocks::table` gives it: searched, filtered, in a view,
    /// sorted (by its group first), a page of it, with how many each view,
    /// each value of a filter and each group holds, and its columns summed up.
    fn table(&self, run: &mut Run, b: &Value, model: &str, ids: Vec<u64>, asked: &Map<String, Value>) -> Value {
        let app = self.app;
        let term = asked.get("search").and_then(Value::as_str).unwrap_or_default().trim().to_string();
        let filters = asked.get("filter").and_then(Value::as_object).cloned().unwrap_or_default();

        // Each view's records, from its own `where`.
        let mut views: Vec<(String, Vec<u64>)> = Vec::new();
        for v in b["views"].as_array().into_iter().flatten() {
            let key = s(v, "key").to_string();
            let found = match v.get("where") {
                Some(w) => self.matching(run, model, w, &format!("view {key} of block {}", s(b, "id"))).unwrap_or_default(),
                None => ids.clone(),
            };
            views.push((key, found));
        }
        let view = asked.get("view").and_then(Value::as_str).filter(|v| views.iter().any(|(k, _)| k == v)).unwrap_or("all").to_string();
        let in_view = |id: &u64| view == "all" || views.iter().any(|(k, list)| *k == view && list.contains(id));

        let run: &Run = run;
        let matched: Vec<u64> = ids.iter().copied().filter(|id| self.searched(run, b, model, *id, &term) && self.filtered(run, b, model, *id, &filters, None)).collect();
        let counts = (!views.is_empty()).then(|| {
            let mut out = Map::new();
            out.insert("all".into(), json!(matched.len()));
            for (key, list) in &views {
                out.insert(key.clone(), json!(matched.iter().filter(|id| list.contains(id)).count()));
            }
            Value::Object(out)
        });
        let mut rows: Vec<u64> = matched.iter().copied().filter(in_view).collect();

        let mut facets = Map::new();
        for filter in b["filters"].as_array().into_iter().flatten() {
            let kind = s(filter, "kind");
            // Tags are counted one by one, when the field says which there are.
            let tags = if kind == "tags" { strings(filter.get("values")) } else { Vec::new() };
            if kind != "enum" && kind != "boolean" && tags.is_empty() {
                continue;
            }
            let name_of = s(filter, "name");
            let field = field_name(app, model, s(filter, "column"));
            let mut counted: BTreeMap<String, u64> = BTreeMap::new();
            for id in ids.iter().filter(|id| self.searched(run, b, model, **id, &term) && self.filtered(run, b, model, **id, &filters, Some(name_of)) && in_view(id)) {
                let raw = run.world.get(model, *id).and_then(|r| r.get(&field)).cloned().unwrap_or(Value::Null);
                if tags.is_empty() {
                    *counted.entry(name(&raw, kind == "boolean")).or_default() += 1;
                    continue;
                }
                for tag in raw.as_array().into_iter().flatten().map(text).filter(|t| tags.contains(t)) {
                    *counted.entry(tag).or_default() += 1;
                }
            }
            facets.insert(name_of.to_string(), json!(counted));
        }

        let summed: Vec<(String, String, String)> = b["columns"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|c| Some((s(c, "key").to_string(), c.get("summary")?.as_str()?.to_string(), field_name(app, model, c.get("field").and_then(Value::as_str).unwrap_or(s(c, "key"))))))
            .collect();
        let summarize = |list: &[u64]| -> Map<String, Value> {
            summed.iter().map(|(key, how, field)| (key.clone(), summary(run, model, list, how, field))).collect()
        };
        let summaries = summarize(&rows);

        // The sort asked, when the table sorts by it; its group first, its key last.
        let sorts: Map<String, Value> = b["columns"].as_array().into_iter().flatten().filter_map(|c| Some((c["key"].as_str()?.to_string(), c.get("sort")?.clone()))).collect();
        let default = s(b, "sort").to_string();
        let mut sort = asked.get("sort").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| default.clone());
        if !sorts.contains_key(sort.trim_start_matches('-')) {
            sort = default;
        }
        let key = sort.trim_start_matches('-').to_string();
        let by = field_name(app, model, sorts.get(&key).and_then(Value::as_str).unwrap_or(&key));
        let desc = sort.starts_with('-');
        let groups_of: Vec<&Value> = b["groups"].as_array().into_iter().flatten().collect();
        let group = match asked.get("group") {
            Some(Value::String(g)) => groups_of.iter().find(|x| s(x, "name") == g).copied(),
            Some(_) => None,
            None => b.get("group").and_then(Value::as_str).and_then(|g| groups_of.iter().find(|x| s(x, "name") == g).copied()),
        };
        let grouped = group.map(|g| (field_name(app, model, s(g, "column")), s(g, "kind") == "boolean"));
        let get = |id: &u64, field: &str| V::J(run.world.get(model, *id).and_then(|r| r.get(field)).cloned().unwrap_or(Value::Null));
        rows.sort_by(|a, b| {
            let first = grouped.as_ref().map(|(f, _)| super::values::compare(&get(a, f), &get(b, f)).unwrap_or(std::cmp::Ordering::Equal)).unwrap_or(std::cmp::Ordering::Equal);
            let then = super::values::compare(&get(a, &by), &get(b, &by)).unwrap_or(std::cmp::Ordering::Equal).then(a.cmp(b));
            first.then(if desc { then.reverse() } else { then })
        });

        let sizes: Vec<u64> = b["page_sizes"].as_array().into_iter().flatten().filter_map(Value::as_u64).collect();
        let standard = b["per_page"].as_u64().unwrap_or(25).max(1);
        let per_page = asked.get("per_page").and_then(|p| p.as_u64().or_else(|| p.as_str()?.parse().ok())).filter(|n| sizes.contains(n)).unwrap_or(standard) as usize;
        let total = rows.len();
        let last_page = total.div_ceil(per_page).max(1);
        let page = (asked.get("page").and_then(|p| p.as_u64().or_else(|| p.as_str()?.parse().ok())).unwrap_or(1).max(1) as usize).min(last_page);
        let start = (page - 1) * per_page;
        let on_page: Vec<u64> = rows.iter().skip(start).take(per_page).copied().collect();

        let groups = grouped.as_ref().map(|(field, yes_no)| {
            let mut out = Map::new();
            for id in &on_page {
                let raw = run.world.get(model, *id).and_then(|r| r.get(field)).cloned().unwrap_or(Value::Null);
                let key = name(&raw, *yes_no);
                if out.contains_key(&key) {
                    continue;
                }
                let members: Vec<u64> = rows.iter().copied().filter(|other| name(&run.world.get(model, *other).and_then(|r| r.get(field)).cloned().unwrap_or(Value::Null), *yes_no) == key).collect();
                out.insert(key, json!({ "count": members.len(), "summaries": summarize(&members) }));
            }
            Value::Object(out)
        });

        // What the user may do to each row, by the table's names for it.
        let mut abilities: Vec<(String, &str)> = Vec::new();
        for a in b["actions"].as_array().into_iter().flatten() {
            match s(a, "kind") {
                "set" => {
                    if !abilities.iter().any(|(k, _)| k == "update") {
                        abilities.push(("update".into(), "update"));
                    }
                }
                "delete" => abilities.push((s(a, "key").to_string(), "delete")),
                _ => abilities.push((s(a, "key").to_string(), s(a, "key"))),
            }
        }
        let columns = crate::gen::pages::table_paths(b);
        let link = b.get("link").and_then(Value::as_str);
        let links = crate::gen::pages::row_links(app, model, b);
        let shown: Vec<Value> = on_page
            .iter()
            .map(|id| {
                let mut row = row_of(run, app, model, *id, &columns, &links, link, self.user.as_ref());
                let record = run.world.get(model, *id);
                if !abilities.is_empty() {
                    let can: Map<String, Value> = abilities.iter().map(|(k, op)| (k.clone(), json!(may(app, model, op, self.user.as_ref(), record)))).collect();
                    row["_can"] = Value::Object(can);
                }
                // A relation's row is changed in a dialog: where it is sent, and what it starts with.
                if let Some(fields) = b["edit"]["fields"].as_array().filter(|_| may(app, model, "update", self.user.as_ref(), record)) {
                    let page = app.pages.iter().find(|p| p.view == "record" && p.model.as_deref() == Some(model));
                    if let Some(page) = page {
                        row["_edit"] = json!(pages::url(app, page).replace("{record}", &id.to_string()));
                        let values: Map<String, Value> = fields
                            .iter()
                            .filter_map(|f| f["name"].as_str())
                            .map(|column| {
                                let name = field_name(app, model, column);
                                let field = app.entity(model).and_then(|e| e.field(&name));
                                // A relation is the key of the record it points to, as the form sends it.
                                let value = if field.is_some_and(|f| f.kind == "belongs_to") {
                                    run.world.get(model, *id).and_then(|r| r.get(&name)).cloned().unwrap_or(Value::Null)
                                } else {
                                    plain(run, model, *id, &name, field)
                                };
                                (column.to_string(), value)
                            })
                            .collect();
                        row["_values"] = Value::Object(values);
                    }
                }
                row
            })
            .collect();
        let (from, to) = if shown.is_empty() { (Value::Null, Value::Null) } else { (json!(start + 1), json!(start + shown.len())) };
        json!({
            "rows": shown,
            "total": total,
            "page": page,
            "last_page": last_page,
            "per_page": per_page,
            "from": from,
            "to": to,
            "sort": sort,
            "search": term,
            "view": view,
            "views": counts,
            "group": group.map(|g| s(g, "name")),
            "groups": groups,
            "facets": facets,
            "summaries": summaries,
        })
    }

    /// The records of a model that meet a `where`.
    fn matching(&self, run: &mut Run, model: &str, given: &Value, at: &str) -> Result<Vec<u64>, String> {
        let (steps, _) = logic::parse(&[json!({ "query": model, "as": "rows", "where": given })]);
        let conds = match steps.first().map(|s| &s.does) {
            Some(Does::Query { conds, .. }) => conds.clone(),
            _ => Vec::new(),
        };
        let mut vars = Vars::new();
        if let Some((m, id)) = &self.record {
            vars.insert("record".into(), V::Rec(m.clone(), *id));
        }
        if let Some(user) = &self.user {
            vars.insert("user".into(), V::Rec(USER.into(), id_of(user)));
        }
        run.matching(model, &conds, &[], &vars, at).map_err(|f| f.message)
    }

    /// Whether a record has the term in a column the table searches; `customer.name` reaches into a relation.
    fn searched(&self, run: &Run, b: &Value, model: &str, id: u64, term: &str) -> bool {
        let columns = strings(b.get("search"));
        if term.is_empty() || columns.is_empty() {
            return true;
        }
        let needle = term.to_lowercase();
        columns.iter().any(|path| text(&reach(run, self.app, model, id, path)).to_lowercase().contains(&needle))
    }

    /// Whether a record meets each filter asked of the table, but one left out.
    fn filtered(&self, run: &Run, b: &Value, model: &str, id: u64, asked: &Map<String, Value>, except: Option<&str>) -> bool {
        b["filters"].as_array().into_iter().flatten().all(|filter| {
            let name_of = s(filter, "name");
            let Some(given) = asked.get(name_of).filter(|v| !matches!(v, Value::Null) && *v != &json!("") && *v != &json!([]) && except != Some(name_of)) else { return true };
            let field = field_name(self.app, model, s(filter, "column"));
            let raw = run.world.get(model, id).and_then(|r| r.get(&field)).cloned().unwrap_or(Value::Null);
            let list: Vec<String> = match given {
                Value::Array(items) => items.iter().map(text).collect(),
                other => vec![text(other)],
            };
            match s(filter, "kind") {
                "enum" => {
                    let allowed = strings(filter.get("values"));
                    list.iter().any(|v| allowed.contains(v) && text(&raw) == *v)
                }
                "boolean" => {
                    let want = matches!(list.first().map(String::as_str), Some("1" | "true" | "yes" | "on"));
                    raw.as_bool().or_else(|| raw.as_i64().map(|n| n != 0)) == Some(want)
                }
                "date" | "datetime" => {
                    let day = raw.as_str().and_then(parse_date).map(|t| t.div_euclid(DAY));
                    let bound = |key: &str| given.get(key).and_then(Value::as_str).and_then(parse_date).map(|t| t.div_euclid(DAY));
                    match (day, given) {
                        (None, _) => false,
                        (Some(d), Value::Object(_)) => bound("from").is_none_or(|f| d >= f) && bound("to").is_none_or(|t| d <= t),
                        (Some(d), other) => other.as_str().and_then(parse_date).map(|t| t.div_euclid(DAY)) == Some(d),
                    }
                }
                "integer" | "decimal" | "money" => {
                    let number = |v: &Value| v.as_f64().or_else(|| v.as_str()?.trim().parse().ok());
                    let had = number(&raw);
                    match given {
                        Value::Object(span) => {
                            let low = span.get("min").and_then(number);
                            let high = span.get("max").and_then(number);
                            (low.is_none() && high.is_none()) || had.is_some_and(|n| low.is_none_or(|l| n >= l) && high.is_none_or(|h| n <= h))
                        }
                        other => number(other).is_none_or(|want| had == Some(want)),
                    }
                }
                "text" | "email" => list.first().is_some_and(|v| text(&raw).to_lowercase().contains(&v.to_lowercase())),
                // Any of the tags chosen.
                "tags" => raw.as_array().is_some_and(|held| held.iter().any(|tag| list.contains(&text(tag)))),
                _ => list.iter().any(|v| text(&raw) == *v),
            }
        })
    }
}

/// A column summed up: `sum`, `avg`, `min`, `max`, or `count` of the records that have one.
fn summary(run: &Run, model: &str, ids: &[u64], how: &str, field: &str) -> Value {
    if how == "count" {
        let count = ids.iter().filter(|id| run.world.get(model, **id).and_then(|r| r.get(field)).is_some_and(|v| !v.is_null())).count();
        return json!(count);
    }
    measure_of(run, model, ids, &format!("{how}:{field}"))
}

/// A field of a record, or of a record it belongs to: `customer.name`.
fn reach(run: &Run, app: &AppManifest, model: &str, id: u64, path: &str) -> Value {
    let parts: Vec<&str> = path.split('.').collect();
    let (mut of, mut at) = (model.to_string(), id);
    for (i, part) in parts.iter().enumerate() {
        let field = app.entity(&of).and_then(|e| e.field(part).or_else(|| e.fields.iter().find(|f| f.column.as_deref() == Some(*part))));
        let name = field.map(|f| f.name.as_str()).unwrap_or(part);
        if i + 1 == parts.len() {
            return run.world.get(&of, at).and_then(|r| r.get(name)).cloned().unwrap_or(Value::Null);
        }
        match field.filter(|f| f.kind == "belongs_to").and_then(|f| Some((f.target.clone()?, run.world.get(&of, at)?.get(name)?.as_u64()?))) {
            Some((target, other)) if run.world.get(&target, other).is_some() => {
                of = target;
                at = other;
            }
            _ => return Value::Null,
        }
    }
    Value::Null
}

fn s<'v>(b: &'v Value, key: &str) -> &'v str {
    b.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array).into_iter().flatten().map(text).collect()
}

fn keys(list: Option<&Value>) -> Vec<String> {
    list.and_then(Value::as_array).into_iter().flatten().filter_map(|c| c.get("key").and_then(Value::as_str).map(str::to_string)).collect()
}

fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// A field as the records hold it, from its name or its column: `customer_id` is `customer`.
fn field_name(app: &AppManifest, model: &str, name: &str) -> String {
    app.entity(model)
        .and_then(|e| e.fields.iter().find(|f| f.name == name || f.column.as_deref() == Some(name)))
        .map(|f| f.name.clone())
        .unwrap_or_else(|| name.to_string())
}

/// A value as a key of a chart: yes or no, an enum's value, a record's id.
fn name(value: &Value, yes_no: bool) -> String {
    match value {
        Value::Null => String::new(),
        Value::Bool(b) => (if *b { "yes" } else { "no" }).into(),
        other if yes_no => (if text(other) == "1" || text(other) == "true" { "yes" } else { "no" }).into(),
        other => text(other),
    }
}

/// Where a range starts and ends, or the one `back` ranges before it, as
/// `Blocks::window`. The moment it is read at is inside it: a record given
/// with no date was made then.
fn window(range: &str, back: u32, now: i64) -> (Option<i64>, i64) {
    let end = now + 1;
    let today = now.div_euclid(DAY);
    let (y, m, _) = civil(today);
    let start = match range {
        "today" => today * DAY,
        "7d" => now - 7 * DAY,
        "30d" => now - 30 * DAY,
        "90d" => now - 90 * DAY,
        "12m" => days_from_civil(y - 1, m, 1) * DAY,
        "mtd" => days_from_civil(y, m, 1) * DAY,
        "qtd" => days_from_civil(y, (m - 1) / 3 * 3 + 1, 1) * DAY,
        "ytd" => days_from_civil(y, 1, 1) * DAY,
        _ => return (None, end),
    };
    // How a calendar range steps back: a day, or a month, quarter or year.
    let months = match range {
        "mtd" => Some(1),
        "qtd" => Some(3),
        "ytd" => Some(12),
        _ => None,
    };
    let span = end - start;
    let (mut start, mut end) = (start, end);
    for _ in 0..back {
        let before = match (range, months) {
            ("today", _) => start - DAY,
            (_, Some(n)) => months_before(start, n),
            _ => {
                (start, end) = (start - span, start);
                continue;
            }
        };
        (start, end) = (before, (before + span).min(start));
    }
    (Some(start), end)
}

/// The first of the month `n` months before the first of a month.
fn months_before(first: i64, n: i64) -> i64 {
    let (y, m, _) = civil(first.div_euclid(DAY));
    let months = y * 12 + (m - 1) - n;
    days_from_civil(months.div_euclid(12), months.rem_euclid(12) + 1, 1) * DAY
}

/// The ids whose date falls in the window.
fn within(run: &Run, model: &str, ids: &[u64], date: &str, from: Option<i64>, to: i64) -> Vec<u64> {
    let Some(from) = from else { return ids.to_vec() };
    let date = field_name(run.app, model, date);
    ids.iter()
        .copied()
        .filter(|id| run.world.get(model, *id).and_then(|r| r.get(&date)).and_then(Value::as_str).and_then(parse_date).is_some_and(|at| at >= from && at < to))
        .collect()
}

fn numbers(run: &Run, model: &str, ids: &[u64], field: &str) -> Vec<f64> {
    let field = field_name(run.app, model, field);
    ids.iter()
        .filter_map(|id| {
            let v = run.world.get(model, *id)?.get(&field)?;
            v.as_f64().or_else(|| v.as_str()?.trim().parse().ok())
        })
        .collect()
}

fn combine(how: Option<&str>, list: &[f64], count: usize) -> Value {
    match how {
        Some("sum") => number_json(list.iter().sum()),
        Some("avg") if list.is_empty() => Value::Null,
        Some("avg") => number_json(list.iter().sum::<f64>() / list.len() as f64),
        Some("min") => list.iter().copied().reduce(f64::min).map(number_json).unwrap_or(Value::Null),
        Some("max") => list.iter().copied().reduce(f64::max).map(number_json).unwrap_or(Value::Null),
        _ => json!(count),
    }
}

/// `count`, or `sum:total`, `avg:total`, `min:total`, `max:total`, of some records.
fn measure_of(run: &Run, model: &str, ids: &[u64], measure: &str) -> Value {
    match measure.split_once(':') {
        Some((how, field)) => combine(Some(how), &numbers(run, model, ids, field), ids.len()),
        None => json!(ids.len()),
    }
}

/// How long a bucket of a range is.
fn unit(range: &str) -> &'static str {
    match range {
        "today" => "hour",
        "7d" | "30d" | "mtd" => "day",
        "90d" | "qtd" => "week",
        _ => "month",
    }
}

/// The start of the bucket a moment falls in, and its key.
fn bucket(at: i64, unit: &str) -> (i64, String) {
    let days = at.div_euclid(DAY);
    match unit {
        "hour" => {
            let (y, m, d) = civil(days);
            let hour = at.rem_euclid(DAY) / 3600;
            (days * DAY + hour * 3600, format!("{y:04}-{m:02}-{d:02} {hour:02}:00"))
        }
        "day" => {
            let (y, m, d) = civil(days);
            (days * DAY, format!("{y:04}-{m:02}-{d:02}"))
        }
        "week" => {
            // Weeks start on Monday; 1970-01-01 was a Thursday.
            let monday = days - (days + 3).rem_euclid(7);
            let (y, m, d) = civil(monday);
            (monday * DAY, format!("{y:04}-{m:02}-{d:02}"))
        }
        _ => {
            let (y, m, _) = civil(days);
            (days_from_civil(y, m, 1) * DAY, format!("{y:04}-{m:02}"))
        }
    }
}

fn next_bucket(start: i64, unit: &str) -> i64 {
    match unit {
        "hour" => start + 3600,
        "day" => start + DAY,
        "week" => start + 7 * DAY,
        _ => {
            let (y, m, _) = civil(start.div_euclid(DAY));
            let (y, m) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
            days_from_civil(y, m, 1) * DAY
        }
    }
}

/// A measure for every hour, day, week or month of a range, as `Blocks::overTime`.
#[allow(clippy::too_many_arguments)]
fn over_time(run: &Run, model: &str, ids: &[u64], measure: &str, date: &str, range: &str, series: Option<&str>, values: &[String], now: i64) -> Value {
    let range = if range == "all" { "12m" } else { range };
    let (from, to) = window(range, 0, now);
    let from = from.unwrap_or(to);
    let unit = unit(range);
    let mut keys: Vec<String> = Vec::new();
    let (mut at, _) = bucket(from, unit);
    while at < to {
        keys.push(bucket(at, unit).1);
        at = next_bucket(at, unit);
    }
    let (how, column) = match measure.split_once(':') {
        Some((h, c)) => (Some(h), Some(field_name(run.app, model, c))),
        None => (None, None),
    };
    let names: Vec<String> = match series {
        None => vec!["value".into()],
        Some(_) => values.to_vec(),
    };
    let mut found: BTreeMap<&str, BTreeMap<&str, Vec<f64>>> = names.iter().map(|n| (n.as_str(), keys.iter().map(|k| (k.as_str(), Vec::new())).collect())).collect();
    let series = series.map(|f| field_name(run.app, model, f));
    let yes_no = values == ["yes", "no"];
    for id in within(run, model, ids, date, Some(from), to) {
        let Some(row) = run.world.get(model, id) else { continue };
        let value = match &column {
            Some(c) => match row.get(c).and_then(|v| v.as_f64().or_else(|| v.as_str()?.trim().parse().ok())) {
                Some(v) => v,
                None => continue,
            },
            None => 1.0,
        };
        let Some(at) = row.get(&field_name(run.app, model, date)).and_then(Value::as_str).and_then(parse_date) else { continue };
        let key = bucket(at, unit).1;
        let named = match &series {
            Some(f) => name(row.get(f).unwrap_or(&Value::Null), yes_no),
            None => "value".into(),
        };
        if let Some(list) = found.get_mut(named.as_str()).and_then(|by| by.get_mut(key.as_str())) {
            list.push(value);
        }
    }
    let series: Vec<Value> = names
        .iter()
        .map(|n| {
            let values: Vec<Value> = keys.iter().map(|k| found[n.as_str()][k.as_str()].as_slice()).map(|list| combine(how, list, list.len())).collect();
            json!({ "name": n, "values": values })
        })
        .collect();
    json!({ "keys": keys, "unit": unit, "range": range, "series": series })
}

/// A record as a block shows it, as `Blocks::row`: its key, the fields it
/// shows (reaching into relations), the page of each record it points to by
/// `links` (a relation, and the model it points to), and the address of its
/// own page, each where the user may open it.
#[allow(clippy::too_many_arguments)]
fn row_of(run: &Run, app: &AppManifest, model: &str, id: u64, columns: &[String], links: &[(String, String)], link: Option<&str>, user: Option<&Row>) -> Value {
    let mut out = Map::new();
    out.insert("id".into(), json!(id));
    for path in columns {
        let parts: Vec<&str> = path.split('.').collect();
        let (mut of, mut at) = (model.to_string(), id);
        let mut value = Value::Null;
        for (i, part) in parts.iter().enumerate() {
            let last = i + 1 == parts.len();
            // A relation's key column, `customer_id`, is its field.
            let field = app.entity(&of).and_then(|e| e.field(part).or_else(|| e.fields.iter().find(|f| f.kind == "belongs_to" && f.column.as_deref() == Some(*part))));
            if last {
                value = match field {
                    Some(f) if f.kind == "belongs_to" => run.world.get(&of, at).and_then(|r| r.get(&f.name)).cloned().unwrap_or(Value::Null),
                    _ => plain(run, &of, at, part, field),
                };
                break;
            }
            match field.filter(|f| f.kind == "belongs_to").and_then(|f| Some((f.target.clone()?, run.world.get(&of, at)?.get(*part)?.as_u64()?))) {
                Some((target, other)) if run.world.get(&target, other).is_some() => {
                    of = target;
                    at = other;
                }
                _ => break,
            }
        }
        set(&mut out, &parts, value);
    }
    // The page of a record, where the user may open it, as its policy's `view` says.
    let page_of = |target: &str, id: u64| -> Value {
        let Some(row) = run.world.get(target, id) else { return Value::Null };
        if !may(app, target, "show", user, Some(row)) {
            return Value::Null;
        }
        let page = app.pages.iter().find(|p| p.view == "record" && p.model.as_deref() == Some(target));
        page.map(|page| json!(pages::url(app, page).replace("{record}", &id.to_string()))).unwrap_or(Value::Null)
    };
    if !links.is_empty() {
        let record = run.world.get(model, id);
        let related: Map<String, Value> = links
            .iter()
            .map(|(relation, target)| {
                let other = record.and_then(|r| r.get(relation)).and_then(Value::as_u64);
                (relation.clone(), other.map(|other| page_of(target, other)).unwrap_or(Value::Null))
            })
            .collect();
        out.insert("_links".into(), Value::Object(related));
    }
    let url = link.map(|target| page_of(target, id)).unwrap_or(Value::Null);
    out.insert("_url".into(), url);
    Value::Object(out)
}

/// A field's value as the page receives it: a moment written out in full.
fn plain(run: &Run, model: &str, id: u64, name: &str, field: Option<&FieldInfo>) -> Value {
    if field.is_some_and(|f| f.kind == "date") {
        return run.world.get(model, id).and_then(|r| r.get(name)).and_then(Value::as_str).and_then(parse_date).map(|at| json!(super::values::iso_text(at))).unwrap_or(Value::Null);
    }
    sent_value(run, model, id, name)
}

/// `data_set($row, 'customer.name', $value)`.
fn set(out: &mut Map<String, Value>, parts: &[&str], value: Value) {
    match parts {
        [] => {}
        [last] => {
            out.insert((*last).to_string(), value);
        }
        [first, rest @ ..] => {
            let inner = out.entry((*first).to_string()).or_insert_with(|| json!({}));
            if !inner.is_object() {
                *inner = json!({});
            }
            if let Value::Object(map) = inner {
                set(map, rest, value);
            }
        }
    }
}

// ---------------------------------------------------------------- samples

/// A number from 0 to 1 that is the same for the same record and field.
fn noise(model: &str, n: usize, salt: &str) -> f64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in model.bytes().chain(salt.bytes()).chain((n as u64).to_le_bytes()) {
        h ^= u64::from(byte);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h ^= h >> 33;
    h = h.wrapping_mul(0xff51_afd7_ed55_8ccd);
    h ^= h >> 33;
    (h >> 11) as f64 / (1u64 << 53) as f64
}

/// A value for record `n` that varies as real records do. `old` is how old
/// the record is, from 0 (made now) to 1 (a year ago); `made` is when.
#[allow(clippy::too_many_arguments)]
fn varied(app: &AppManifest, model: &str, field: &FieldInfo, n: usize, old: f64, made: i64, now: i64, users: usize, per: usize) -> Value {
    let r = noise(model, n, &field.name);
    match field.kind.as_str() {
        "belongs_to" => {
            let target = field.target.as_deref().unwrap_or_default();
            if target == USER || app.entity(target).is_none() {
                let many = if target == USER { users } else { 3 };
                return json!((r * many as f64) as usize % many.max(1) + 1);
            }
            // A record belongs to one made before it, most often not long before.
            let parents = count_of(app, target, per);
            let mine = count_of(app, model, per);
            let before = ((n + 1) as f64 / mine as f64 * parents as f64).ceil().max(1.0);
            json!((before * r.sqrt()).ceil().clamp(1.0, parents as f64) as usize)
        }
        "enum" if !field.values.is_empty() => {
            // The first values are the early states: older records have moved on.
            let lean = (r * 0.75 + old.sqrt() * 0.45).min(0.999);
            json!(field.values[(lean * field.values.len() as f64) as usize])
        }
        "money" => number_json(((8.0 + r * r * 480.0) * 100.0).round() / 100.0),
        "decimal" => number_json((r * 2000.0).round() / 100.0),
        "integer" => json!(1 + (r * r * 12.0) as i64),
        "boolean" => json!(r > 0.35),
        // A record's moments are near when it was made.
        "date" => json!(super::values::day_text(made)),
        "datetime" => json!(date_text((made + (r * DAY as f64) as i64).min(now))),
        _ => sample_of(&field.name, &field.kind, &field.values, n, now),
    }
}

/// How many records of a model there are: twice as many of one that
/// belongs to another, so that each of those has a few.
fn count_of(app: &AppManifest, model: &str, per: usize) -> usize {
    let child = app.entity(model).is_some_and(|e| e.fields.iter().any(|f| f.kind == "belongs_to" && f.target.as_deref().is_some_and(|t| t != model && app.entity(t).is_some())));
    if child {
        per * 2
    } else {
        per
    }
}

/// The pretend database of a page: the users, and a hundred or so records
/// of every model, made over the past year, more of them lately, with ids
/// in the order they were made.
#[cfg(test)]
pub fn sample(app: &AppManifest, now: i64) -> World {
    sized(app, now, SAMPLES, &Map::new())
}

/// How many records of each model the generated tests of pages start from,
/// and twice that of one that belongs to another: enough that what a block
/// counts tells its records apart.
const TEST_SAMPLES: usize = 8;

/// The records the generated tests of pages start from, at the moment tests
/// are played: the page's sample, smaller.
pub fn test_records(app: &AppManifest) -> Value {
    sized(app, parse_date(super::TEST_MOMENT).unwrap_or(0), TEST_SAMPLES, &Map::new()).to_json()
}

/// What a table is asked, to read each way it can be read: each column it
/// sorts by, both ways; a search, in its own columns and through a relation;
/// each filter; each view and each grouping; and a second page. Each is
/// named for a test and given as the table's query: `{"sort": "-total"}`.
/// The values are taken from the records it starts from, so that each
/// narrows the rows without emptying them.
pub fn table_asks(app: &AppManifest, b: &Value, records: &Value) -> Vec<(String, Value)> {
    let model = s(b, "model");
    let rows = |of: &str| records[of].as_array().cloned().unwrap_or_default();
    // A word of a value, long enough to narrow a search: `Grace Hopper` gives `grace`.
    let word = |value: &Value| text(value).split(|c: char| !c.is_alphanumeric()).find(|w| w.chars().count() >= 3).map(str::to_lowercase);
    let second = |of: &str, field: &str| {
        let list = rows(of);
        list.get(1).or(list.first()).and_then(|r| r.get(field)).cloned().unwrap_or(Value::Null)
    };
    let mut out: Vec<(String, Value)> = Vec::new();

    let mut sorts: Vec<String> = Vec::new();
    for c in b["columns"].as_array().into_iter().flatten() {
        if let Some(sort) = c.get("sort").and_then(Value::as_str).filter(|s| !sorts.iter().any(|x| x == s)) {
            sorts.push(sort.to_string());
        }
    }
    for sort in &sorts {
        out.push((format!("sorted by {sort}"), json!({"sort": sort})));
        out.push((format!("sorted by {sort}, last first"), json!({"sort": format!("-{sort}")})));
    }

    let searched = strings(b.get("search"));
    if let Some(term) = searched.iter().find(|c| !c.contains('.')).and_then(|c| word(&second(model, &field_name(app, model, c)))) {
        out.push((format!("searched for {term}"), json!({"search": term})));
    }
    let through = searched.iter().find_map(|path| {
        let (relation, column) = path.split_once('.')?;
        let target = app.entity(model)?.field(relation)?.target.clone()?;
        word(&second(&target, &field_name(app, &target, column))).map(|term| (relation.to_string(), term))
    });
    if let Some((relation, term)) = through {
        out.push((format!("searched for {term}, a {relation}'s"), json!({"search": term})));
    }

    let day = |secs: i64| super::values::day_text(secs);
    let now = parse_date(super::TEST_MOMENT).unwrap_or(0);
    for filter in b["filters"].as_array().into_iter().flatten() {
        let name = s(filter, "name");
        let field = field_name(app, model, s(filter, "column"));
        let values = strings(filter.get("values"));
        let asked = match s(filter, "kind") {
            "enum" => values.get(1).or(values.first()).map(|v| json!([v])),
            "boolean" => Some(json!("1")),
            "date" | "datetime" => {
                out.push((format!("filtered by {name}, one day"), json!({"filter": {name: second(model, &field).as_str().and_then(parse_date).map(day).unwrap_or_else(|| day(now))}})));
                Some(json!({"from": day(now - 30 * DAY), "to": day(now)}))
            }
            "integer" | "decimal" | "money" => Some(json!({"min": "50", "max": "500"})),
            "text" | "email" => word(&second(model, &field)).map(Value::from),
            "tags" => values.first().cloned().or_else(|| second(model, &field).as_array().and_then(|t| t.first()).map(text)).map(|t| json!([t])),
            "belongs_to" => Some(json!(["2"])),
            _ => None,
        };
        if let Some(asked) = asked {
            out.push((format!("filtered by {name}"), json!({"filter": {name: asked}})));
        }
    }

    for v in b["views"].as_array().into_iter().flatten() {
        out.push((format!("in the view {}", s(v, "key")), json!({"view": s(v, "key")})));
    }
    for g in b["groups"].as_array().into_iter().flatten() {
        out.push((format!("grouped by {}", s(g, "name")), json!({"group": s(g, "name")})));
    }
    let smallest = b["page_sizes"].as_array().into_iter().flatten().filter_map(Value::as_u64).min();
    out.push(match smallest {
        Some(size) => (format!("{size} a page, the second"), json!({"per_page": size, "page": 2})),
        None => ("the second page".to_string(), json!({"page": 2})),
    });
    out
}

/// The sample of a page, with this many records of every model but those
/// given, whose records take the place of their sample.
fn sized(app: &AppManifest, now: i64, per: usize, given: &Map<String, Value>) -> World {
    let mut world = world::sample(app, now);
    let users = world.rows(USER).len();
    for entity in app.entities.iter().filter(|e| !given.contains_key(&e.name)) {
        let mut ages: Vec<f64> = (0..count_of(app, &entity.name, per)).map(|n| noise(&entity.name, n, "created_at").powf(1.8)).collect();
        ages.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
        let rows: Vec<Row> = ages
            .iter()
            .enumerate()
            .map(|(n, old)| {
                let made = now - (old * 365.0 * DAY as f64) as i64;
                let mut row = Row::new();
                row.insert("id".into(), json!(n + 1));
                for field in entity.fields.iter().filter(|f| f.column.is_some()) {
                    row.insert(field.name.clone(), varied(app, &entity.name, field, n, *old, made, now, users, per));
                }
                let touched = (made + (noise(&entity.name, n, "updated_at") * 6.0 * DAY as f64) as i64).min(now);
                row.insert("created_at".into(), json!(date_text(made)));
                row.insert("updated_at".into(), json!(date_text(touched)));
                row
            })
            .collect();
        world.tables.insert(entity.name.clone(), distinct(entity, rows));
    }
    world
}

/// A unique field's value made once: a text that comes round again is told
/// apart by the record's place, as a database would want it.
fn distinct(entity: &EntityInfo, mut rows: Vec<Row>) -> Vec<Row> {
    for field in entity.fields.iter().filter(|f| f.unique && f.column.is_some()) {
        let mut seen = std::collections::HashSet::new();
        for (n, row) in rows.iter_mut().enumerate() {
            let Some(Value::String(text)) = row.get(&field.name).cloned() else { continue };
            if seen.insert(text.clone()) {
                continue;
            }
            let made = match text.split_once('@') {
                Some((name, host)) => format!("{name}+{}@{host}", n + 1),
                None => format!("{text} {}", n + 1),
            };
            seen.insert(made.clone());
            row.insert(field.name.clone(), json!(made));
        }
    }
    rows
}

// ---------------------------------------------------------------- in words

/// The report of `page data` as text, for the terminal.
pub fn render(result: &Value) -> String {
    let mut out = String::new();
    let who = result["as"]["name"].as_str().unwrap_or("nobody signed in");
    out.push_str(&format!("{} at {}, as {who}", result["title"].as_str().unwrap_or_default(), result["url"].as_str().unwrap_or_default()));
    if let Some(range) = result["range"].as_str() {
        out.push_str(&format!(", over {range}"));
    }
    out.push('\n');
    if result["opens"] != json!(true) {
        out.push_str(&format!("  The page does not open: {}.\n", result["why"].as_str().unwrap_or_default()));
        return out;
    }
    let blocks = result["blocks"].as_object().cloned().unwrap_or_default();
    if blocks.is_empty() {
        out.push_str("  No block on it reads records.\n");
    }
    for (id, b) in &blocks {
        let title = b["title"].as_str().map(|t| format!(" {t}")).unwrap_or_default();
        out.push_str(&format!("\n  {} {id}{title} ({})\n", b["type"].as_str().unwrap_or_default(), b["model"].as_str().unwrap_or_default()));
        if let Some(why) = b["hidden"].as_str() {
            out.push_str(&format!("    hidden: {why}\n"));
            continue;
        }
        if let Some(why) = b["error"].as_str() {
            out.push_str(&format!("    cannot be read: {why}\n"));
            continue;
        }
        let d = &b["data"];
        let line = |v: &Value| match v {
            Value::Null => "—".to_string(),
            Value::Number(n) if n.is_f64() => {
                let text = format!("{:.2}", n.as_f64().unwrap_or(0.0));
                text.trim_end_matches('0').trim_end_matches('.').to_string()
            }
            other => other.to_string(),
        };
        match b["type"].as_str().unwrap_or_default() {
            "stat" => {
                let mut said = format!("    {} over {}", line(&d["value"]), d["range"].as_str().unwrap_or_default());
                if d.get("previous").is_some() {
                    said.push_str(&format!(", {} the range before", line(&d["previous"])));
                }
                if let Some(trend) = d["trend"].as_array() {
                    said.push_str(&format!(", trend {}", trend.iter().map(line).collect::<Vec<_>>().join(" ")));
                }
                out.push_str(&format!("{said}\n"));
            }
            "progress" => out.push_str(&format!("    {} of {} over {}\n", line(&d["value"]), line(&d["target"]), d["range"].as_str().unwrap_or_default())),
            "chart" => {
                let keys: Vec<String> = d["labels"].as_array().or_else(|| d["keys"].as_array()).into_iter().flatten().map(text).collect();
                for series in d["series"].as_array().into_iter().flatten() {
                    let values: Vec<String> = series["values"].as_array().into_iter().flatten().map(line).collect();
                    let pairs: Vec<String> = keys.iter().zip(&values).filter(|(_, v)| *v != "0" && *v != "—").map(|(k, v)| format!("{k} {v}")).collect();
                    let shown = if pairs.is_empty() { "nothing".to_string() } else { pairs.join(", ") };
                    out.push_str(&format!("    {}: {shown}\n", series["name"].as_str().unwrap_or_default()));
                }
            }
            "table" => {
                out.push_str(&format!(
                    "    {} of {}, page {} of {}, sorted by {}\n",
                    d["rows"].as_array().map_or(0, Vec::len),
                    line(&d["total"]),
                    line(&d["page"]),
                    line(&d["last_page"]),
                    d["sort"].as_str().unwrap_or_default()
                ));
                if let Some(views) = d["views"].as_object() {
                    let shown: Vec<String> = views.iter().map(|(k, n)| if d["view"].as_str() == Some(k.as_str()) { format!("[{k} {}]", line(n)) } else { format!("{k} {}", line(n)) }).collect();
                    out.push_str(&format!("    views: {}\n", shown.join(", ")));
                }
                if let Some(group) = d["group"].as_str() {
                    let groups: Vec<String> = d["groups"].as_object().into_iter().flatten().map(|(k, g)| format!("{} {}", if k.is_empty() { "none" } else { k }, line(&g["count"]))).collect();
                    out.push_str(&format!("    grouped by {group}: {} on this page\n", groups.join(", ")));
                }
                for (name, counts) in d["facets"].as_object().into_iter().flatten() {
                    let counts: Vec<String> = counts.as_object().into_iter().flatten().map(|(k, n)| format!("{} {}", if k.is_empty() { "none" } else { k }, line(n))).collect();
                    out.push_str(&format!("    {name}: {}\n", counts.join(", ")));
                }
                for (key, value) in d["summaries"].as_object().into_iter().flatten() {
                    out.push_str(&format!("    {key} in all: {}\n", line(value)));
                }
                for row in d["rows"].as_array().into_iter().flatten().take(5) {
                    out.push_str(&format!("      {}\n", brief(row)));
                }
            }
            "list" | "timeline" => {
                for row in d["rows"].as_array().into_iter().flatten() {
                    out.push_str(&format!("      {}\n", brief(row)));
                }
            }
            "kanban" => {
                for lane in d["lanes"].as_array().into_iter().flatten() {
                    out.push_str(&format!("    {}: {} cards\n", lane["value"].as_str().unwrap_or_default(), line(&lane["count"])));
                }
            }
            _ => out.push_str(&format!("    {d}\n")),
        }
    }
    out
}

/// A row in a line: its fields but the address.
fn brief(row: &Value) -> String {
    let mut parts = Vec::new();
    for (k, v) in row.as_object().into_iter().flatten() {
        if k.starts_with('_') {
            continue;
        }
        let shown = match v {
            Value::Object(inner) => inner.values().map(text).collect::<Vec<_>>().join(" "),
            other => text(other),
        };
        parts.push(format!("{k}: {shown}"));
    }
    parts.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::Project;
    use std::path::Path;

    fn shop() -> AppManifest {
        let project = Project::locate(Some(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/shop")))).unwrap();
        let (source, diags) = crate::source::load(&project.sources().unwrap());
        assert!(diags.is_empty(), "{diags:?}");
        crate::app::from_source(&source).unwrap()
    }

    const NOW: &str = "2026-03-14 09:30";

    fn read(app: &AppManifest, page: &str, more: impl FnOnce(&mut PageScenario)) -> Value {
        let mut scenario = PageScenario { page: page.into(), now: Some(NOW.into()), ..PageScenario::default() };
        more(&mut scenario);
        page_data(app, &scenario).unwrap()
    }

    #[test]
    fn ranges_and_buckets_are_as_blocks_php_has_them() {
        let now = parse_date(NOW).unwrap();
        let (from, to) = window("30d", 0, now);
        assert_eq!(to - from.unwrap(), 30 * DAY + 1);
        let (before, start) = window("30d", 1, now);
        assert_eq!(start, from.unwrap());
        assert_eq!(start - before.unwrap(), 30 * DAY + 1);
        // Twelve months back, from the first of the month.
        assert_eq!(date_text(window("12m", 0, now).0.unwrap()), "2025-03-01 00:00:00");
        assert_eq!(window("all", 0, now).0, None);
        // 2026-03-14 is a Saturday: its week starts on Monday the 9th.
        assert_eq!(bucket(now, "week").1, "2026-03-09");
        assert_eq!(bucket(now, "month").1, "2026-03");
        assert_eq!(date_text(next_bucket(bucket(now, "month").0, "month")), "2026-04-01 00:00:00");

        // The calendar's ranges start at the top of the day, month, quarter
        // or year, and the one before is as far into the one before that.
        let at = |range: &str, back: u32| {
            let (from, to) = window(range, back, now);
            (date_text(from.unwrap()), date_text(to))
        };
        assert_eq!(at("today", 0).0, "2026-03-14 00:00:00");
        assert_eq!(at("today", 1), ("2026-03-13 00:00:00".into(), "2026-03-13 09:30:01".into()));
        assert_eq!(at("mtd", 0).0, "2026-03-01 00:00:00");
        assert_eq!(at("mtd", 1), ("2026-02-01 00:00:00".into(), "2026-02-14 09:30:01".into()));
        assert_eq!(at("qtd", 0).0, "2026-01-01 00:00:00");
        assert_eq!(at("qtd", 1), ("2025-10-01 00:00:00".into(), "2025-12-12 09:30:01".into()));
        assert_eq!(at("ytd", 1), ("2025-01-01 00:00:00".into(), "2025-03-14 09:30:01".into()));
        // Late in a long month, the one before ends where this one starts.
        let late = parse_date("2026-03-31 12:00").unwrap();
        let (before, end) = window("mtd", 1, late);
        assert_eq!((date_text(before.unwrap()), date_text(end)), ("2026-02-01 00:00:00".into(), "2026-03-01 00:00:00".into()));
        assert_eq!(bucket(now, "hour").1, "2026-03-14 09:00");
        assert_eq!(unit("today"), "hour");
        assert_eq!(unit("qtd"), "week");
        assert_eq!(unit("ytd"), "month");
    }

    #[test]
    fn a_block_with_a_menu_reads_the_range_picked_from_it() {
        let app = shop();
        let records = json!({"Order": [
            {"id": 1, "number": "A-1", "status": "paid", "total": 100, "customer": 1, "created_at": "2026-03-14 08:00"},
            {"id": 2, "number": "A-2", "status": "paid", "total": 50, "customer": 2, "created_at": "2026-03-02"},
            {"id": 3, "number": "A-3", "status": "paid", "total": 25, "customer": 2, "created_at": "2026-01-20"},
        ]});
        let mut app = app;
        let page = app.pages.iter_mut().find(|p| p.name == "Overview").unwrap();
        page.blocks = vec![
            json!({"id": "revenue", "type": "stat", "model": "Order", "measure": "sum:total", "date": "created_at", "range": "today", "ranges": ["today", "mtd", "ytd"], "compare": true}),
            json!({"id": "hours", "type": "chart", "model": "Order", "by": "date", "x": "created_at", "measure": "count", "range": "today"}),
        ];
        let read = |query: Value| read(&app, "Overview", |s| (s.records, s.query) = (Some(records.clone()), Some(query)))["blocks"].clone();
        assert_eq!(read(json!({}))["revenue"]["data"]["value"], json!(100));
        assert_eq!(read(json!({"revenue": {"range": "mtd"}}))["revenue"]["data"]["value"], json!(150));
        assert_eq!(read(json!({"revenue": {"range": "ytd"}}))["revenue"]["data"]["value"], json!(175));
        // What it does not offer is not read: it starts where it starts.
        assert_eq!(read(json!({"revenue": {"range": "12m"}}))["revenue"]["data"]["range"], json!("today"));
        // Today, hour by hour, up to the one it is.
        let hours = read(json!({}))["hours"]["data"].clone();
        assert_eq!(hours["unit"], "hour");
        assert_eq!(hours["keys"].as_array().unwrap().len(), 10);
        assert_eq!(hours["keys"][9], "2026-03-14 09:00");
        assert_eq!(hours["series"][0]["values"][8], json!(1));
    }

    #[test]
    fn blocks_read_what_they_say_from_the_records_given() {
        let app = shop();
        let records = json!({"Order": [
            {"id": 1, "number": "A-1", "status": "paid", "total": 100, "customer": 1, "created_at": "2026-03-10"},
            {"id": 2, "number": "A-2", "status": "shipped", "total": 50.5, "customer": 2, "created_at": "2026-03-01"},
            {"id": 3, "number": "A-3", "status": "draft", "total": 7, "customer": 1, "created_at": "2026-03-13"},
            {"id": 4, "number": "A-4", "status": "paid", "total": 20, "customer": 2, "created_at": "2026-01-20"}
        ]});
        let out = read(&app, "Overview", |s| s.records = Some(records.clone()));
        assert_eq!(out["opens"], true);
        assert_eq!(out["range"], "30d");
        let blocks = &out["blocks"];
        // Revenue counts paid and shipped orders over the last 30 days, and the 30 before.
        assert_eq!(blocks["revenue"]["data"]["value"], json!(150.5));
        assert_eq!(blocks["revenue"]["data"]["previous"], json!(20));
        assert_eq!(blocks["orders"]["data"]["value"], json!(3));
        let trend = blocks["orders"]["data"]["trend"].as_array().unwrap();
        assert_eq!(trend.len(), 31);
        assert_eq!(trend.iter().filter_map(Value::as_u64).sum::<u64>(), 3);
        // By status: an enum's values in their order, all of them.
        assert_eq!(blocks["by_status"]["data"]["keys"], json!(["draft", "paid", "shipped"]));
        assert_eq!(blocks["by_status"]["data"]["series"][0]["values"], json!([1, 2, 1]));
        // The list is the latest first, reaching into the customer.
        let rows = blocks["latest"]["data"]["rows"].as_array().unwrap();
        assert_eq!(rows[0]["number"], "A-3");
        assert!(rows[0]["customer"]["name"].is_string());
        assert_eq!(rows[0]["_url"], "/orders/3");
        // The range the page is set to moves what follows it.
        let wider = read(&app, "Overview", |s| {
            s.records = Some(records.clone());
            s.range = Some("90d".into());
        });
        assert_eq!(wider["blocks"]["orders"]["data"]["value"], json!(4));
        assert_eq!(wider["blocks"]["orders"]["data"]["range"], "90d");
    }

    #[test]
    fn a_table_is_searched_filtered_sorted_and_paged() {
        let app = shop();
        let query = json!({"records": {"filter": {"status": ["paid", "shipped"]}, "sort": "total", "page": 2}});
        let out = read(&app, "Order.list", |s| s.query = Some(query));
        let table = &out["blocks"]["records"]["data"];
        assert_eq!(table["sort"], "total");
        assert_eq!(table["page"], 2);
        let total = table["total"].as_u64().unwrap();
        assert!(total > 25, "{total}");
        assert_eq!(table["from"], 26);
        let rows = table["rows"].as_array().unwrap();
        assert!(rows.iter().all(|r| r["status"] == "paid" || r["status"] == "shipped"));
        let totals: Vec<f64> = rows.iter().map(|r| r["total"].as_str().and_then(|t| t.parse().ok()).or_else(|| r["total"].as_f64()).unwrap()).collect();
        assert!(totals.windows(2).all(|w| w[0] <= w[1]), "{totals:?}");
        // A sort the table does not offer falls back to its own.
        let out = read(&app, "Order.list", |s| s.query = Some(json!({"records": {"sort": "secret"}})));
        assert_eq!(out["blocks"]["records"]["data"]["sort"], "-created_at");
    }

    #[test]
    fn a_table_counts_its_views_values_totals_and_groups() {
        let app = shop();
        let out = read(&app, "Order.list", |s| s.query = Some(json!({"records": {"view": "to_ship", "group": "status", "per_page": 10}})));
        let t = &out["blocks"]["records"]["data"];
        let views = &t["views"];
        let all = views["all"].as_u64().unwrap();
        assert_eq!(all, views["drafts"].as_u64().unwrap() + views["to_ship"].as_u64().unwrap() + views["shipped"].as_u64().unwrap(), "{views}");
        assert_eq!(t["view"], "to_ship");
        assert_eq!(t["total"], views["to_ship"]);
        assert_eq!(t["per_page"], 10);
        assert_eq!(t["group"], "status");
        assert_eq!(t["groups"]["paid"]["count"], t["total"]);
        // A view narrows the counts of a filter's values; the filter's own choice does not.
        assert_eq!(t["facets"]["status"], json!({ "paid": t["total"] }));
        let rows = t["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 10);
        let sum: f64 = {
            let out = read(&app, "Order.list", |s| s.query = Some(json!({"records": {"view": "to_ship", "per_page": 100}})));
            out["blocks"]["records"]["data"]["rows"].as_array().unwrap().iter().filter_map(|r| r["total"].as_str()?.parse::<f64>().ok()).sum()
        };
        assert!((t["summaries"]["total"].as_f64().unwrap() - sum).abs() < 0.01, "{} {sum}", t["summaries"]["total"]);
        // A row says what the user may do to it, and carries the line under its number.
        assert_eq!(rows[0]["_can"]["update"], true);
        assert!(rows[0]["customer"]["email"].is_string(), "{}", rows[0]);
        // A size it does not offer is its own; past the last page is the last page.
        let out = read(&app, "Order.list", |s| s.query = Some(json!({"records": {"per_page": 7, "page": 999, "search": "Turing"}})));
        let t = &out["blocks"]["records"]["data"];
        assert_eq!(t["per_page"], 25);
        assert_eq!(t["page"], t["last_page"]);
        assert!(t["rows"].as_array().unwrap().iter().all(|r| r["customer"]["name"].as_str().unwrap_or_default().contains("Turing")), "{t}");
    }

    #[test]
    fn a_page_and_its_blocks_follow_the_policies() {
        let app = shop();
        let out = read(&app, "Order.list", |s| s.who = Some("guest".into()));
        assert_eq!(out["opens"], false);
        assert!(out["why"].as_str().unwrap().contains("signed-in"), "{}", out["why"]);
        assert!(out["blocks"].as_object().unwrap().is_empty());
        // A record's page shows its record, and the blocks inside it read what belongs to it.
        let out = read(&app, "Order.record", |s| s.record = Some(5));
        assert_eq!(out["record"]["id"], 5);
        assert_eq!(out["url"], "/orders/5");
        let items = out["blocks"]["items"]["data"]["rows"].as_array().unwrap();
        assert_eq!(out["blocks"]["items"]["data"]["total"].as_u64().unwrap() as usize, items.len());
        // What belongs to the record is changed where it is: each row says where it is sent, and what it starts with.
        let spec = app.pages.iter().find(|p| p.name == "Order.record").unwrap();
        fn find(list: &[Value], id: &str) -> Option<Value> {
            list.iter().find_map(|b| if b["id"] == id { Some(b.clone()) } else { crate::pages::children(b).into_iter().find_map(|l| find(l, id)) })
        }
        let block = find(&spec.blocks, "items").unwrap();
        assert_eq!(block["relation"], json!({"field": "order", "column": "order_id"}), "{block}");
        assert_eq!(block["form"]["submit"], "Create order item");
        assert!(block["form"]["fields"].as_array().unwrap().iter().all(|f| f["name"] != "order_id"), "{block}");
        let out = (1..40).map(|id| read(&app, "Order.record", |s| s.record = Some(id))).find(|o| o["blocks"]["items"]["data"]["total"] != 0).unwrap();
        let first = &out["blocks"]["items"]["data"]["rows"][0];
        assert_eq!(first["_edit"], json!(format!("/order-items/{}", first["id"])), "{first}");
        assert_eq!(first["_values"]["description"], first["description"], "{first}");
        let err = page_data(&app, &PageScenario { page: "Order.record".into(), record: Some(9999), ..PageScenario::default() }).unwrap_err();
        assert!(err.contains("no Order has the id 9999"), "{err}");
        let err = page_data(&app, &PageScenario { page: "Nope".into(), ..PageScenario::default() }).unwrap_err();
        assert!(err.contains("there is no page `Nope`"), "{err}");
    }

    #[test]
    fn a_relation_shown_by_name_links_to_its_records_page_where_the_user_may_open_it() {
        let app = shop();
        // Each order's customer links to the customer's page, after the row's values and before its own page.
        let out = read(&app, "Order.list", |_| {});
        let row = &out["blocks"]["records"]["data"]["rows"][0];
        assert_eq!(row["_links"], json!({"customer": format!("/customers/{}", row["customer_id"])}), "{row}");
        let keys: Vec<&str> = row.as_object().unwrap().keys().map(String::as_str).collect();
        assert_eq!(keys[keys.len() - 3..], ["_links", "_url", "_can"], "{row}");
        // The controller is told the route of each, and the policy says which it gives.
        let page = app.pages.iter().find(|p| p.name == "Order.list").unwrap();
        let place = crate::gen::pages::place(&app, page).unwrap();
        let methods = crate::gen::pages::methods(&app, page, &place).methods.join("\n");
        assert!(methods.contains("'links' => ['customer' => 'highlevel.customers.show'],"), "{methods}");
        // So do the lines of a list, a timeline and a board that show the customer.
        let out = read(&app, "Overview", |_| {});
        for block in ["latest", "visits", "board"] {
            let data = &out["blocks"][block]["data"];
            let row = data["rows"].get(0).or_else(|| data["lanes"].as_array().unwrap().iter().find_map(|l| l["rows"].get(0))).unwrap();
            assert!(row["_links"]["customer"].is_string() || row["customer"].is_null(), "{block}: {row}");
        }

        // An order item names its order, which only its owner and an admin may open, on a list and on its own page.
        let project = Project::locate(Some(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/shop")))).unwrap();
        let (mut source, _) = crate::source::load(&project.sources().unwrap());
        let overview = source.pages.iter_mut().find(|e| e.decl.name.as_deref() == Some("Overview")).unwrap();
        overview.decl.blocks.push(json!({"type": "table", "id": "items", "model": "OrderItem", "columns": ["description", "order"]}));
        // The product's page, written over as the item's.
        let record = source.pages.iter_mut().find(|e| e.decl.resource.as_deref() == Some("Product") && e.decl.view.as_deref() == Some("record")).unwrap();
        record.decl.resource = Some("OrderItem".into());
        record.decl.blocks = vec![json!({"type": "details", "columns": ["order", "quantity"]})];
        let app = crate::app::from_source(&source).unwrap();
        // Each item, and where the link to its order goes.
        let linked = |who: &str| -> Vec<(u64, Value)> {
            let out = read(&app, "Overview", |s| s.who = Some(who.into()));
            let rows = out["blocks"]["items"]["data"]["rows"].as_array().unwrap();
            rows.iter().map(|r| (r["id"].as_u64().unwrap(), r["_links"]["order"].clone())).collect()
        };
        // An admin may open every order: each item links to its own.
        let admin = linked("1");
        let order_of = |item: u64| -> u64 {
            let to = admin.iter().find(|(id, _)| *id == item).and_then(|(_, to)| to.as_str()).unwrap();
            to.strip_prefix("/orders/").and_then(|id| id.parse().ok()).unwrap()
        };
        assert!(admin.iter().all(|(id, _)| order_of(*id) > 0), "{admin:?}");
        // A user who is neither is given the link where the order's page opens for them, and nothing where it does not.
        let alan = linked("3");
        assert!(alan.iter().any(|(_, to)| to.is_null()), "{alan:?}");
        for (id, to) in alan.iter().take(8) {
            let opens = read(&app, "Order.record", |s| (s.record, s.who) = (Some(order_of(*id)), Some("3".into())))["opens"] == true;
            assert_eq!(to.is_string(), opens, "item {id}: {to}");
        }
        // On the item's own page, its details link to its order where the user may open it.
        let (id, _) = alan.iter().find(|(_, to)| to.is_null()).unwrap();
        let out = read(&app, "OrderItem.record", |s| (s.record, s.who) = (Some(*id), Some("3".into())));
        assert_eq!(out["record"]["_links"], json!({"order": null}), "{}", out["record"]);
        let out = read(&app, "OrderItem.record", |s| (s.record, s.who) = (Some(*id), Some("1".into())));
        assert_eq!(out["record"]["_links"], json!({"order": format!("/orders/{}", order_of(*id))}), "{}", out["record"]);
    }

    #[test]
    fn a_tables_rows_are_downloaded_with_its_columns() {
        let mut app = shop();
        let at = app.pages.iter().position(|p| p.name == "Order.list").unwrap();
        let records = |app: &AppManifest| app.pages[at].blocks.iter().find(|b| b["id"] == "records").cloned().unwrap();
        // Each column, then the line under it, by its label and kind.
        let export = records(&app)["export"].clone();
        let keys: Vec<&Value> = export.as_array().unwrap().iter().map(|e| &e["key"]).collect();
        assert_eq!(keys, [&json!("number"), &json!("customer.email"), &json!("status"), &json!("customer.name"), &json!("total"), &json!("note"), &json!("created_at")]);
        assert_eq!(export[1], json!({"key": "customer.email", "label": "Customer email", "kind": "email"}));
        assert_eq!(export[4]["kind"], "money");
        // The controller answers for it, at a route of its own, with the file named for the table.
        let page = &app.pages[at];
        let place = crate::gen::pages::place(&app, page).unwrap();
        let routes = crate::gen::pages::routes(page, &place);
        assert!(routes.iter().any(|(verb, path, action, name)| verb == "get" && path == "orders/export/{block}" && action.ends_with("'indexExport']") && name == "orders.index.export"), "{routes:?}");
        let methods = crate::gen::pages::methods(&app, page, &place).methods.join("\n");
        assert!(methods.contains("public function indexExport(Request $request, string $block): StreamedResponse"), "{methods}");
        assert!(methods.contains("'records' => Blocks::export($this->indexRecordsQuery(), $request, $this->indexRecordsTable()),"), "{methods}");
        assert!(methods.contains("'customer.email' => ['Customer email', 'email'],") && methods.contains("'file' => 'orders',"), "{methods}");
        assert!(methods.contains("'records.export' => route('highlevel.orders.index.export', ['block' => 'records']),"), "{methods}");
        // A table that is not to be downloaded has none of it.
        let block = app.pages[at].blocks.iter_mut().find(|b| b["id"] == "records").unwrap();
        block["export"] = json!(false);
        let page = &app.pages[at];
        assert!(!crate::gen::pages::routes(page, &place).iter().any(|r| r.3.ends_with(".export")));
        let methods = crate::gen::pages::methods(&app, page, &place).methods.join("\n");
        assert!(!methods.contains("Export(") && !methods.contains("'exports'") && !methods.contains("records.export"), "{methods}");
    }

    #[test]
    fn records_are_made_from_a_file_on_their_own_list() {
        let mut app = shop();
        fn find(list: &[Value], id: &str) -> Option<Value> {
            list.iter().find_map(|b| if b["id"] == id { Some(b.clone()) } else { crate::pages::children(b).into_iter().find_map(|l| find(l, id)) })
        }
        let list = app.pages.iter().position(|p| p.name == "Order.list").unwrap();
        let record = app.pages.iter().position(|p| p.name == "Order.record").unwrap();
        // The model's own list takes a file, with the fields of its form for a new one.
        let import = find(&app.pages[list].blocks, "records").unwrap()["import"].clone();
        let names: Vec<&Value> = import["fields"].as_array().unwrap().iter().map(|f| &f["name"]).collect();
        assert_eq!(names, [&json!("number"), &json!("status"), &json!("total"), &json!("customer_id"), &json!("owner_id"), &json!("note")]);
        assert_eq!(import["fields"][3], json!({"name": "customer_id", "label": "Customer", "kind": "belongs_to", "required": true, "options": "Customer"}));
        // What belongs to a record does not, unless its table says so.
        assert_eq!(find(&app.pages[record].blocks, "items").unwrap()["import"], json!(false));

        let page = &app.pages[list];
        let place = crate::gen::pages::place(&app, page).unwrap();
        assert!(crate::gen::pages::routes(page, &place).iter().any(|(verb, path, _, name)| verb == "post" && path == "orders/import/{block}" && name == "orders.index.import"));
        let methods = crate::gen::pages::methods(&app, page, &place).methods.join("\n");
        assert!(methods.contains("'records.import' => Gate::allows('create', Order::class) ? route('highlevel.orders.index.import', ['block' => 'records']) : null,"), "{methods}");
        assert!(methods.contains("'records' => Blocks::import($request, $this->indexRecordsTable()),"), "{methods}");
        assert!(methods.contains("'request' => StoreOrderRequest::class,"), "{methods}");
        assert!(methods.contains("'customer_id' => ['Customer', 'belongs_to', [Customer::class, ['name', 'email']]],"), "{methods}");
        assert!(methods.contains("'status' => ['Status', 'enum', ['draft', 'paid', 'shipped']],"), "{methods}");

        // On a record's page, the record is given to every row.
        let at = app.pages[record].blocks.iter().position(|b| find(std::slice::from_ref(b), "items").is_some()).unwrap();
        fn set(b: &mut Value, id: &str, import: &Value) {
            if b["id"] == id {
                b["import"] = import.clone();
            }
            for key in ["blocks"] {
                if let Some(list) = b.get_mut(key).and_then(Value::as_array_mut) {
                    list.iter_mut().for_each(|c| set(c, id, import));
                }
            }
            if let Some(tabs) = b.get_mut("tabs").and_then(Value::as_array_mut) {
                for tab in tabs {
                    if let Some(list) = tab.get_mut("blocks").and_then(Value::as_array_mut) {
                        list.iter_mut().for_each(|c| set(c, id, import));
                    }
                }
            }
        }
        let fields = json!({"fields": [{"name": "description", "label": "Description", "kind": "text", "required": true}]});
        set(&mut app.pages[record].blocks[at], "items", &fields);
        let page = &app.pages[record];
        let place = crate::gen::pages::place(&app, page).unwrap();
        let methods = crate::gen::pages::methods(&app, page, &place).methods.join("\n");
        assert!(methods.contains("'given' => ['order_id' => $record->getKey()],"), "{methods}");
        assert!(methods.contains("'items' => Blocks::import($request, $this->showItemsTable($record)),"), "{methods}");
    }

    #[test]
    fn a_models_form_lays_out_every_form_of_it() {
        let mut app = shop();
        let form = crate::pages::form_of(&app, "Order", "update", None, None);
        let titles: Vec<&Value> = form["sections"].as_array().unwrap().iter().map(|s| &s["title"]).collect();
        assert_eq!(titles, [&json!("Order"), &json!("People"), &json!("Packing")]);
        assert_eq!(form["sections"][1]["fields"], json!(["customer_id", "owner_id"]));
        let field = |form: &Map<String, Value>, name: &str| form["fields"].as_array().unwrap().iter().find(|f| f["name"] == name).cloned().unwrap();
        // What the glossary says of a field is the line under it, unless the form says otherwise.
        assert_eq!(field(&form, "number")["help"], "The reference printed on the receipt.");
        assert_eq!(field(&form, "note")["help"], "Printed on the packing slip.");
        assert_eq!(field(&form, "note")["when"], json!({"status": ["paid", "shipped"]}));
        assert_eq!(field(&form, "total")["prefix"], "$");
        // Only a form for a new record offers another.
        assert!(form.get("another").is_none());
        assert_eq!(crate::pages::form_of(&app, "Order", "create", None, None)["another"], true);
        // A block that names its fields asks those, in its order, without sections.
        let only = crate::pages::form_of(&app, "Order", "update", Some(&["note".to_string(), "number".to_string()]), None);
        assert_eq!(only["fields"].as_array().unwrap().iter().map(|f| f["name"].clone()).collect::<Vec<_>>(), [json!("note"), json!("number")]);
        assert!(only.get("sections").is_none());
        // A field the requests take and the form leaves out still asked for, after the rest.
        let entry = app.forms.get_mut("Order").unwrap();
        entry["sections"][1]["fields"] = json!(["customer"]);
        let form = crate::pages::form_of(&app, "Order", "update", None, None);
        assert_eq!(form["sections"].as_array().unwrap().last().unwrap(), &json!({"fields": ["owner_id"]}));
        // A model without a form is asked for as its request lists it.
        let items = crate::pages::form_of(&app, "OrderItem", "create", None, Some("order"));
        assert!(items.get("sections").is_none());
        assert_eq!(items["fields"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn the_sample_records_are_many_recent_and_in_order() {
        let app = shop();
        let now = parse_date(NOW).unwrap();
        let world = sample(&app, now);
        let orders = world.rows("Order");
        assert_eq!(orders.len(), count_of(&app, "Order", SAMPLES));
        let made: Vec<i64> = orders.iter().map(|r| parse_date(r["created_at"].as_str().unwrap()).unwrap()).collect();
        assert!(made.windows(2).all(|w| w[0] <= w[1]), "ids follow when records were made");
        let recent = made.iter().filter(|at| **at > now - 30 * DAY).count();
        assert!(recent > orders.len() / 8, "{recent} of {} in the last 30 days", orders.len());
        // Every relation points to a record there is.
        for row in orders {
            let customer = row["customer"].as_u64().unwrap();
            assert!(world.get("Customer", customer).is_some(), "customer {customer}");
        }
        assert_eq!(sample(&app, now), world, "the same moment gives the same records");
    }
}
