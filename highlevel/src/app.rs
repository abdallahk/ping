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
//! The source is JSON too: the entries in `highlevel/`, written in a short
//! form. Reading and checking them produces this manifest; it is written as
//! JSON and read back; and everything after that (the schema, the
//! migrations, the generated code, the stubs) is worked out from what the
//! JSON holds. An emitter never sees the source files.

use crate::check::parse_who;
use crate::logic::{self, Part, Step};
use crate::names::{table_name, url_segment};
use crate::source::Source;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// Raised when the shape of the file changes, so an older tool can tell.
pub const FORMAT: u32 = 2;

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
    /// The app's own pages and their design tokens, when it has them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui: Option<UiInfo>,

    // The registries.
    /// The data model: one per model entry.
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
    /// Messages sent to users. Empty until there is an entry kind for them.
    pub notifications: Vec<NotificationInfo>,
    /// The functions that hold the app's own logic.
    pub services: Vec<ServiceInfo>,
    /// Reusable lists of steps. Empty until there is an entry kind for them.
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
    /// The app's pages, each made of blocks: every view of every model the
    /// pages are drawn from, and the custom ones.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pages: Vec<crate::pages::PageInfo>,
    /// What things mean, keyed by entry name, `Model.field` or `Job.<step>`.
    /// Emitters write these as docblocks and comments.
    #[serde(default)]
    pub glossary: BTreeMap<String, String>,
    /// How each model's records are asked for, by model: its `form` entry.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub forms: BTreeMap<String, Value>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct EntityInfo {
    pub name: String,
    /// The name it had before, so that its table is renamed and keeps its rows.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub was: Option<String>,
    pub domain: Option<String>,
    pub connection: String,
    pub table: String,
    pub fields: Vec<FieldInfo>,
    /// The text fields a search looks in (Laravel Scout).
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub searchable: Vec<String>,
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
#[serde(deny_unknown_fields)]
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

/// A message sent to a record that can be written to: a user, or any model
/// with an email address.
#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct NotificationInfo {
    pub name: String,
    pub domain: Option<String>,
    /// The model that is notified.
    pub to: String,
    pub params: Vec<ParamInfo>,
    /// `mail`, `database`.
    pub via: Vec<String>,
    /// The mail: its subject, its paragraphs and its button.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub subject: Vec<Part>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub lines: Vec<Vec<Part>>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub action: Option<LinkInfo>,
    /// What the database channel stores.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub data: Vec<logic::Set>,
    /// What the bell shows of it, when it is stored.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub notice: Option<NoticeInfo>,
    pub queued: bool,
}

/// A stored notification as the bell lists it: a title, a line or two, where
/// it leads and its tone. With no `url`, it leads to the page of the first
/// record it is given, when that record has one.
#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct NoticeInfo {
    pub title: Vec<Part>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub body: Vec<Part>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub url: Vec<Part>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub tone: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct LinkInfo {
    pub text: Vec<Part>,
    pub url: Vec<Part>,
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
    /// The rule as a policy writes it.
    pub fn text(&self) -> String {
        match self {
            Allow::Public => "public".into(),
            Allow::Authenticated => "authenticated".into(),
            Allow::Role { role } => format!("role:{role}"),
            Allow::Owner { field } => format!("owner:{field}"),
        }
    }
}

/// A whole rule in words: `owner:owner or role:admin`.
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
    /// `token`: callers sign in at `auth/login` and send the token they are
    /// given. `none`: the API has no notion of a caller.
    pub auth: String,
    /// Anyone may create an account at `auth/register`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub register: bool,
}

/// The app's own pages, on top of a shadcn Laravel starter kit.
#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct UiInfo {
    pub kit: String,
    /// The API whose controllers the pages are drawn from.
    pub api: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
    #[serde(default, skip_serializing_if = "crate::ui::Tokens::is_empty")]
    pub tokens: crate::ui::Tokens,
    /// Every slot that has an icon, by its key in `ui.json`'s `icons`
    /// (`Order`, `Order.pay`, `Order.status=paid`, `domain:Sales`,
    /// `notification:OrderPaid`): the one set for it, or its default.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub icons: BTreeMap<String, crate::icons::Icon>,
    /// The app's own icons, `highlevel/icons/*.svg`, by name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub own_icons: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "crate::ui::Nav::is_default")]
    pub nav: crate::ui::Nav,
    #[serde(default, skip_serializing_if = "crate::ui::Appearance::is_default")]
    pub appearance: crate::ui::Appearance,
    #[serde(default, skip_serializing_if = "crate::ui::Brand::is_default")]
    pub brand: crate::ui::Brand,
    /// The images the brand names, as SVG, by file name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub brand_images: BTreeMap<String, String>,
    /// The lines of the brand's lucide icon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brand_icon: Option<String>,
}

impl UiInfo {
    /// The icon a slot is drawn with, if it has one.
    pub fn icon(&self, key: &str) -> Option<&crate::icons::Icon> {
        self.icons.get(key)
    }

    /// The icon a model is drawn with: always one.
    pub fn model_icon(&self, model: &str) -> String {
        self.icon(model).map(|i| i.name.clone()).unwrap_or_else(|| crate::icons::model_default(model).to_string())
    }
}

/// The validated input of one write endpoint.
#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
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
#[serde(deny_unknown_fields)]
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
#[serde(deny_unknown_fields)]
pub struct ControllerInfo {
    pub name: String,
    pub api: String,
    #[serde(rename = "model")]
    pub entity: String,
    pub domain: Option<String>,
    pub operations: Vec<String>,
    #[serde(default)]
    pub filters: Vec<String>,
    #[serde(default)]
    pub sorts: Vec<String>,
    /// The resource that shapes its responses.
    pub resource: String,
    /// The request that checks each write operation's input.
    #[serde(default)]
    pub requests: BTreeMap<String, String>,
    /// Endpoints of its own, each served by an action.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub endpoints: Vec<EndpointInfo>,
}

fn post() -> String {
    "post".to_string()
}

fn record() -> String {
    "record".to_string()
}

/// An endpoint beyond list, show, create, update and delete.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct EndpointInfo {
    /// The last part of its path, and the policy rule that guards it: `pay`.
    pub name: String,
    /// `get`, `post`, `put`, `patch` or `delete`.
    #[serde(default = "post")]
    pub method: String,
    /// `record`: `/orders/{id}/pay`, and the action is given the record
    /// first. `collection`: `/orders/pay`.
    #[serde(default = "record")]
    pub on: String,
    /// The action that does the work. Its other parameters are the input.
    pub action: String,
}

#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct FieldInfo {
    pub name: String,
    /// The name it had before, so that its column is renamed and keeps its values.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub was: Option<String>,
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
    /// Values of the enum renamed since the last apply, new to old, so
    /// that the rows that hold an old one are given the new one.
    #[serde(skip_serializing_if = "BTreeMap::is_empty", default)]
    pub values_was: BTreeMap<String, String>,
    pub optional: bool,
    pub unique: bool,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub min: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub max: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub default: Option<Value>,
    /// The kinds of file a `file` or `image` field takes, by extension.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub accept: Vec<String>,
}

impl FieldInfo {
    /// Whether the field holds an uploaded file.
    pub fn is_file(&self) -> bool {
        matches!(self.kind.as_str(), "file" | "image")
    }

    /// The extensions a file field takes: its own, or an image's usual ones.
    pub fn accepts(&self) -> Vec<String> {
        if self.accept.is_empty() && self.kind == "image" {
            crate::source::IMAGES.iter().map(|s| s.to_string()).collect()
        } else {
            self.accept.clone()
        }
    }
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
    /// The list takes `?search=`.
    #[serde(skip_serializing_if = "std::ops::Not::not", default)]
    pub search: bool,
    /// The action behind an endpoint of the controller's own.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub action: Option<String>,
    /// What such an endpoint takes, beside the record.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub inputs: Vec<ParamInfo>,
    /// What such an endpoint answers with, when it is not the controller's model.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub returns: Option<TypeInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ParamInfo {
    pub name: String,
    /// A scalar type or an entity name.
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub optional: bool,
    /// A list of them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub list: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TypeInfo {
    /// A scalar type or an entity name.
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub optional: bool,
    /// A list of them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub list: bool,
}

impl TypeInfo {
    /// The type in short: `Order`, `integer?`, `Order[]`.
    pub fn text(&self) -> String {
        format!("{}{}{}", self.kind, if self.list { "[]" } else { "" }, if self.optional { "?" } else { "" })
    }
}

impl ParamInfo {
    pub fn ty(&self) -> TypeInfo {
        TypeInfo { kind: self.kind.clone(), optional: self.optional, list: self.list }
    }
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
    /// Its writes share one database transaction.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub transaction: bool,
    /// What the job does, in order.
    pub steps: Vec<Step>,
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
#[serde(deny_unknown_fields)]
pub struct CommandInfo {
    pub name: String,
    pub domain: Option<String>,
    /// What is typed to run it: `job:prune-drafts`.
    pub signature: String,
    pub job: String,
}

/// A list of steps with a name, parameters and a result.
#[derive(Debug, Serialize, Deserialize, PartialEq)]
pub struct ActionInfo {
    pub name: String,
    pub domain: Option<String>,
    pub params: Vec<ParamInfo>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub returns: Option<TypeInfo>,
    /// Its writes share one database transaction.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub transaction: bool,
    pub steps: Vec<Step>,
    /// What it is expected to do, case by case.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tests: Vec<TestCase>,
}

/// One case an action is tested with: what it is given and what the app
/// holds, and what is expected of it then. `highlevel fn test` plays it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TestCase {
    pub name: String,
    /// Its arguments, by the name of the parameter. A record is the id of one.
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub given: Map<String, Value>,
    /// Who is signed in: a user's id or a role.
    #[serde(default, rename = "as", skip_serializing_if = "Option::is_none")]
    pub who: Option<String>,
    /// The records it starts from, by model, in place of the sample ones.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub records: Option<Map<String, Value>>,
    /// What the functions that cannot run in a test return, by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pretend: Option<Map<String, Value>>,
    /// The moment it is played at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub now: Option<String>,
    #[serde(default)]
    pub expect: Expect,
}

/// What a test expects. With nothing said, only that the action does not fail.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Expect {
    /// What it gives back. Of a record, the fields that matter. `null`
    /// written there expects nothing back, which is not the same as not
    /// saying.
    #[serde(default, deserialize_with = "written", skip_serializing_if = "Option::is_none")]
    pub returns: Option<Value>,
    /// The message it refuses with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fails: Option<String>,
    /// The status it refuses with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    /// Records as they are afterwards, by model: each with its `id` and the fields that matter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub records: Option<Map<String, Value>>,
    /// The notifications it sends, in order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tells: Option<Vec<String>>,
    /// The jobs it starts, in order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starts: Option<Vec<String>>,
    /// The requests it sends with `http.send`, in order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sends: Option<Vec<Sent>>,
}

/// A value that is there, `null` included: absent is `None` by `default`.
fn written<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Value>, D::Error> {
    Value::deserialize(d).map(Some)
}

/// A request a test expects an action to send to another server.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Sent {
    /// `GET`, `POST` and so on, in any case.
    pub method: String,
    /// The address, whole.
    pub url: String,
    /// The headers that matter, by name in any case: each must be there with this value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub headers: Option<Map<String, Value>>,
    /// The body: a text as it is sent, or the fields that matter of an object.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<Value>,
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
    /// The models in the order their records can be put in: a record after
    /// the ones it points to. Relations across connections hold no key.
    pub fn seeding_order(&self) -> Vec<&EntityInfo> {
        let mut placed: Vec<&EntityInfo> = Vec::new();
        let mut left: Vec<&EntityInfo> = self.entities.iter().collect();
        while !left.is_empty() {
            let ready = left.iter().position(|e| {
                e.fields.iter().filter(|f| f.kind == "belongs_to").all(|f| {
                    let target = f.target.as_deref().unwrap_or_default();
                    target == e.name || self.entity(target).is_none_or(|t| t.connection != e.connection || placed.iter().any(|p| p.name == target))
                })
            });
            // A ring of relations is put in the order the entries give.
            placed.push(left.remove(ready.unwrap_or(0)));
        }
        placed
    }

    pub fn entity(&self, name: &str) -> Option<&EntityInfo> {
        self.entities.iter().find(|e| e.name == name)
    }

    pub fn job(&self, name: &str) -> Option<&JobInfo> {
        self.jobs.iter().find(|j| j.name == name)
    }

    pub fn action(&self, name: &str) -> Option<&ActionInfo> {
        self.actions.iter().find(|a| a.name == name)
    }

    pub fn notification(&self, name: &str) -> Option<&NotificationInfo> {
        self.notifications.iter().find(|n| n.name == name)
    }

    pub fn service(&self, name: &str) -> Option<&ServiceInfo> {
        self.services.iter().find(|s| s.name == name)
    }

    /// True when a notification is kept in the database, which needs a table for them.
    pub fn stores_notifications(&self) -> bool {
        self.notifications.iter().any(|n| n.via.iter().any(|v| v == "database"))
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

    /// The secrets the app's steps read with `secret.get`, by name, each once
    /// and in order: what `.env` must set for the app.
    pub fn secrets(&self) -> Vec<String> {
        fn walk(value: &serde_json::Value, out: &mut Vec<String>) {
            match value {
                serde_json::Value::Object(map) => {
                    if map.get("function").and_then(|f| f.as_str()) == Some("secret.get") && map.get("kind").and_then(|k| k.as_str()) == Some("standard") {
                        if let Some(name) = map.get("args").and_then(|a| a.get(0)).and_then(|a| a.get("value")).and_then(|v| v.as_str()) {
                            if !out.iter().any(|seen| seen == name) {
                                out.push(name.to_string());
                            }
                        }
                    }
                    map.values().for_each(|v| walk(v, out));
                }
                serde_json::Value::Array(items) => items.iter().for_each(|v| walk(v, out)),
                _ => {}
            }
        }
        let mut out = Vec::new();
        walk(&serde_json::to_value(self).unwrap_or_default(), &mut out);
        out
    }

    /// What the glossary says about a name, if anything.
    pub fn term(&self, key: &str) -> Option<&str> {
        self.glossary.get(key).map(String::as_str)
    }

    pub fn event(&self, name: &str) -> Option<&EventInfo> {
        self.events.iter().find(|e| e.name == name)
    }

    /// The observer that watches an entity, when anything listens to it.
    pub fn observer_of(&self, entity: &str) -> Option<&ObserverInfo> {
        self.observers.iter().find(|o| o.entity == entity)
    }

    /// The search engine the app declares, when it has one.
    pub fn search_engine(&self) -> Option<&str> {
        self.primitives.get("search").map(String::as_str)
    }

    /// The fields a model's lists are filtered and sorted by, across API
    /// versions, that a search does not look in. An engine that keeps its
    /// own copy of the records needs them in that copy.
    pub fn search_extras(&self, entity: &str) -> (Vec<String>, Vec<String>) {
        let mut filters: Vec<String> = Vec::new();
        let mut sorts: Vec<String> = Vec::new();
        for c in self.controllers.iter().filter(|c| c.entity == entity) {
            for f in &c.filters {
                if !filters.contains(f) {
                    filters.push(f.clone());
                }
            }
            for s in &c.sorts {
                if !sorts.contains(s) {
                    sorts.push(s.clone());
                }
            }
        }
        (filters, sorts)
    }

    /// True when any policy rule refers to a role, which needs a `role` column on users.
    pub fn uses_roles(&self) -> bool {
        self.policies
            .iter()
            .any(|p| p.rules.values().flatten().any(|a| matches!(a, Allow::Role { .. })))
    }

    /// The roles the policies name, in alphabetical order: the ones a user may be given.
    pub fn roles(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for allow in self.policies.iter().flat_map(|p| p.rules.values().flatten()) {
            if let Allow::Role { role } = allow {
                if !out.contains(role) {
                    out.push(role.clone());
                }
            }
        }
        out.sort();
        out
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
            "notifications" => self
                .notifications
                .iter()
                .map(|n| row(&n.name, &n.domain, format!("to {} by {}", n.to, n.via.join(", "))))
                .collect(),
            "jobs" => self
                .jobs
                .iter()
                .map(|j| {
                    row(&j.name, &j.domain, format!("{}, does {}", j.run, logic::summary(&j.steps)))
                })
                .collect(),
            "commands" => self
                .commands
                .iter()
                .map(|c| row(&c.name, &c.domain, format!("{} runs job {}", c.signature, c.job)))
                .collect(),
            "actions" => self
                .actions
                .iter()
                .map(|a| {
                    let params: Vec<String> = a.params.iter().map(|p| format!("{}: {}", p.name, p.ty().text())).collect();
                    let returns = a.returns.as_ref().map(|t| format!(" -> {}", t.text())).unwrap_or_default();
                    row(&a.name, &a.domain, format!("({}){returns}, does {}", params.join(", "), logic::summary(&a.steps)))
                })
                .collect(),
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
        let mut value: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if value["format"].as_u64().is_some_and(|format| format < 2) {
            upgrade_from_1(&mut value);
        }
        let app: AppManifest = serde_json::from_value(value).map_err(|e| e.to_string())?;
        if app.format > FORMAT {
            return Err(format!(
                "it is in format {}, and this version of Highlevel reads up to format {FORMAT}. Use a newer Highlevel.",
                app.format
            ));
        }
        Ok(app)
    }
}

/// Format 1 held a step as one function call. Rewrite those as format 2
/// holds them, so a project applied by an older version reads the same.
fn upgrade_from_1(app: &mut Value) {
    let Some(jobs) = app.get_mut("jobs").and_then(Value::as_array_mut) else { return };
    for job in jobs {
        let Some(steps) = job.get_mut("steps").and_then(Value::as_array_mut) else { continue };
        for (i, step) in steps.iter_mut().enumerate() {
            let mut new = serde_json::json!({
                "at": (i + 1).to_string(),
                "step": "call",
                "call": {"function": step["function"], "kind": step["kind"], "args": step["args"]},
            });
            if let Some(when) = step.get("when").filter(|w| !w.is_null()) {
                new["when"] = serde_json::json!({ "ref": when });
            }
            if let Some(name) = step.get("as").filter(|n| !n.is_null()) {
                new["as"] = name.clone();
            }
            *step = new;
        }
    }
}

/// One line of a registry listing.
#[derive(Debug, Serialize)]
pub struct RegistryRow {
    pub name: String,
    pub domain: Option<String>,
    pub about: String,
}

/// The manifest for the source, exactly as its JSON holds it.
///
/// The built manifest is written out and read back before anything uses it,
/// so nothing downstream can depend on something the JSON does not carry.
pub fn from_source(source: &Source) -> Result<AppManifest, String> {
    AppManifest::from_json(&build(source).to_json()?)
}

/// Expand checked source entries into the manifest: fill in every default
/// and work out what follows from the entries (tables, columns, observers,
/// routes, middleware).
fn build(source: &Source) -> AppManifest {
    let app = source.app.as_ref();
    let timezone = app.and_then(|a| a.timezone.clone()).unwrap_or_else(|| "UTC".to_string());
    let targets = match app {
        Some(a) if !a.targets.is_empty() => a.targets.clone(),
        _ => vec!["php".to_string()],
    };
    let mode_of = |job: &str| source.job(job).map(|j| j.mode().to_string()).unwrap_or_else(|| "async".into());

    let entities: Vec<EntityInfo> = source
        .models
        .iter()
        .map(|m| EntityInfo {
            name: m.name.clone(),
            was: m.was.clone(),
            domain: m.domain.clone(),
            connection: m.connection.clone().unwrap_or_else(|| "default".into()),
            table: table_name(&m.name),
            searchable: m.searchable.clone(),
            fields: m
                .fields
                .iter()
                .map(|f| FieldInfo {
                    name: f.name.clone(),
                    was: f.was.clone(),
                    kind: f.kind.clone(),
                    column: f.column(),
                    target: f.model.clone(),
                    values: f.values.clone(),
                    values_was: f.values_was.clone(),
                    optional: f.optional,
                    unique: f.unique,
                    min: f.min.as_ref().map(|n| n.to_string()),
                    max: f.max.as_ref().map(|n| n.to_string()),
                    default: f.default.clone(),
                    accept: f.accept.iter().map(|a| a.to_lowercase()).collect(),
                })
                .collect(),
        })
        .collect();

    let policies: Vec<PolicyInfo> = source
        .policies
        .iter()
        .map(|p| PolicyInfo {
            name: p.name.clone(),
            entity: p.model.clone(),
            domain: p.domain.clone(),
            rules: p
                .rules
                .iter()
                .map(|(op, who)| (op.clone(), who.iter().filter_map(|w| parse_who(w).ok()).collect()))
                .collect(),
        })
        .collect();

    let events: Vec<EventInfo> = source
        .events
        .iter()
        .map(|e| EventInfo { name: e.name.clone(), entity: e.entity.clone(), domain: e.domain.clone(), on: e.on.clone() })
        .collect();
    // A model's observer follows from its events: it announces each one.
    let mut observers: Vec<ObserverInfo> = Vec::new();
    for m in &entities {
        let announces: BTreeMap<String, String> =
            events.iter().filter(|e| e.entity == m.name).map(|e| (e.on.clone(), e.name.clone())).collect();
        if !announces.is_empty() {
            observers.push(ObserverInfo {
                name: format!("{}Observer", m.name),
                entity: m.name.clone(),
                domain: m.domain.clone(),
                announces,
            });
        }
    }
    let listeners = source
        .listeners
        .iter()
        .map(|l| ListenerInfo {
            name: l.name.clone(),
            domain: l.domain.clone(),
            event: l.event.clone(),
            job: l.job.clone(),
            run: l.run.clone().unwrap_or_else(|| mode_of(&l.job)),
        })
        .collect();

    let jobs = source
        .jobs
        .iter()
        .map(|j| JobInfo {
            name: j.name.clone(),
            domain: j.domain.clone(),
            params: j.params.clone(),
            run: j.mode().to_string(),
            queue: j.queue.clone(),
            retries: j.retries,
            timeout: j.timeout,
            transaction: in_transaction(j.transaction, &steps_of(&j.steps)),
            steps: steps_of(&j.steps),
        })
        .collect();

    let actions: Vec<ActionInfo> = source
        .actions
        .iter()
        .map(|a| ActionInfo {
            name: a.name.clone(),
            domain: a.domain.clone(),
            params: a.params.clone(),
            returns: a.returns.clone(),
            transaction: in_transaction(a.transaction, &steps_of(&a.steps)),
            steps: steps_of(&a.steps),
            tests: a.tests.clone(),
        })
        .collect();

    let text = |text: &str| logic::parse_text(text).0;
    let notifications: Vec<NotificationInfo> = source
        .notifications
        .iter()
        .map(|n| NotificationInfo {
            name: n.name.clone(),
            domain: n.domain.clone(),
            to: n.to.clone().unwrap_or_else(|| "User".to_string()),
            params: n.params.clone(),
            via: if n.via.is_empty() { vec!["mail".to_string()] } else { n.via.clone() },
            subject: n.subject.as_deref().map(text).unwrap_or_default(),
            lines: n.lines.iter().map(|line| text(line)).collect(),
            action: n.action.as_ref().map(|link| LinkInfo { text: text(&link.text), url: text(&link.url) }),
            data: n
                .data
                .iter()
                .map(|(field, value)| logic::Set { field: field.clone(), value: logic::parse_arg(value).0 })
                .collect(),
            notice: n.via.iter().any(|v| v == "database").then(|| notice_of(n)),
            queued: n.queued,
        })
        .collect();

    let commands = source
        .commands
        .iter()
        .map(|c| CommandInfo {
            name: c.name.clone(),
            domain: c.domain.clone(),
            signature: c.signature.clone(),
            job: c.job.clone(),
        })
        .collect();

    let schedules = source
        .schedules
        .iter()
        .map(|s| ScheduleInfo {
            when: s.when.trim().to_string(),
            cron: crate::cadence::cron(&s.when).unwrap_or_default(),
            job: s.job.clone(),
            run: s.run.clone().unwrap_or_else(|| mode_of(&s.job)),
            timezone: s.timezone.clone().unwrap_or_else(|| timezone.clone()),
            overlap: s.overlap.clone().unwrap_or_else(|| "skip".into()),
            servers: s.servers.clone().unwrap_or_else(|| "one".into()),
            paused: s.paused,
        })
        .collect();

    let services = source
        .services
        .iter()
        .map(|n| ServiceInfo {
            name: n.name.clone(),
            kind: "native".to_string(),
            params: n.params.clone(),
            returns: n.returns.clone(),
            uses: n.uses.clone(),
        })
        .collect();

    let apis: Vec<ApiInfo> = app
        .map(|a| {
            a.apis
                .iter()
                .map(|v| ApiInfo { version: v.version.clone(), auth: v.auth.clone(), register: v.register })
                .collect()
        })
        .unwrap_or_default();
    let requests: Vec<RequestInfo> = source
        .requests
        .iter()
        .map(|r| RequestInfo {
            name: r.name.clone(),
            api: r.api.clone(),
            entity: r.entity.clone(),
            domain: r.domain.clone(),
            operation: r.operation.clone(),
            fields: r.fields.clone(),
        })
        .collect();
    let resources: Vec<ResourceInfo> = source
        .resources
        .iter()
        .map(|r| ResourceInfo {
            name: r.name.clone(),
            api: r.api.clone(),
            entity: r.entity.clone(),
            domain: r.domain.clone(),
            fields: r.fields.clone(),
        })
        .collect();
    let controllers: Vec<ControllerInfo> = source
        .controllers
        .iter()
        .map(|c| ControllerInfo {
            name: c.name.clone(),
            api: c.api.clone(),
            entity: c.entity.clone(),
            domain: c.domain.clone(),
            operations: crate::check::OPERATIONS
                .iter()
                .filter(|op| c.operations.iter().any(|o| o == *op))
                .map(|op| op.to_string())
                .collect(),
            filters: c.filters.clone(),
            sorts: c.sorts.clone(),
            resource: c.resource.clone(),
            requests: c.requests.clone(),
            endpoints: c.endpoints.clone(),
        })
        .collect();
    let uses_roles = policies.iter().any(|p| p.rules.values().flatten().any(|a| matches!(a, Allow::Role { .. })));
    let searchable: Vec<&str> = entities.iter().filter(|e| !e.searchable.is_empty()).map(|e| e.name.as_str()).collect();
    let routes = routes(&apis, &controllers, &resources, &policies, &actions, uses_roles, &searchable);
    let mut middleware = Vec::new();
    for (name, does) in [
        (FORCE_JSON, "answers in JSON, errors included"),
        (OPTIONAL_AUTH, "lets guests in; a token that is sent still identifies the caller"),
        (THROTTLE, "refuses more than 6 attempts a minute from one address"),
    ] {
        if routes.iter().any(|r| r.middleware.iter().any(|m| m == name)) {
            middleware.push(MiddlewareInfo { name: name.to_string(), does: does.to_string() });
        }
    }

    let mut domains: Vec<String> = [
        entities.iter().filter_map(|e| e.domain.clone()).collect::<Vec<_>>(),
        source.jobs.iter().filter_map(|j| j.domain.clone()).collect(),
        actions.iter().filter_map(|e| e.domain.clone()).collect(),
        notifications.iter().filter_map(|e| e.domain.clone()).collect(),
        policies.iter().filter_map(|e| e.domain.clone()).collect(),
        events.iter().filter_map(|e| e.domain.clone()).collect(),
        source.listeners.iter().filter_map(|e| e.domain.clone()).collect(),
        source.commands.iter().filter_map(|e| e.domain.clone()).collect(),
        requests.iter().filter_map(|e| e.domain.clone()).collect(),
        resources.iter().filter_map(|e| e.domain.clone()).collect(),
        controllers.iter().filter_map(|e| e.domain.clone()).collect(),
    ]
    .concat();
    domains.sort();
    domains.dedup();

    let ui = source.ui.as_ref().map(|u| UiInfo {
        kit: u.kit.clone(),
        api: u.api.clone().or_else(|| apis.first().map(|a| a.version.clone())).unwrap_or_default(),
        prefix: u.prefix.clone().map(|p| p.trim_matches('/').to_string()).filter(|p| !p.is_empty()),
        tokens: u.tokens.clone().trimmed(),
        icons: crate::icons::resolve(&crate::icons::Named::of(source), &u.icons, &crate::icons::Names::of(source))
            .into_iter()
            .filter_map(|(slot, icon)| Some((slot.key(), icon?)))
            .collect(),
        own_icons: source.assets.own.clone(),
        nav: u.nav.clone(),
        appearance: u.appearance.clone(),
        brand: u.brand.clone(),
        brand_images: [&u.brand.image, &u.brand.image_dark]
            .into_iter()
            .flatten()
            .filter_map(|name| source.assets.images.get(name).map(|svg| (name.clone(), svg.clone())))
            .collect(),
        brand_icon: u.brand.icon.as_ref().and(source.assets.icon.clone()),
    });

    let mut manifest = AppManifest {
        format: FORMAT,
        name: app.map(|a| a.name.clone()).unwrap_or_default(),
        targets,
        timezone,
        primitives: app.map(|a| a.primitives.clone()).unwrap_or_default(),
        connections: app.map(|a| a.connections.clone()).unwrap_or_default(),
        domains,
        apis,
        ui,
        entities,
        observers,
        policies,
        events,
        listeners,
        jobs,
        commands,
        notifications,
        services,
        actions,
        middleware,
        requests,
        resources,
        controllers,
        routes,
        schedules,
        glossary: source.glossary.iter().flat_map(|g| g.terms.clone()).collect(),
        forms: source
            .forms
            .iter()
            .map(|f| {
                let d = &f.decl;
                let form = serde_json::json!({ "columns": d.columns, "fields": d.fields, "sections": d.sections, "another": d.another });
                (d.model.clone(), form)
            })
            .collect(),
        pages: Vec::new(),
    };
    manifest.pages = crate::pages::build(source, &manifest);
    manifest
}

/// The steps of an entry as the manifest holds them. The entry has been
/// checked, so nothing is left out.
fn steps_of(steps: &[Value]) -> Vec<Step> {
    logic::parse(steps).0
}

/// What the bell shows of a stored notification: what the entry's `notice`
/// says, and for what it leaves out, the mail's subject and lines (without a
/// greeting such as "Hello {recipient.name},") and its button's link.
fn notice_of(n: &crate::source::NotificationDecl) -> NoticeInfo {
    let text = |text: &str| logic::parse_text(text).0;
    let given = n.notice.as_ref();
    let title = match given.and_then(|g| g.title.as_deref()).or(n.subject.as_deref()) {
        Some(title) => text(title),
        None => vec![Part::Lit(crate::names::words(&n.name))],
    };
    let body = match given.and_then(|g| g.body.as_deref()) {
        Some(body) => text(body),
        None => {
            let greets = |line: &str| line.trim_end().ends_with(',') && !line.contains('.');
            let lines: Vec<&String> = n.lines.iter().enumerate().filter(|(i, l)| !(*i == 0 && greets(l))).map(|(_, l)| l).collect();
            let mut parts: Vec<Part> = Vec::new();
            for (i, line) in lines.iter().enumerate() {
                if i > 0 {
                    parts.push(Part::Lit(" ".into()));
                }
                parts.extend(text(line));
            }
            // One piece of text where the lines meet, not three.
            parts.into_iter().fold(Vec::new(), |mut out: Vec<Part>, part| {
                match (out.last_mut(), part) {
                    (Some(Part::Lit(last)), Part::Lit(more)) => last.push_str(&more),
                    (_, part) => out.push(part),
                }
                out
            })
        }
    };
    let url = match given.and_then(|g| g.url.as_deref()).or(n.action.as_ref().map(|a| a.url.as_str())) {
        Some(url) => text(url),
        None => Vec::new(),
    };
    NoticeInfo { title, body, url, tone: given.and_then(|g| g.tone.clone()) }
}

/// Writes share a transaction unless the entry says otherwise.
fn in_transaction(asked: Option<bool>, steps: &[Step]) -> bool {
    asked.unwrap_or(true) && logic::all(steps).iter().any(|step| step.writes())
}

pub const FORCE_JSON: &str = "ForceJson";
pub const OPTIONAL_AUTH: &str = "OptionalAuth";
/// Laravel's own rate limiter, on the endpoints that take a password.
pub const THROTTLE: &str = "Throttle";
/// The controller every token API gets for signing in and out.
pub const AUTH_CONTROLLER: &str = "AuthController";

/// The endpoints for signing in and out of a token API.
fn auth_routes(api: &ApiInfo, uses_roles: bool) -> Vec<Route> {
    let mut user = vec!["id".to_string(), "name".to_string(), "email".to_string()];
    if uses_roles {
        user.push("role".to_string());
    }
    let signed_in: Vec<String> = std::iter::once("token".to_string()).chain(user.iter().map(|f| format!("user.{f}"))).collect();
    let mut operations = Vec::new();
    if api.register {
        operations.push(("register", "POST", false));
    }
    operations.extend([("login", "POST", false), ("logout", "POST", true), ("me", "GET", true)]);
    operations
        .into_iter()
        .map(|(operation, method, signed)| {
            let mut middleware = vec![FORCE_JSON.to_string()];
            if !signed {
                middleware.push(THROTTLE.to_string());
            }
            Route {
                api: api.version.clone(),
                method: method.to_string(),
                path: format!("/api/{}/auth/{operation}", api.version),
                entity: "User".to_string(),
                operation: operation.to_string(),
                controller: AUTH_CONTROLLER.to_string(),
                middleware,
                auth: if signed { "token" } else { "none" }.to_string(),
                allowed: if signed { "authenticated" } else { "public" }.to_string(),
                fields: match operation {
                    "logout" => Vec::new(),
                    "me" => user.clone(),
                    _ => signed_in.clone(),
                },
                filters: Vec::new(),
                sorts: Vec::new(),
                search: false,
                action: None,
                inputs: Vec::new(),
                returns: None,
            }
        })
        .collect()
}

/// Every endpoint, in the order the API declares them.
fn routes(
    apis: &[ApiInfo],
    controllers: &[ControllerInfo],
    resources: &[ResourceInfo],
    policies: &[PolicyInfo],
    actions: &[ActionInfo],
    uses_roles: bool,
    searchable: &[&str],
) -> Vec<Route> {
    let mut out = Vec::new();
    for api in apis {
        if api.auth == "token" {
            out.extend(auth_routes(api, uses_roles));
        }
        for c in controllers.iter().filter(|c| c.api == api.version) {
            let fields = resources
                .iter()
                .find(|r| r.api == c.api && r.name == c.resource)
                .map(|r| r.fields.clone())
                .unwrap_or_default();
            let rules = policies.iter().find(|p| p.entity == c.entity);
            let base = format!("/api/{}/{}", api.version, url_segment(&c.entity));
            let guard = |rule: Option<&Vec<Allow>>| {
                let auth = if api.auth == "none" {
                    "none"
                } else if rule.is_some_and(|r| allows_guests(r)) {
                    "optional"
                } else {
                    "token"
                };
                let mut middleware = vec![FORCE_JSON.to_string()];
                if auth == "optional" {
                    middleware.push(OPTIONAL_AUTH.to_string());
                }
                (auth.to_string(), middleware, rule.map(|r| rule_text(r)).unwrap_or_else(|| "nobody".into()))
            };
            // An endpoint on the collection is declared before the routes that take
            // an id, so that `/orders/summary` is not read as the order `summary`.
            let own = |collection: bool, out: &mut Vec<Route>| {
                for endpoint in c.endpoints.iter().filter(|e| (e.on == "collection") == collection) {
                    let action = actions.iter().find(|a| a.name == endpoint.action);
                    let on_record = endpoint.on == "record";
                    let segment = endpoint.name.replace('_', "-");
                    let params = action.map(|a| a.params.as_slice()).unwrap_or_default();
                    let returns = action.and_then(|a| a.returns.clone());
                    // A record of some model is answered in the shape of that model's resource in this API.
                    let shown = returns
                        .as_ref()
                        .and_then(|ty| resources.iter().find(|r| r.api == c.api && r.entity == ty.kind && (r.entity != c.entity || r.name == c.resource)))
                        .map(|r| r.fields.clone())
                        .unwrap_or_default();
                    let (auth, middleware, allowed) = guard(rules.and_then(|p| p.rules.get(&endpoint.name)));
                    out.push(Route {
                        api: api.version.clone(),
                        method: endpoint.method.to_uppercase(),
                        path: if on_record { format!("{base}/{{id}}/{segment}") } else { format!("{base}/{segment}") },
                        entity: c.entity.clone(),
                        operation: endpoint.name.clone(),
                        controller: c.name.clone(),
                        middleware,
                        auth,
                        allowed,
                        fields: shown,
                        filters: Vec::new(),
                        sorts: Vec::new(),
                        search: false,
                        action: Some(endpoint.action.clone()),
                        inputs: params.iter().skip(usize::from(on_record)).cloned().collect(),
                        returns,
                    });
                }
            };
            own(true, &mut out);
            for op in &c.operations {
                let (method, path) = match op.as_str() {
                    "list" => ("GET", base.clone()),
                    "show" => ("GET", format!("{base}/{{id}}")),
                    "create" => ("POST", base.clone()),
                    "update" => ("PATCH", format!("{base}/{{id}}")),
                    _ => ("DELETE", format!("{base}/{{id}}")),
                };
                let (auth, middleware, allowed) = guard(rules.and_then(|p| p.rules.get(op)));
                let list = op == "list";
                out.push(Route {
                    api: api.version.clone(),
                    method: method.to_string(),
                    path,
                    entity: c.entity.clone(),
                    operation: op.clone(),
                    controller: c.name.clone(),
                    middleware,
                    auth,
                    allowed,
                    fields: if op == "delete" { Vec::new() } else { fields.clone() },
                    filters: if list { c.filters.clone() } else { Vec::new() },
                    sorts: if list { c.sorts.clone() } else { Vec::new() },
                    search: list && searchable.contains(&c.entity.as_str()),
                    action: None,
                    inputs: Vec::new(),
                    returns: None,
                });
            }
            own(false, &mut out);
        }
    }
    out
}

/// One difference between the API as applied and the API the entries now define.
#[derive(Debug, Serialize)]
pub struct ApiChange {
    pub text: String,
    /// A client written against the applied API would stop working.
    pub breaking: bool,
}

/// The values of an enum renamed since the last apply, of a model in an API:
/// a client that sends or looks for the old value no longer finds it.
pub fn value_changes(old: &AppManifest, new: &AppManifest) -> Vec<ApiChange> {
    let renames = crate::schema::renames(new, old);
    let mut out = Vec::new();
    for e in new.entities.iter().filter(|e| new.routes.iter().any(|r| r.entity == e.name)) {
        for f in &e.fields {
            let Some(column) = &f.column else { continue };
            for (from, to) in renames.values.get(&(e.table.clone(), column.clone())).into_iter().flatten() {
                out.push(ApiChange { text: format!("{}.{}: value `{from}` is now `{to}`", e.name, f.name), breaking: true });
            }
        }
    }
    out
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
        if before.search != after.search {
            let text = format!("{name}: {} `search`", if after.search { "add" } else { "remove" });
            out.push(ApiChange { text, breaking: before.search });
        }
        // An endpoint that asks for something new turns away the calls that do not send it.
        for input in after.inputs.iter().filter(|i| !i.optional && !before.inputs.iter().any(|b| b.name == i.name)) {
            out.push(ApiChange { text: format!("{name}: now requires `{}`", input.name), breaking: true });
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

    #[test]
    fn a_test_can_expect_nothing_back() {
        // `null` written is an expectation; leaving it out is none.
        let nothing: Expect = serde_json::from_str(r#"{"returns": null}"#).unwrap();
        assert_eq!(nothing.returns, Some(Value::Null));
        let unsaid: Expect = serde_json::from_str("{}").unwrap();
        assert_eq!(unsaid.returns, None);
        assert_eq!(serde_json::to_string(&nothing).unwrap(), r#"{"returns":null}"#);
    }
    use crate::source::{load, Files};

    const ENTRIES: &str = r#"[
        {"kind": "app", "name": "shop", "primitives": {"queue": "database"}, "connections": {"default": "sqlite"},
         "apis": [{"version": "v1", "auth": "token"}]},
        {"kind": "model", "name": "Order", "domain": "Sales", "fields": [
            {"name": "number", "type": "text", "unique": true},
            {"name": "total", "type": "money", "default": 0},
            {"name": "owner", "type": "belongs_to", "model": "User"}]},
        {"kind": "policy", "name": "OrderPolicy", "domain": "Sales", "model": "Order",
         "rules": {"list": ["public"], "create": ["authenticated", "role:admin"]}},
        {"kind": "event", "name": "OrderCreated", "domain": "Sales", "model": "Order", "on": "created"},
        {"kind": "listener", "name": "BillOnOrderCreated", "domain": "Sales", "event": "OrderCreated", "job": "Bill"},
        {"kind": "service", "name": "bill", "params": [{"name": "order", "type": "Order"}], "returns": {"type": "integer", "optional": true}},
        {"kind": "job", "name": "Bill", "params": [{"name": "order", "type": "Order"}], "steps": [
            {"call": "bill", "args": ["$order"], "as": "charged"},
            {"call": "is.present", "args": ["$charged"], "as": "billed"},
            {"call": "log.info", "args": ["$order.number"], "when": "$billed"},
            {"call": "log.info", "args": ["$$5 off"]}]},
        {"kind": "request", "name": "StoreOrderRequest", "domain": "Sales", "api": "v1", "model": "Order", "operation": "create", "fields": ["number", "owner"]},
        {"kind": "resource", "name": "OrderResource", "domain": "Sales", "api": "v1", "model": "Order", "fields": ["id", "number", "owner.name"]},
        {"kind": "controller", "name": "OrderController", "domain": "Sales", "api": "v1", "model": "Order",
         "operations": ["create", "list"], "resource": "OrderResource", "requests": {"create": "StoreOrderRequest"}},
        {"kind": "glossary", "terms": {"Order": "A purchase.", "Bill.1": "Charge the card."}}
    ]"#;

    fn built() -> AppManifest {
        let mut files = Files::new();
        files.insert("highlevel/all.json".into(), ENTRIES.into());
        let (source, diags) = load(&files);
        assert!(diags.is_empty(), "json: {diags:?}");
        let diags = crate::check::check(&source);
        assert!(diags.is_empty(), "check: {diags:?}");
        build(&source)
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
        assert_eq!(app.term("Bill.1"), Some("Charge the card."));
    }

    #[test]
    fn what_follows_from_the_entries_is_worked_out() {
        let app = built();
        // Tables, columns and defaults.
        assert_eq!(app.entities[0].table, "orders");
        assert_eq!(app.entities[0].field("owner").unwrap().column.as_deref(), Some("owner_id"));
        assert_eq!(app.listeners[0].run, "async");
        // An observer for each model that has events.
        assert_eq!(app.observers[0].name, "OrderObserver");
        assert_eq!(app.observers[0].announces["created"], "OrderCreated");
        // Operations in their standard order, whatever order they were written in.
        assert_eq!(app.controllers[0].operations, ["list", "create"]);
        // `list: public` lets guests in, so that route alone passes through OptionalAuth.
        let list = app.routes.iter().find(|r| r.operation == "list").unwrap();
        let create = app.routes.iter().find(|r| r.operation == "create").unwrap();
        // A token API can be signed in to; nobody can register unless the API says so.
        let auth: Vec<String> = app.routes.iter().filter(|r| r.controller == AUTH_CONTROLLER).map(|r| format!("{} {} {}", r.method, r.path, r.allowed)).collect();
        assert_eq!(auth, ["POST /api/v1/auth/login public", "POST /api/v1/auth/logout authenticated", "GET /api/v1/auth/me authenticated"]);
        assert_eq!(app.routes[0].fields, ["token", "user.id", "user.name", "user.email", "user.role"]);
        assert_eq!(list.middleware, ["ForceJson", "OptionalAuth"]);
        assert_eq!(create.middleware, ["ForceJson"]);
        assert_eq!((list.auth.as_str(), create.auth.as_str()), ("optional", "token"));
        assert_eq!(create.allowed, "authenticated or role:admin");
        let names: Vec<&str> = app.middleware.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["ForceJson", "OptionalAuth", "Throttle"]);
        assert!(app.uses_roles());
        assert_eq!(app.domains, ["Sales"]);
    }

    #[test]
    fn steps_say_what_they_call_and_what_they_pass() {
        use crate::logic::{Arg, Does};
        let app = built();
        let steps = &app.jobs[0].steps;
        let call = |i: usize| match &steps[i].does {
            Does::Call { call, result } => (call.clone(), result.clone()),
            other => panic!("{other:?}"),
        };
        assert_eq!((call(0).0.kind.as_str(), call(1).0.kind.as_str()), ("native", "standard"));
        assert_eq!(call(0).0.args, [Arg::Ref("order".into())]);
        assert_eq!(call(0).1.as_deref(), Some("charged"));
        assert_eq!(call(2).0.args, [Arg::Ref("order.number".into())]);
        assert_eq!(steps[2].when, Some(Arg::Ref("billed".into())));
        // `$$` starts a text that begins with a dollar sign.
        assert_eq!(call(3).0.args, [Arg::Value(Value::from("$5 off"))]);
    }

    #[test]
    fn a_state_file_from_format_1_reads_the_same() {
        let now = built();
        let mut old: Value = serde_json::from_str(&now.to_json().unwrap()).unwrap();
        old["format"] = Value::from(1);
        for step in old["jobs"][0]["steps"].as_array_mut().unwrap() {
            let call = step["call"].clone();
            let mut was = serde_json::json!({"function": call["function"], "kind": call["kind"], "args": call["args"]});
            if let Some(name) = step.get("as") {
                was["as"] = name.clone();
            }
            if let Some(when) = step.get("when") {
                was["when"] = when["ref"].clone();
            }
            *step = was;
        }
        let read = AppManifest::from_json(&old.to_string()).unwrap();
        assert_eq!(read.jobs, now.jobs);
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
            search: false,
            allowed: allowed.into(),
            fields: fields.iter().map(|f| f.to_string()).collect(),
            filters: Vec::new(),
            sorts: Vec::new(),
            action: None,
            inputs: Vec::new(),
            returns: None,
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
