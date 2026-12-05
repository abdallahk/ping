//! The app manifest: the whole app as plain data.
//!
//! `highlevel/state/app.json` holds the app as of the last `apply`, with all
//! defaults filled in and nothing left to work out. It is language-neutral.
//!
//! The manifest is a set of registries: one list for each kind of thing the
//! app has (models, observers, policies, events, listeners, jobs, commands,
//! notifications, services, actions, middleware, requests, resources,
//! controllers, routes, schedules). The
//! names are Laravel's own. Every entry has a name and says which domain it
//! is filed under. An emitter walks a registry and writes one class per entry.
//!
//! The spec is only the front end. Parsing and checking produce this
//! manifest; it is written as JSON and read back; and everything after that
//! (the schema, the migrations, the generated code, the stubs) is worked out
//! from what the JSON holds. An emitter never sees the spec.

use crate::ast::{Arg, Auth, FieldType, Literal, Overlap, Rule, RunMode, Spec, TypeRef};
use crate::names::{snake, studly, table_name, url_segment};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// Raised when the shape of the file changes, so an older tool can tell.
pub const FORMAT: u32 = 1;

/// The registries, in the order `highlevel registry` lists them.
pub const REGISTRIES: [&str; 16] = [
    "models",
    "observers",
    "policies",
    "events",
    "listeners",
    "jobs",
    "commands",
    "notifications",
    "services",
    "actions",
    "middleware",
    "requests",
    "resources",
    "controllers",
    "routes",
    "schedules",
];

#[derive(Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct AppManifest {
    pub format: u32,
    pub name: String,
    pub targets: Vec<String>,
    pub timezone: String,
    /// The infrastructure the app uses, by name, with its provider.
    pub primitives: BTreeMap<String, String>,
    /// Database connections by name, with their driver.
    pub connections: BTreeMap<String, String>,
    pub domains: Vec<String>,
    /// API versions and how each checks tokens.
    pub apis: Vec<ApiInfo>,

    // The registries.
    /// The data model: one model per entity in the spec.
    #[serde(rename = "models")]
    pub entities: Vec<EntityInfo>,
    /// What watches each model and announces its events.
    pub observers: Vec<ObserverInfo>,
    /// Who may do what to each entity.
    pub policies: Vec<PolicyInfo>,
    /// What the app announces.
    pub events: Vec<EventInfo>,
    /// What reacts to each event, by starting a job.
    pub listeners: Vec<ListenerInfo>,
    pub jobs: Vec<JobInfo>,
    /// What can be run by hand from the command line.
    pub commands: Vec<CommandInfo>,
    /// Messages sent to users. Empty until the spec has a way to declare one.
    pub notifications: Vec<NotificationInfo>,
    /// The functions that hold the app's own logic.
    pub services: Vec<ServiceInfo>,
    /// Operations written in the logic language. Empty until the spec has `action`.
    pub actions: Vec<ActionInfo>,
    /// What a request passes through before it reaches a controller.
    pub middleware: Vec<MiddlewareInfo>,
    /// The input each write endpoint accepts.
    pub requests: Vec<RequestInfo>,
    /// The shape of each API response.
    pub resources: Vec<ResourceInfo>,
    pub controllers: Vec<ControllerInfo>,
    /// The API as served: one entry per endpoint.
    pub routes: Vec<Route>,
    pub schedules: Vec<ScheduleInfo>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct EntityInfo {
    pub name: String,
    pub domain: Option<String>,
    pub connection: String,
    pub table: String,
    pub fields: Vec<FieldInfo>,
}

impl EntityInfo {
    /// The named connection the entity lives on; `None` is the default connection.
    pub fn named_connection(&self) -> Option<&str> {
        (self.connection != "default").then_some(self.connection.as_str())
    }

    pub fn field(&self, name: &str) -> Option<&FieldInfo> {
        self.fields.iter().find(|f| f.name == name)
    }
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct PolicyInfo {
    pub name: String,
    #[serde(rename = "model")]
    pub entity: String,
    pub domain: Option<String>,
    /// Who may do each operation: any one of the listed rules is enough.
    /// An operation that is absent is denied.
    pub rules: BTreeMap<String, Vec<Allow>>,
}

/// Something that happens to an entity, announced so that listeners can react.
#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct EventInfo {
    pub name: String,
    #[serde(rename = "model")]
    pub entity: String,
    pub domain: Option<String>,
    /// `created`, `updated` or `deleted`.
    pub on: String,
}

/// Starts a job when an event is announced.
#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct ListenerInfo {
    pub name: String,
    pub domain: Option<String>,
    pub event: String,
    pub job: String,
    pub run: String,
}

/// Watches one model and announces an event for each moment something listens to.
#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct ObserverInfo {
    pub name: String,
    #[serde(rename = "model")]
    pub entity: String,
    pub domain: Option<String>,
    /// The event announced at each moment: `created` to `OrderCreated`.
    pub announces: BTreeMap<String, String>,
}

/// A message sent to a user (planned).
#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct NotificationInfo {
    pub name: String,
    pub domain: Option<String>,
}

/// One way to be allowed an operation.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "who", rename_all = "snake_case")]
pub enum Allow {
    /// Anyone, signed in or not.
    Public,
    /// Any signed-in user.
    Authenticated,
    /// Users with this role.
    Role { role: String },
    /// The user this `-> User` field points to.
    Owner { field: String },
}

impl Allow {
    fn from_rule(rule: &Rule, out: &mut Vec<Allow>) {
        match rule {
            Rule::Public => out.push(Allow::Public),
            Rule::Authenticated => out.push(Allow::Authenticated),
            Rule::Role(role) => out.push(Allow::Role { role: role.clone() }),
            Rule::Owner(field, _) => out.push(Allow::Owner { field: field.clone() }),
            Rule::Or(rules) => rules.iter().for_each(|r| Allow::from_rule(r, out)),
        }
    }

    /// The rule as the spec writes it.
    pub fn text(&self) -> String {
        match self {
            Allow::Public => "public".into(),
            Allow::Authenticated => "authenticated".into(),
            Allow::Role { role } => format!("role({role})"),
            Allow::Owner { field } => format!("owner({field})"),
        }
    }
}

/// A whole rule as the spec writes it: `owner(owner) or role(admin)`.
pub fn rule_text(rule: &[Allow]) -> String {
    rule.iter().map(Allow::text).collect::<Vec<_>>().join(" or ")
}

/// True when the rule lets in someone who is not signed in.
pub fn allows_guests(rule: &[Allow]) -> bool {
    rule.contains(&Allow::Public)
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct ApiInfo {
    pub version: String,
    /// `token` or `none`.
    pub auth: String,
}

/// The validated input of one write endpoint.
#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct RequestInfo {
    pub name: String,
    pub api: String,
    #[serde(rename = "model")]
    pub entity: String,
    pub domain: Option<String>,
    /// `create` or `update`; also the policy operation that must allow it.
    pub operation: String,
    /// The entity fields it accepts, each checked by that field's own rules.
    pub fields: Vec<String>,
}

/// The shape of an entity in API responses.
#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct ResourceInfo {
    pub name: String,
    pub api: String,
    #[serde(rename = "model")]
    pub entity: String,
    pub domain: Option<String>,
    /// What a response exposes; `customer.name` reaches into a relation.
    pub fields: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct ControllerInfo {
    pub name: String,
    pub api: String,
    #[serde(rename = "model")]
    pub entity: String,
    pub domain: Option<String>,
    pub operations: Vec<String>,
    pub filters: Vec<String>,
    pub sorts: Vec<String>,
    /// The resource that shapes its responses.
    pub resource: String,
    /// The request that checks each write operation's input.
    pub requests: BTreeMap<String, String>,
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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Route {
    pub api: String,
    pub method: String,
    pub path: String,
    #[serde(rename = "model")]
    pub entity: String,
    pub operation: String,
    pub controller: String,
    /// The middleware registry entries it passes through, in order.
    pub middleware: Vec<String>,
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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ParamInfo {
    pub name: String,
    /// A scalar type or an entity name.
    #[serde(rename = "type")]
    pub kind: String,
    pub optional: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TypeInfo {
    /// A scalar type or an entity name.
    #[serde(rename = "type")]
    pub kind: String,
    pub optional: bool,
}

impl TypeInfo {
    fn of(ty: &TypeRef) -> TypeInfo {
        let mut whole = ty.describe();
        if ty.optional {
            whole.pop();
        }
        TypeInfo { kind: whole, optional: ty.optional }
    }

    /// The type as the spec writes it: `Order`, `integer?`.
    pub fn text(&self) -> String {
        format!("{}{}", self.kind, if self.optional { "?" } else { "" })
    }
}

impl ParamInfo {
    pub fn ty(&self) -> TypeInfo {
        TypeInfo { kind: self.kind.clone(), optional: self.optional }
    }
}

/// One function call a job makes.
#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct StepInfo {
    pub function: String,
    pub args: Vec<ArgInfo>,
}

/// An argument: one of the job's own parameters, or a fixed value.
#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ArgInfo {
    Param(String),
    Value(Value),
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
    pub steps: Vec<StepInfo>,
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

/// A way to run a job by hand.
#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct CommandInfo {
    pub name: String,
    pub domain: Option<String>,
    /// What is typed to run it: `job:prune-drafts`.
    pub signature: String,
    pub job: String,
}

/// An operation written in the logic language (v0.2).
#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct ActionInfo {
    pub name: String,
    pub domain: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct MiddlewareInfo {
    pub name: String,
    /// What it does to a request.
    pub does: String,
}

/// A function that holds the app's own logic.
#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct ServiceInfo {
    pub name: String,
    /// `native`: written by hand in each target language, in `highlevel/native/`.
    pub kind: String,
    pub params: Vec<ParamInfo>,
    pub returns: Option<TypeInfo>,
    /// The primitives it needs.
    pub uses: Vec<String>,
}

impl AppManifest {
    pub fn entity(&self, name: &str) -> Option<&EntityInfo> {
        self.entities.iter().find(|e| e.name == name)
    }

    pub fn job(&self, name: &str) -> Option<&JobInfo> {
        self.jobs.iter().find(|j| j.name == name)
    }

    /// The named connection an entity lives on; `None` is the default connection.
    pub fn connection_of(&self, entity: &str) -> Option<&str> {
        self.entity(entity)?.named_connection()
    }

    /// Connections other than the app's default one, as (name, driver).
    pub fn named_connections(&self) -> Vec<(&str, &str)> {
        self.connections
            .iter()
            .filter(|(name, _)| name.as_str() != "default")
            .map(|(name, driver)| (name.as_str(), driver.as_str()))
            .collect()
    }

    pub fn event(&self, name: &str) -> Option<&EventInfo> {
        self.events.iter().find(|e| e.name == name)
    }

    /// The observer that watches an entity, when anything listens to it.
    pub fn observer_of(&self, entity: &str) -> Option<&ObserverInfo> {
        self.observers.iter().find(|o| o.entity == entity)
    }

    /// True when any policy rule refers to a role, which needs a `role` column on users.
    pub fn uses_roles(&self) -> bool {
        self.policies
            .iter()
            .any(|p| p.rules.values().flatten().any(|a| matches!(a, Allow::Role { .. })))
    }

    /// One registry as (name, what it is) rows, for listing.
    pub fn registry(&self, kind: &str) -> Option<Vec<RegistryRow>> {
        let row = |name: &str, domain: &Option<String>, about: String| RegistryRow {
            name: name.to_string(),
            domain: domain.clone(),
            about,
        };
        let versioned = |api: &str, name: &str| format!("{api}/{name}");
        Some(match kind {
            "models" => self
                .entities
                .iter()
                .map(|e| row(&e.name, &e.domain, format!("table {}, {} fields", e.table, e.fields.len())))
                .collect(),
            "policies" => self
                .policies
                .iter()
                .map(|p| {
                    let ops: Vec<&str> = p.rules.keys().map(String::as_str).collect();
                    row(&p.name, &p.domain, format!("{}: {}", p.entity, ops.join(", ")))
                })
                .collect(),
            "observers" => self
                .observers
                .iter()
                .map(|o| {
                    let moments: Vec<&str> = o.announces.keys().map(String::as_str).collect();
                    row(&o.name, &o.domain, format!("{}: {}", o.entity, moments.join(", ")))
                })
                .collect(),
            "events" => self
                .events
                .iter()
                .map(|e| row(&e.name, &e.domain, format!("{} {}", e.entity, e.on)))
                .collect(),
            "listeners" => self
                .listeners
                .iter()
                .map(|l| row(&l.name, &l.domain, format!("{} -> job {}, {}", l.event, l.job, l.run)))
                .collect(),
            "notifications" => self.notifications.iter().map(|n| row(&n.name, &n.domain, String::new())).collect(),
            "jobs" => self
                .jobs
                .iter()
                .map(|j| {
                    let steps: Vec<&str> = j.steps.iter().map(|s| s.function.as_str()).collect();
                    row(&j.name, &j.domain, format!("{}, does {}", j.run, steps.join(", ")))
                })
                .collect(),
            "commands" => self
                .commands
                .iter()
                .map(|c| row(&c.name, &c.domain, format!("{} runs job {}", c.signature, c.job)))
                .collect(),
            "actions" => self.actions.iter().map(|a| row(&a.name, &a.domain, String::new())).collect(),
            "middleware" => self.middleware.iter().map(|m| row(&m.name, &None, m.does.clone())).collect(),
            "services" => self
                .services
                .iter()
                .map(|s| {
                    let params: Vec<String> =
                        s.params.iter().map(|p| format!("{}: {}", p.name, p.ty().text())).collect();
                    let returns = s.returns.as_ref().map(|t| format!(" -> {}", t.text())).unwrap_or_default();
                    row(&s.name, &None, format!("{} fn({}){returns}", s.kind, params.join(", ")))
                })
                .collect(),
            "requests" => self
                .requests
                .iter()
                .map(|r| row(&versioned(&r.api, &r.name), &r.domain, format!("{} {}", r.operation, r.entity)))
                .collect(),
            "resources" => self
                .resources
                .iter()
                .map(|r| row(&versioned(&r.api, &r.name), &r.domain, format!("{}: {}", r.entity, r.fields.join(", "))))
                .collect(),
            "controllers" => self
                .controllers
                .iter()
                .map(|c| row(&versioned(&c.api, &c.name), &c.domain, format!("{}: {}", c.entity, c.operations.join(", "))))
                .collect(),
            "routes" => self
                .routes
                .iter()
                .map(|r| row(&format!("{} {}", r.method, r.path), &None, format!("{} {}, {}", r.operation, r.entity, r.allowed)))
                .collect(),
            "schedules" => self
                .schedules
                .iter()
                .map(|s| row(&s.when, &None, format!("job {}, {}", s.job, s.run)))
                .collect(),
            _ => return None,
        })
    }

    /// The manifest as it is stored.
    pub fn to_json(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map(|s| s + "\n").map_err(|e| e.to_string())
    }

    /// Read a stored manifest, refusing one written by a newer version.
    pub fn from_json(text: &str) -> Result<AppManifest, String> {
        let app: AppManifest = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if app.format > FORMAT {
            return Err(format!(
                "it is in format {}, and this version of Highlevel reads up to format {FORMAT}. Use a newer Highlevel.",
                app.format
            ));
        }
        Ok(app)
    }
}

/// One line of a registry listing.
#[derive(Debug, Serialize)]
pub struct RegistryRow {
    pub name: String,
    pub domain: Option<String>,
    pub about: String,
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
    list.iter()
        .map(|p| {
            let ty = TypeInfo::of(&p.ty);
            ParamInfo { name: p.name.clone(), kind: ty.kind, optional: ty.optional }
        })
        .collect()
}

/// The manifest for a spec, exactly as its JSON holds it.
///
/// The built manifest is written out and read back before anything uses it,
/// so nothing downstream can depend on something the JSON does not carry.
pub fn from_spec(spec: &Spec) -> Result<AppManifest, String> {
    AppManifest::from_json(&build(spec).to_json()?)
}

fn build(spec: &Spec) -> AppManifest {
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

    let entities: Vec<EntityInfo> = spec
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
        })
        .collect();

    let policies: Vec<PolicyInfo> = spec
        .entities
        .iter()
        .map(|e| PolicyInfo {
            name: format!("{}Policy", e.name),
            entity: e.name.clone(),
            domain: e.domain.clone(),
            rules: e
                .policy
                .iter()
                .flat_map(|p| {
                    let mut rule = Vec::new();
                    Allow::from_rule(&p.rule, &mut rule);
                    p.ops.iter().map(move |(op, _)| (op.clone(), rule.clone()))
                })
                .collect(),
        })
        .collect();

    // A hook is an event the model's observer announces, and a listener that
    // starts the job. Hooks on the same entity and moment share one event.
    let mut events: Vec<EventInfo> = Vec::new();
    let mut listeners: Vec<ListenerInfo> = Vec::new();
    let mut observers: Vec<ObserverInfo> = Vec::new();
    for e in &spec.entities {
        let mut announces = BTreeMap::new();
        for h in &e.hooks {
            let event = format!("{}{}", e.name, studly(&h.event));
            if !events.iter().any(|ev| ev.name == event) {
                events.push(EventInfo {
                    name: event.clone(),
                    entity: e.name.clone(),
                    domain: e.domain.clone(),
                    on: h.event.clone(),
                });
            }
            announces.insert(h.event.clone(), event.clone());
            let name = format!("{}On{event}", h.job);
            if !listeners.iter().any(|l| l.name == name) {
                listeners.push(ListenerInfo {
                    name,
                    domain: e.domain.clone(),
                    event,
                    job: h.job.clone(),
                    run: run_mode(h.mode, spec, &h.job),
                });
            }
        }
        if !announces.is_empty() {
            observers.push(ObserverInfo {
                name: format!("{}Observer", e.name),
                entity: e.name.clone(),
                domain: e.domain.clone(),
                announces,
            });
        }
    }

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
                .map(|s| StepInfo {
                    function: s.func.clone(),
                    args: s
                        .args
                        .iter()
                        .map(|a| match a {
                            Arg::Ident(name, _) => ArgInfo::Param(name.clone()),
                            Arg::Lit(lit, _) => ArgInfo::Value(literal(lit)),
                        })
                        .collect(),
                })
                .collect(),
        })
        .collect();

    // A job that takes nothing can be run by hand.
    let commands = spec
        .jobs
        .iter()
        .filter(|j| j.params.is_empty())
        .map(|j| CommandInfo {
            name: format!("Run{}", j.name),
            domain: j.domain.clone(),
            signature: format!("job:{}", snake(&j.name).replace('_', "-")),
            job: j.name.clone(),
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

    let services = spec
        .natives
        .iter()
        .map(|n| ServiceInfo {
            name: n.name.clone(),
            kind: "native".to_string(),
            params: params(&n.params),
            returns: n.ret.as_ref().map(TypeInfo::of),
            uses: n.uses.iter().map(|(u, _)| u.clone()).collect(),
        })
        .collect();

    let apis: Vec<ApiInfo> = spec
        .apis
        .iter()
        .map(|a| ApiInfo {
            version: a.version.clone(),
            auth: if a.auth == Auth::Token { "token" } else { "none" }.to_string(),
        })
        .collect();

    let (mut requests, mut resources, mut controllers) = (Vec::new(), Vec::new(), Vec::new());
    for a in &spec.apis {
        for r in &a.resources {
            let Some(e) = entities.iter().find(|e| e.name == r.entity) else { continue };
            let operations = r.ops();
            let resource = format!("{}Resource", e.name);
            let mut writes = BTreeMap::new();
            for (op, prefix) in [("create", "Store"), ("update", "Update")] {
                if !operations.iter().any(|o| o == op) {
                    continue;
                }
                let name = format!("{prefix}{}Request", e.name);
                requests.push(RequestInfo {
                    name: name.clone(),
                    api: a.version.clone(),
                    entity: e.name.clone(),
                    domain: e.domain.clone(),
                    operation: op.to_string(),
                    fields: e.fields.iter().filter(|f| f.column.is_some()).map(|f| f.name.clone()).collect(),
                });
                writes.insert(op.to_string(), name);
            }
            resources.push(ResourceInfo {
                name: resource.clone(),
                api: a.version.clone(),
                entity: e.name.clone(),
                domain: e.domain.clone(),
                fields: r.fields.iter().map(|f| f.parts.join(".")).collect(),
            });
            controllers.push(ControllerInfo {
                name: format!("{}Controller", e.name),
                api: a.version.clone(),
                entity: e.name.clone(),
                domain: e.domain.clone(),
                operations,
                filters: r.filters.iter().map(|(f, _)| f.clone()).collect(),
                sorts: r.sorts.iter().map(|(s, _)| s.clone()).collect(),
                resource,
                requests: writes,
            });
        }
    }
    let routes = routes(&apis, &controllers, &resources, &policies);
    let mut middleware = Vec::new();
    for (name, does) in [
        (FORCE_JSON, "answers in JSON, errors included"),
        (OPTIONAL_AUTH, "lets guests in; a token that is sent still identifies the caller"),
    ] {
        if routes.iter().any(|r| r.middleware.iter().any(|m| m == name)) {
            middleware.push(MiddlewareInfo { name: name.to_string(), does: does.to_string() });
        }
    }

    AppManifest {
        format: FORMAT,
        name: spec.app.as_ref().map(|a| a.name.clone()).unwrap_or_default(),
        targets: spec.targets(),
        timezone,
        primitives,
        connections,
        domains: spec.domains().into_iter().map(str::to_string).collect(),
        apis,
        entities,
        observers,
        policies,
        events,
        listeners,
        jobs,
        commands,
        notifications: Vec::new(),
        services,
        actions: Vec::new(),
        middleware,
        requests,
        resources,
        controllers,
        routes,
        schedules,
    }
}

/// A trigger may override the job's own run mode.
fn run_mode(mode: Option<RunMode>, spec: &Spec, job: &str) -> String {
    mode.or(spec.job(job).map(|j| j.mode)).unwrap_or(RunMode::Async).name().to_string()
}

pub const FORCE_JSON: &str = "ForceJson";
pub const OPTIONAL_AUTH: &str = "OptionalAuth";

/// Every endpoint, in the order the API declares them.
fn routes(
    apis: &[ApiInfo],
    controllers: &[ControllerInfo],
    resources: &[ResourceInfo],
    policies: &[PolicyInfo],
) -> Vec<Route> {
    let mut out = Vec::new();
    for api in apis {
        for c in controllers.iter().filter(|c| c.api == api.version) {
            let fields = resources
                .iter()
                .find(|r| r.api == c.api && r.name == c.resource)
                .map(|r| r.fields.clone())
                .unwrap_or_default();
            let rules = policies.iter().find(|p| p.entity == c.entity);
            let base = format!("/api/{}/{}", api.version, url_segment(&c.entity));
            for op in &c.operations {
                let (method, path) = match op.as_str() {
                    "list" => ("GET", base.clone()),
                    "show" => ("GET", format!("{base}/{{id}}")),
                    "create" => ("POST", base.clone()),
                    "update" => ("PATCH", format!("{base}/{{id}}")),
                    _ => ("DELETE", format!("{base}/{{id}}")),
                };
                let rule = rules.and_then(|p| p.rules.get(op));
                let auth = if api.auth == "none" {
                    "none"
                } else if rule.is_some_and(|r| allows_guests(r)) {
                    "optional"
                } else {
                    "token"
                };
                let list = op == "list";
                let mut middleware = vec![FORCE_JSON.to_string()];
                if auth == "optional" {
                    middleware.push(OPTIONAL_AUTH.to_string());
                }
                out.push(Route {
                    api: api.version.clone(),
                    method: method.to_string(),
                    path,
                    entity: c.entity.clone(),
                    operation: op.clone(),
                    controller: c.name.clone(),
                    middleware,
                    auth: auth.to_string(),
                    allowed: rule.map(|r| rule_text(r)).unwrap_or_else(|| "nobody".into()),
                    fields: if op == "delete" { Vec::new() } else { fields.clone() },
                    filters: if list { c.filters.clone() } else { Vec::new() },
                    sorts: if list { c.sorts.clone() } else { Vec::new() },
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
    use crate::diag::Sources;
    use crate::parser::parse;

    const SPEC: &str = "app shop\nprimitives\n  db sqlite\n  queue database\ndomain Sales\nentity Order\n  number text unique\n  total money = 0\n  owner -> User\n  policy\n    list: public\n    create: owner(owner) or role(admin)\n  on created -> job Bill\nnative fn bill(order: Order) -> integer?\njob Bill(order: Order)\n  do bill(order)\njob Sweep\n  do sweep(7, true)\nnative fn sweep(days: integer, hard: boolean)\napi v1\n  auth token\n  resource Order\n    only list, create\n    fields id, number, owner.name\n";

    fn built() -> AppManifest {
        let mut sources = Sources::new();
        sources.insert("test.hl".into(), SPEC.into());
        let (spec, diags) = parse(&sources);
        assert!(diags.is_empty(), "syntax: {diags:?}");
        build(&spec)
    }

    #[test]
    fn the_json_holds_everything_the_manifest_does() {
        let app = built();
        let stored = app.to_json().unwrap();
        assert_eq!(AppManifest::from_json(&stored).unwrap(), app);
        // Every registry is present in the file, including the empty ones.
        let value: Value = serde_json::from_str(&stored).unwrap();
        for registry in REGISTRIES {
            assert!(value[registry].is_array(), "{registry}");
            assert!(app.registry(registry).is_some(), "{registry}");
        }
    }

    #[test]
    fn a_hook_becomes_an_observer_an_event_and_a_listener() {
        let app = built();
        assert_eq!(app.observers[0].announces["created"], "OrderCreated");
        assert_eq!((app.events[0].name.as_str(), app.events[0].on.as_str()), ("OrderCreated", "created"));
        let listener = &app.listeners[0];
        assert_eq!(listener.name, "BillOnOrderCreated");
        assert_eq!((listener.event.as_str(), listener.job.as_str(), listener.run.as_str()), ("OrderCreated", "Bill", "async"));
        assert_eq!(listener.domain.as_deref(), Some("Sales"));
    }

    #[test]
    fn registries_name_what_each_endpoint_uses() {
        let app = built();
        // Only a job that takes nothing can be run by hand.
        let commands: Vec<&str> = app.commands.iter().map(|c| c.signature.as_str()).collect();
        assert_eq!(commands, ["job:sweep"]);
        let controller = &app.controllers[0];
        assert_eq!(controller.resource, "OrderResource");
        assert_eq!(controller.requests["create"], "StoreOrderRequest");
        assert!(!controller.requests.contains_key("update"));
        // `list: public` lets guests in, so that route alone passes through OptionalAuth.
        let list = app.routes.iter().find(|r| r.operation == "list").unwrap();
        let create = app.routes.iter().find(|r| r.operation == "create").unwrap();
        assert_eq!(list.middleware, ["ForceJson", "OptionalAuth"]);
        assert_eq!(create.middleware, ["ForceJson"]);
        assert_eq!((list.auth.as_str(), create.auth.as_str()), ("optional", "token"));
        let names: Vec<&str> = app.middleware.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["ForceJson", "OptionalAuth"]);
        assert!(app.uses_roles());
    }

    #[test]
    fn a_newer_format_is_refused() {
        let mut app = built();
        app.format = FORMAT + 1;
        assert!(AppManifest::from_json(&app.to_json().unwrap()).is_err());
    }

    fn route(method: &str, fields: &[&str], allowed: &str, auth: &str) -> Route {
        Route {
            api: "v1".into(),
            method: method.into(),
            path: "/api/v1/orders".into(),
            entity: "Order".into(),
            operation: "list".into(),
            controller: "OrderController".into(),
            middleware: Vec::new(),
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
