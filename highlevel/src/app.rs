//! The app manifest: the whole app as plain data.
//!
//! `highlevel/state/app.json` holds the app as of the last `apply`: every
//! entity, route, job, schedule and native function, with all defaults filled
//! in and nothing left to work out. It is language-neutral, so anything that
//! needs to know what the app is can read it without parsing the spec, and
//! the next `plan` compares against it to see what changed.

use crate::ast::{Auth, FieldType, Literal, Overlap, RunMode, Spec};
use crate::names::{table_name, url_segment};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// Raised when the shape of the file changes, so an older tool can tell.
pub const FORMAT: u32 = 1;

#[derive(Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct AppManifest {
    pub format: u32,
    pub name: String,
    pub targets: Vec<String>,
    pub timezone: String,
    /// Services the app uses, by name, with their provider.
    pub primitives: BTreeMap<String, String>,
    /// Database connections by name, with their driver.
    pub connections: BTreeMap<String, String>,
    pub domains: Vec<String>,
    pub entities: Vec<EntityInfo>,
    pub routes: Vec<Route>,
    pub jobs: Vec<JobInfo>,
    pub schedules: Vec<ScheduleInfo>,
    pub native_functions: Vec<NativeInfo>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct EntityInfo {
    pub name: String,
    pub domain: Option<String>,
    pub connection: String,
    pub table: String,
    pub fields: Vec<FieldInfo>,
    /// Who may do each operation. An operation that is absent is denied.
    pub policy: BTreeMap<String, String>,
    pub hooks: Vec<HookInfo>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct FieldInfo {
    pub name: String,
    /// A scalar type, `enum`, `belongs_to` or `has_many`.
    #[serde(rename = "type")]
    pub kind: String,
    /// The database column; absent for `has_many`.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub column: Option<String>,
    /// The entity a relation points to.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub target: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub values: Vec<String>,
    pub optional: bool,
    pub unique: bool,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub min: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub max: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub default: Option<Value>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct HookInfo {
    pub event: String,
    pub job: String,
    pub run: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Route {
    pub api: String,
    pub method: String,
    pub path: String,
    pub entity: String,
    pub operation: String,
    /// `token`: a token is required. `optional`: guests are let in, and a
    /// token that is sent still identifies the caller. `none`: no token check.
    pub auth: String,
    /// The policy rule that decides who may call it.
    pub allowed: String,
    /// What a response exposes (list, show, create, update).
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub fields: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub filters: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub sorts: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct ParamInfo {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct JobInfo {
    pub name: String,
    pub domain: Option<String>,
    pub params: Vec<ParamInfo>,
    pub run: String,
    pub queue: Option<String>,
    pub retries: u32,
    pub timeout: Option<u32>,
    /// The function calls the job makes, in order.
    pub steps: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct ScheduleInfo {
    pub when: String,
    pub cron: String,
    pub job: String,
    pub run: String,
    pub timezone: String,
    pub overlap: String,
    pub servers: String,
    pub paused: bool,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct NativeInfo {
    pub name: String,
    pub params: Vec<ParamInfo>,
    pub returns: Option<String>,
    pub uses: Vec<String>,
}

fn literal(lit: &Literal) -> Value {
    match lit {
        Literal::Num(n) => n
            .parse::<i64>()
            .map(Value::from)
            .or_else(|_| n.parse::<f64>().map(Value::from))
            .unwrap_or_else(|_| Value::from(n.as_str())),
        Literal::Str(s) | Literal::Ident(s) => Value::from(s.as_str()),
        Literal::Bool(b) => Value::from(*b),
    }
}

fn params(list: &[crate::ast::Param]) -> Vec<ParamInfo> {
    list.iter().map(|p| ParamInfo { name: p.name.clone(), kind: p.ty.describe() }).collect()
}

pub fn build(spec: &Spec) -> AppManifest {
    let timezone =
        spec.app.as_ref().and_then(|a| a.timezone.clone()).unwrap_or_else(|| "UTC".to_string());
    let mut primitives = BTreeMap::new();
    let mut connections = BTreeMap::new();
    for p in &spec.primitives {
        if p.name == "db" {
            connections
                .insert(p.connection.clone().unwrap_or_else(|| "default".into()), p.provider.clone());
        } else {
            primitives.insert(p.name.clone(), p.provider.clone());
        }
    }

    let entities = spec
        .entities
        .iter()
        .map(|e| EntityInfo {
            name: e.name.clone(),
            domain: e.domain.clone(),
            connection: e.connection.as_ref().map(|(c, _)| c.clone()).unwrap_or_else(|| "default".into()),
            table: table_name(&e.name),
            fields: e
                .fields
                .iter()
                .map(|f| {
                    let (kind, target, values) = match &f.ty {
                        FieldType::Scalar(s) => (s.name().to_string(), None, Vec::new()),
                        FieldType::Enum(values) => ("enum".to_string(), None, values.clone()),
                        FieldType::BelongsTo(t) => ("belongs_to".to_string(), Some(t.clone()), Vec::new()),
                        FieldType::HasMany(t) => ("has_many".to_string(), Some(t.clone()), Vec::new()),
                        FieldType::Unknown(t) => (t.clone(), None, Vec::new()),
                    };
                    FieldInfo {
                        name: f.name.clone(),
                        kind,
                        column: f.column(),
                        target,
                        values,
                        optional: f.optional,
                        unique: f.unique,
                        min: f.min.as_ref().map(|(n, _)| n.clone()),
                        max: f.max.as_ref().map(|(n, _)| n.clone()),
                        default: f.default.as_ref().map(|(lit, _)| literal(lit)),
                    }
                })
                .collect(),
            policy: e
                .policy
                .iter()
                .flat_map(|p| p.ops.iter().map(|(op, _)| (op.clone(), p.rule.text())))
                .collect(),
            hooks: e
                .hooks
                .iter()
                .map(|h| HookInfo {
                    event: h.event.clone(),
                    job: h.job.clone(),
                    run: run_mode(h.mode, spec, &h.job),
                })
                .collect(),
        })
        .collect();

    let jobs = spec
        .jobs
        .iter()
        .map(|j| JobInfo {
            name: j.name.clone(),
            domain: j.domain.clone(),
            params: params(&j.params),
            run: j.mode.name().to_string(),
            queue: j.queue.clone(),
            retries: j.retries,
            timeout: j.timeout.as_ref().map(|(t, _)| *t),
            steps: j
                .steps
                .iter()
                .map(|s| {
                    let args: Vec<String> = s
                        .args
                        .iter()
                        .map(|a| match a {
                            crate::ast::Arg::Ident(name, _) => name.clone(),
                            crate::ast::Arg::Lit(lit, _) => literal(lit).to_string(),
                        })
                        .collect();
                    format!("{}({})", s.func, args.join(", "))
                })
                .collect(),
        })
        .collect();

    let schedules = spec
        .schedules
        .iter()
        .map(|s| ScheduleInfo {
            when: s.text.trim().to_string(),
            cron: s.cron.clone(),
            job: s.job.clone(),
            run: run_mode(s.mode, spec, &s.job),
            timezone: s.timezone.clone().unwrap_or_else(|| timezone.clone()),
            overlap: if s.overlap == Overlap::Skip { "skip" } else { "allow" }.to_string(),
            servers: if s.one_server { "one" } else { "all" }.to_string(),
            paused: s.paused,
        })
        .collect();

    let native_functions = spec
        .natives
        .iter()
        .map(|n| NativeInfo {
            name: n.name.clone(),
            params: params(&n.params),
            returns: n.ret.as_ref().map(|r| r.describe()),
            uses: n.uses.iter().map(|(u, _)| u.clone()).collect(),
        })
        .collect();

    AppManifest {
        format: FORMAT,
        name: spec.app.as_ref().map(|a| a.name.clone()).unwrap_or_default(),
        targets: spec.targets(),
        timezone,
        primitives,
        connections,
        domains: spec.domains().into_iter().map(str::to_string).collect(),
        entities,
        routes: routes(spec),
        jobs,
        schedules,
        native_functions,
    }
}

/// A trigger may override the job's own run mode.
fn run_mode(mode: Option<RunMode>, spec: &Spec, job: &str) -> String {
    mode.or(spec.job(job).map(|j| j.mode)).unwrap_or(RunMode::Async).name().to_string()
}

/// Every endpoint the spec defines, in the order the spec declares them.
pub fn routes(spec: &Spec) -> Vec<Route> {
    let mut out = Vec::new();
    for api in &spec.apis {
        for res in &api.resources {
            let Some(e) = spec.entity(&res.entity) else { continue };
            let base = format!("/api/{}/{}", api.version, url_segment(&res.entity));
            for op in res.ops() {
                let (method, path) = match op.as_str() {
                    "list" => ("GET", base.clone()),
                    "show" => ("GET", format!("{base}/{{id}}")),
                    "create" => ("POST", base.clone()),
                    "update" => ("PATCH", format!("{base}/{{id}}")),
                    _ => ("DELETE", format!("{base}/{{id}}")),
                };
                let rule = e.rule_for(&op);
                let auth = match api.auth {
                    Auth::None => "none",
                    Auth::Token if rule.is_some_and(|r| r.allows_guests()) => "optional",
                    Auth::Token => "token",
                };
                let list = op == "list";
                out.push(Route {
                    api: api.version.clone(),
                    method: method.to_string(),
                    path,
                    entity: res.entity.clone(),
                    allowed: rule.map(|r| r.text()).unwrap_or_else(|| "nobody".into()),
                    auth: auth.to_string(),
                    fields: if op == "delete" {
                        Vec::new()
                    } else {
                        res.fields.iter().map(|f| f.parts.join(".")).collect()
                    },
                    filters: if list { res.filters.iter().map(|(f, _)| f.clone()).collect() } else { Vec::new() },
                    sorts: if list { res.sorts.iter().map(|(s, _)| s.clone()).collect() } else { Vec::new() },
                    operation: op,
                });
            }
        }
    }
    out
}

/// One difference between the API as applied and the API the spec now defines.
#[derive(Debug, Serialize)]
pub struct ApiChange {
    pub text: String,
    /// A client written against the applied API would stop working.
    pub breaking: bool,
}

pub fn api_changes(old: &[Route], new: &[Route]) -> Vec<ApiChange> {
    let key = |r: &Route| format!("{} {}", r.method, r.path);
    let mut out = Vec::new();
    for before in old {
        let name = key(before);
        let Some(after) = new.iter().find(|r| key(r) == name) else {
            out.push(ApiChange { text: format!("remove {name}"), breaking: true });
            continue;
        };
        // Something a client could rely on going away is breaking; additions are not.
        for (what, was, is) in [
            ("field", &before.fields, &after.fields),
            ("filter", &before.filters, &after.filters),
            ("sort", &before.sorts, &after.sorts),
        ] {
            for item in was.iter().filter(|i| !is.contains(i)) {
                out.push(ApiChange { text: format!("{name}: remove {what} `{item}`"), breaking: true });
            }
            for item in is.iter().filter(|i| !was.contains(i)) {
                out.push(ApiChange { text: format!("{name}: add {what} `{item}`"), breaking: false });
            }
        }
        if before.allowed != after.allowed {
            out.push(ApiChange {
                text: format!("{name}: allowed changes from `{}` to `{}`", before.allowed, after.allowed),
                // Guests who could call it without a token no longer can.
                breaking: before.auth != "token" && after.auth == "token",
            });
        }
    }
    for after in new {
        if !old.iter().any(|r| key(r) == key(after)) {
            out.push(ApiChange { text: format!("add {}", key(after)), breaking: false });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route(method: &str, fields: &[&str], allowed: &str, auth: &str) -> Route {
        Route {
            api: "v1".into(),
            method: method.into(),
            path: "/api/v1/orders".into(),
            entity: "Order".into(),
            operation: "list".into(),
            auth: auth.into(),
            allowed: allowed.into(),
            fields: fields.iter().map(|f| f.to_string()).collect(),
            filters: Vec::new(),
            sorts: Vec::new(),
        }
    }

    #[test]
    fn removals_are_breaking_and_additions_are_not() {
        let old = [route("GET", &["id", "note"], "public", "optional"), route("POST", &[], "authenticated", "token")];
        let new = [route("GET", &["id", "total"], "authenticated", "token"), route("DELETE", &[], "role(admin)", "token")];
        let changes = api_changes(&old, &new);
        let breaking: Vec<&str> = changes.iter().filter(|c| c.breaking).map(|c| c.text.as_str()).collect();
        let safe: Vec<&str> = changes.iter().filter(|c| !c.breaking).map(|c| c.text.as_str()).collect();
        assert_eq!(
            breaking,
            [
                "GET /api/v1/orders: remove field `note`",
                "GET /api/v1/orders: allowed changes from `public` to `authenticated`",
                "remove POST /api/v1/orders",
            ]
        );
        assert_eq!(safe, ["GET /api/v1/orders: add field `total`", "add DELETE /api/v1/orders"]);
    }
}
