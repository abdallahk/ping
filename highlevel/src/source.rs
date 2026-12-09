//! The source of an app: JSON files in `highlevel/`.
//!
//! Every file holds one entry, or a list of entries. An entry says what it
//! is with `"kind"`, so files can be laid out in any way; `highlevel add`
//! writes one entry per file, grouped by domain and kind.
//!
//! The entries are the app's registries in their short, written form. The
//! manifest in `highlevel/state/app.json` is the same app with every default
//! filled in and everything that follows from the entries worked out.

use crate::app::{
    ApiInfo, CommandInfo, ControllerInfo, EventInfo, ParamInfo, RequestInfo, ResourceInfo, TestCase, TypeInfo,
};
use crate::diag::{Diagnostic, Span};
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Deref;

/// Source files keyed by their path relative to the project root.
pub type Files = BTreeMap<String, String>;

pub const KINDS: [&str; 19] = [
    "app", "model", "policy", "event", "listener", "job", "action", "notification", "command", "service",
    "request", "resource", "controller", "schedule", "glossary", "ui", "page", "form", "module",
];

pub const SCALARS: [&str; 9] =
    ["integer", "decimal", "money", "text", "longtext", "boolean", "date", "datetime", "email"];

/// Types a model's field may have besides the scalars. They are stored and
/// read like any field, but parameters and returns do not take them.
pub const FIELD_TYPES: [&str; 5] = ["richtext", "tags", "keyvalue", "file", "image"];

/// What an `image` field takes when it names no `accept`: the pictures a
/// browser shows. SVG is left out: it can carry script.
pub const IMAGES: [&str; 6] = ["jpg", "jpeg", "png", "gif", "webp", "avif"];

/// The extension the app gives a file of a kind, as Laravel's
/// `guessExtension` tells it from what the file holds, for a file that is
/// what its extension says: a `.jpeg` is a jpg, a text of any kind a txt,
/// and a script nothing at all. An extension it does not know is kept.
/// The dry run, which is sent only a name, tells a file's kind by it, and
/// `check` refuses an `accept` that no file is ever told to be.
pub fn told_extension(ext: &str) -> Option<String> {
    let told = match ext {
        "" | "py" | "sh" | "bash" | "pl" | "rb" | "php" | "php3" | "php4" | "php5" | "php7" | "php8" | "phtml" | "phar" => return None,
        "jpeg" | "jpe" | "jpg" => "jpg",
        "tiff" | "tif" => "tif",
        "htm" | "html" => "html",
        "eps" | "ps" | "ai" => "ai",
        "aiff" | "aif" => "aif",
        "md" | "markdown" | "css" | "js" | "mjs" | "ts" | "log" | "ini" | "conf" | "cfg" | "yml" | "yaml" | "sql" | "tsv" | "text" | "toml" | "txt" => "txt",
        other => other,
    };
    Some(told.to_string())
}

/// An entry and the file it was read from.
#[derive(Debug)]
pub struct Entry<T> {
    pub file: String,
    pub decl: T,
}

impl<T> Deref for Entry<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.decl
    }
}

#[derive(Debug, Default)]
pub struct Source {
    pub app: Option<Entry<AppDecl>>,
    /// The screens, and the design tokens they are drawn with.
    pub ui: Option<Entry<UiDecl>>,
    pub models: Vec<Entry<ModelDecl>>,
    pub policies: Vec<Entry<PolicyDecl>>,
    pub events: Vec<Entry<EventInfo>>,
    pub listeners: Vec<Entry<ListenerDecl>>,
    pub jobs: Vec<Entry<JobDecl>>,
    pub actions: Vec<Entry<ActionDecl>>,
    pub notifications: Vec<Entry<NotificationDecl>>,
    pub commands: Vec<Entry<CommandInfo>>,
    pub services: Vec<Entry<ServiceDecl>>,
    pub requests: Vec<Entry<RequestInfo>>,
    pub resources: Vec<Entry<ResourceInfo>>,
    pub controllers: Vec<Entry<ControllerInfo>>,
    pub schedules: Vec<Entry<ScheduleDecl>>,
    pub glossary: Vec<Entry<GlossaryDecl>>,
    /// Pages made of components: custom ones, and the views of models' resources written out.
    pub pages: Vec<Entry<PageDecl>>,
    /// How a model's records are asked for, wherever a page asks for one.
    pub forms: Vec<Entry<FormDecl>>,
    /// The modules added from the catalogue, each with the entries it brought.
    pub modules: Vec<Entry<ModuleDecl>>,
    /// What the entries point to outside them: the brand's images, and the
    /// lines of its lucide icon. Read from the project beside the entries.
    pub assets: Assets,
}

/// Files the entries name that are not entries.
#[derive(Debug, Default, Clone)]
pub struct Assets {
    /// `highlevel/brand/*.svg`, by file name.
    pub images: BTreeMap<String, String>,
    /// The brand's lucide icon, as SVG elements: from the app's lucide-react
    /// when it is installed, else from the version Highlevel holds.
    pub icon: Option<String>,
    /// The names the app's lucide-react exports, once it is installed: then
    /// they are the names an icon is held to. Read only for an app with pages.
    pub lucide: Option<BTreeSet<String>>,
    /// The app's own icons, `highlevel/icons/*.svg`, by name.
    pub own: BTreeMap<String, String>,
}

impl Assets {
    /// What the project holds for these entries.
    pub fn read(root: &std::path::Path, source: &Source) -> Assets {
        let lucide = source.ui.as_ref().and_then(|_| crate::icons::installed(root));
        let icon = source.ui.as_ref().and_then(|u| u.decl.brand.icon.clone()).and_then(|name| match &lucide {
            Some(_) => crate::brand::lucide_icon(root, &name),
            None => crate::icons::lucide_shapes(&name),
        });
        Assets { images: crate::brand::images(root), icon, lucide, own: crate::icons::own(root) }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppDecl {
    pub name: String,
    /// The minor version of Highlevel the project is pinned to: `"0.1"`.
    /// Kept as written, so that `check` can say what it should be.
    pub highlevel: Option<Value>,
    /// The languages the app can be generated in.
    #[serde(default)]
    pub targets: Vec<String>,
    pub timezone: Option<String>,
    /// The infrastructure the app uses, by name, with its provider.
    #[serde(default)]
    pub primitives: BTreeMap<String, String>,
    /// Database connections by name, with their driver. `default` is the app's own.
    #[serde(default)]
    pub connections: BTreeMap<String, String>,
    #[serde(default)]
    pub apis: Vec<ApiInfo>,
}

/// A module added from the catalogue: what it is, the settings it reads,
/// and the files it wrote, each with its SHA-256 as written, so that a file
/// changed since is not overwritten or taken out unasked.
#[derive(Debug, Clone, Deserialize, serde::Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ModuleDecl {
    pub name: String,
    pub title: String,
    pub version: String,
    /// `feature`: models, pages and the work on them, a part of the app of
    /// its own. `integration`, the default: actions that speak to a service.
    #[serde(default = "integration", skip_serializing_if = "is_integration")]
    pub r#type: String,
    pub category: String,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub settings: Vec<ModuleSetting>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub docs: Option<String>,
    /// The packages whose design a feature follows, credited by name, where
    /// they are and their licence. None of their code is in it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub credits: Vec<ModuleCredit>,
    /// The files it wrote, by their path under the module's folder.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub files: BTreeMap<String, String>,
}

/// A package a feature follows the design of: `spatie/laravel-activitylog`,
/// where its code is, and the licence it is under.
#[derive(Debug, Clone, Deserialize, serde::Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ModuleCredit {
    pub name: String,
    pub url: String,
    pub licence: String,
}

/// A setting a module reads from `.env` with `secret.get`.
#[derive(Debug, Clone, Deserialize, serde::Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ModuleSetting {
    pub name: String,
    pub about: String,
    /// Where it is found: a page of the service's dashboard.
    #[serde(default, rename = "where", skip_serializing_if = "Option::is_none")]
    pub found: Option<String>,
    /// Whether it is kept from sight: a key is, a model's name is not.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub secret: bool,
}

fn yes() -> bool {
    true
}

fn integration() -> String {
    "integration".to_string()
}

fn is_integration(value: &str) -> bool {
    value == "integration"
}

fn is_yes(value: &bool) -> bool {
    *value
}

fn react() -> String {
    "react".to_string()
}

/// The app's own pages, generated on top of a shadcn Laravel starter kit,
/// and the design tokens laid over the kit's.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiDecl {
    /// The starter kit the app was made from: `react` (php-react).
    #[serde(default = "react")]
    pub kit: String,
    /// The API whose controllers, requests and resources the pages use. The first one by default.
    pub api: Option<String>,
    /// A path the pages are served under: `admin` gives `/admin/orders`.
    pub prefix: Option<String>,
    /// Design tokens over the kit's, in the shape of shadcn's `cssVars`.
    #[serde(default)]
    pub tokens: crate::ui::Tokens,
    /// What marks each model, endpoint, value of an enum, domain and notification:
    /// `Order`, `Order.pay`, `Order.status=paid`, `domain:Sales`, `notification:OrderPaid`.
    #[serde(default)]
    pub icons: BTreeMap<String, String>,
    /// The navigation: a sidebar or a header, and how it sits.
    #[serde(default)]
    pub nav: crate::ui::Nav,
    /// Light and dark mode, and the switch between them.
    #[serde(default)]
    pub appearance: crate::ui::Appearance,
    /// The app's mark, its name and the browser's icon.
    #[serde(default)]
    pub brand: crate::ui::Brand,
}

/// A page made of blocks: a custom page with a name and a path, or one view
/// of a model's resource (`"resource": "Order", "view": "list"`), written out
/// in place of its default blocks.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageDecl {
    pub name: Option<String>,
    /// The model whose page this is, for a view of its resource.
    pub resource: Option<String>,
    /// `list`, `create` or `record`.
    pub view: Option<String>,
    pub title: Option<String>,
    /// Where a custom page is, under the pages' prefix: `overview`.
    pub path: Option<String>,
    pub domain: Option<String>,
    /// Who may open a custom page, as a policy writes it. Signed-in users by
    /// default; `public` opens it to anyone.
    #[serde(default)]
    pub allow: Vec<String>,
    /// Its icon in the sidebar: a lucide-react name.
    pub icon: Option<String>,
    /// Whether it has a place in the sidebar. Yes by default.
    pub nav: Option<bool>,
    /// The range a date control above the blocks starts at: `7d`, `30d`, `90d`, `12m` or `all`.
    pub range: Option<String>,
    /// The ranges that control offers, when not the usual five: `["today", "mtd", "qtd", "ytd"]`.
    pub ranges: Option<Vec<String>>,
    #[serde(default)]
    pub blocks: Vec<Value>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelDecl {
    pub name: String,
    /// The name the model had before a rename.
    pub was: Option<String>,
    pub domain: Option<String>,
    pub connection: Option<String>,
    #[serde(default)]
    pub fields: Vec<FieldDecl>,
    /// The text fields a search looks in.
    #[serde(default)]
    pub searchable: Vec<String>,
}

impl ModelDecl {
    pub fn field(&self, name: &str) -> Option<&FieldDecl> {
        self.fields.iter().find(|f| f.name == name)
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FieldDecl {
    pub name: String,
    /// The name the field had before a rename.
    pub was: Option<String>,
    /// A scalar type, `enum`, `belongs_to` or `has_many`.
    #[serde(rename = "type")]
    pub kind: String,
    /// The model a relation points to.
    pub model: Option<String>,
    /// The values of an enum.
    #[serde(default)]
    pub values: Vec<String>,
    /// Values renamed since the last apply: each new value, and the value
    /// the rows may still hold. `highlevel rename value` writes it.
    #[serde(default)]
    pub values_was: BTreeMap<String, String>,
    #[serde(default)]
    pub optional: bool,
    #[serde(default)]
    pub unique: bool,
    pub min: Option<serde_json::Number>,
    pub max: Option<serde_json::Number>,
    pub default: Option<Value>,
    /// The kinds of file a `file` or `image` field takes, by extension.
    #[serde(default)]
    pub accept: Vec<String>,
}

impl FieldDecl {
    /// The database column; a to-many relation has none.
    pub fn column(&self) -> Option<String> {
        match self.kind.as_str() {
            "has_many" => None,
            "belongs_to" => Some(format!("{}_id", self.name)),
            _ => Some(self.name.clone()),
        }
    }

    pub fn is_relation(&self) -> bool {
        matches!(self.kind.as_str(), "belongs_to" | "has_many")
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PolicyDecl {
    pub name: String,
    pub domain: Option<String>,
    pub model: String,
    /// Who may do each operation; any one of the listed is enough. Each is
    /// `public`, `authenticated`, `role:<name>` or `owner:<field>`.
    #[serde(default)]
    pub rules: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListenerDecl {
    pub name: String,
    pub domain: Option<String>,
    pub event: String,
    pub job: String,
    /// `sync` or `async`; the job's own mode when absent.
    pub run: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobDecl {
    pub name: String,
    pub domain: Option<String>,
    #[serde(default)]
    pub params: Vec<ParamInfo>,
    /// `async` (the default) or `sync`.
    pub run: Option<String>,
    pub queue: Option<String>,
    #[serde(default)]
    pub retries: u32,
    pub timeout: Option<u32>,
    /// Whether its writes share one database transaction; yes when absent.
    pub transaction: Option<bool>,
    /// What it does, in order. Read by `logic::parse`.
    #[serde(default)]
    pub steps: Vec<Value>,
}

impl JobDecl {
    pub fn mode(&self) -> &str {
        self.run.as_deref().unwrap_or("async")
    }
}

/// A list of steps with a name, parameters and a result: called by other
/// steps like a function, and served by a controller as an endpoint.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionDecl {
    pub name: String,
    pub domain: Option<String>,
    #[serde(default)]
    pub params: Vec<ParamInfo>,
    pub returns: Option<TypeInfo>,
    /// Whether its writes share one database transaction; yes when absent.
    pub transaction: Option<bool>,
    #[serde(default)]
    pub steps: Vec<Value>,
    /// What it is expected to do, case by case: `highlevel fn test` plays them.
    #[serde(default)]
    pub tests: Vec<TestCase>,
}

/// A message to a user or to another record that can be written to.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NotificationDecl {
    pub name: String,
    pub domain: Option<String>,
    /// The model that is notified; `User` when absent.
    pub to: Option<String>,
    #[serde(default)]
    pub params: Vec<ParamInfo>,
    /// How it is delivered: `mail`, `database`.
    #[serde(default)]
    pub via: Vec<String>,
    /// The mail's subject, a text with `{references}`.
    pub subject: Option<String>,
    /// The mail's paragraphs, each a text with `{references}`.
    #[serde(default)]
    pub lines: Vec<String>,
    /// A button in the mail.
    pub action: Option<LinkDecl>,
    /// What the database channel stores, by name.
    #[serde(default)]
    pub data: serde_json::Map<String, Value>,
    /// What the bell in the app's header shows of it, once it is stored.
    pub notice: Option<NoticeDecl>,
    /// Sent by a queue worker instead of in place.
    #[serde(default)]
    pub queued: bool,
}

/// A notification as the app's bell lists it. Every key has a default:
/// the mail's subject, its lines, its button's link.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoticeDecl {
    pub title: Option<String>,
    pub body: Option<String>,
    pub url: Option<String>,
    /// `info`, `success`, `warning` or `danger`.
    pub tone: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkDecl {
    pub text: String,
    pub url: String,
}

/// A native function: declared here, written by hand in `highlevel/native/`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServiceDecl {
    pub name: String,
    #[serde(default)]
    pub params: Vec<ParamInfo>,
    pub returns: Option<TypeInfo>,
    #[serde(default)]
    pub uses: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScheduleDecl {
    /// The cadence: `daily at 02:00`, `every 5 minutes`.
    pub when: String,
    pub job: String,
    pub run: Option<String>,
    pub timezone: Option<String>,
    /// `skip` (the default) or `allow`.
    pub overlap: Option<String>,
    /// `one` (the default) or `all`.
    pub servers: Option<String>,
    #[serde(default)]
    pub paused: bool,
}

/// What things mean, by the same names the entries use. The emitters turn
/// each into a docblock or a comment.
/// How a model's records are asked for: its fields in order, in sections,
/// each with what it says beside its control. Every form of the model
/// follows it: its create page, its record's page, and the dialogs other
/// pages open to make or change one. The props are checked by `check`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FormDecl {
    pub model: String,
    /// Fields side by side on a wide screen: 1 to 3, 2 by default.
    pub columns: Option<Value>,
    /// The fields, in order, when the form has no sections.
    #[serde(default)]
    pub fields: Vec<Value>,
    #[serde(default)]
    pub sections: Vec<Value>,
    /// A form for a new record offers to make another once it is saved. Yes by default.
    pub another: Option<Value>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GlossaryDecl {
    pub terms: BTreeMap<String, String>,
}

impl Source {
    pub fn model(&self, name: &str) -> Option<&Entry<ModelDecl>> {
        self.models.iter().find(|m| m.name == name)
    }

    pub fn job(&self, name: &str) -> Option<&Entry<JobDecl>> {
        self.jobs.iter().find(|j| j.name == name)
    }

    pub fn action(&self, name: &str) -> Option<&Entry<ActionDecl>> {
        self.actions.iter().find(|a| a.name == name)
    }

    pub fn notification(&self, name: &str) -> Option<&Entry<NotificationDecl>> {
        self.notifications.iter().find(|n| n.name == name)
    }

    pub fn service(&self, name: &str) -> Option<&Entry<ServiceDecl>> {
        self.services.iter().find(|s| s.name == name)
    }

    pub fn event(&self, name: &str) -> Option<&Entry<EventInfo>> {
        self.events.iter().find(|e| e.name == name)
    }

    pub fn policy_of(&self, model: &str) -> Option<&Entry<PolicyDecl>> {
        self.policies.iter().find(|p| p.model == model)
    }

    pub fn primitive(&self, name: &str) -> bool {
        self.app.as_ref().is_some_and(|a| a.primitives.contains_key(name))
    }

    /// The path of the file an entry would be written to by convention.
    pub fn path(domain: Option<&str>, registry: &str, api: Option<&str>, name: &str) -> String {
        let mut path = String::from(crate::project::DIR);
        if let Some(domain) = domain {
            path.push_str(&format!("/domains/{}", crate::names::snake(domain)));
        }
        path.push_str(&format!("/{registry}"));
        if let Some(api) = api {
            path.push_str(&format!("/{api}"));
        }
        format!("{path}/{name}.json")
    }
}

/// The code of a key an entry does not have. The key is reported and left
/// out, and the entry is read without it, so every other problem is still
/// found in the same run.
pub const UNKNOWN_KEY: &str = "key";

/// Whether every entry could be read, so that the whole app can be checked:
/// the only problems so far are keys that were left out.
pub fn all_read(diags: &[Diagnostic]) -> bool {
    diags.iter().all(|d| d.code == UNKNOWN_KEY)
}

/// Where an entry is: its file, the file's text, and its place in the file's list.
struct Here<'a> {
    file: &'a str,
    text: &'a str,
    index: Option<usize>,
}

fn entry<T: DeserializeOwned>(here: &Here, mut value: Value, d: &mut Vec<Diagnostic>) -> Option<Entry<T>> {
    // Name the entry in the message when it has a name, since a file can hold several.
    let name = value.get("name").and_then(Value::as_str).unwrap_or_default().to_string();
    // Each key the entry does not have is reported where it is written, and left out.
    for _ in 0..64 {
        let e = match T::deserialize(&value) {
            Ok(decl) => return Some(Entry { file: here.file.to_string(), decl }),
            Err(e) => e.to_string(),
        };
        let Some((key, expected)) = unknown_field(&e) else {
            d.push(Diagnostic::new("json", &Span::new(here.file, name), e));
            return None;
        };
        let Some(path) = path_to_key(&value, &key, &expected) else {
            d.push(Diagnostic::new("json", &Span::new(here.file, name), e));
            return None;
        };
        let mut at = name.clone();
        let words = path_words(&value, &path);
        if !words.is_empty() {
            at = if at.is_empty() { words } else { format!("{at}: {words}") };
        }
        let mut whole: Vec<Seg> = here.index.map(Seg::Index).into_iter().collect();
        whole.extend(path.iter().cloned());
        let (line, col) = position(here.text, &whole).unwrap_or((0, 0));
        let span = Span { file: here.file.to_string(), at, line, col };
        let diag = Diagnostic::new(UNKNOWN_KEY, &span, format!("unknown key `{key}`"));
        d.push(match crate::check::suggest(&key, expected.iter().map(String::as_str)) {
            Some(hint) => diag.help(hint),
            None if expected.is_empty() => diag,
            None => diag.help(format!("keys here: {}", expected.join(", "))),
        });
        remove_at(&mut value, &path);
    }
    None
}

/// Read every source file. A file that cannot be read is reported and skipped.
pub fn load(files: &Files) -> (Source, Vec<Diagnostic>) {
    let mut source = Source::default();
    let mut d = Vec::new();
    for (file, text) in files {
        let value: Value = match serde_json::from_str(text) {
            Ok(value) => value,
            Err(e) => {
                d.push(not_json(file, text, &e));
                continue;
            }
        };
        let listed = value.is_array();
        let entries = match value {
            Value::Array(items) => items,
            other => vec![other],
        };
        for (i, mut value) in entries.into_iter().enumerate() {
            let here = Here { file, text, index: listed.then_some(i) };
            let kind = value
                .as_object_mut()
                .and_then(|o| o.shift_remove("kind"))
                .and_then(|k| k.as_str().map(str::to_string));
            let Some(kind) = kind else {
                d.push(
                    Diagnostic::new("json", &Span::new(file, ""), "an entry does not say what it is")
                        .help(format!("add `\"kind\"`: one of {}", KINDS.join(", "))),
                );
                continue;
            };
            match kind.as_str() {
                "app" => {
                    if let Some(app) = entry::<AppDecl>(&here, value, &mut d) {
                        if let Some(first) = &source.app {
                            d.push(Diagnostic::new(
                                "app",
                                &Span::new(file, ""),
                                format!("the app is declared twice; it is already in {}", first.file),
                            ));
                        } else {
                            source.app = Some(app);
                        }
                    }
                }
                "ui" => {
                    if let Some(ui) = entry::<UiDecl>(&here, value, &mut d) {
                        if let Some(first) = &source.ui {
                            d.push(Diagnostic::new(
                                "ui",
                                &Span::new(file, ""),
                                format!("the screens are declared twice; they are already in {}", first.file),
                            ));
                        } else {
                            source.ui = Some(ui);
                        }
                    }
                }
                "model" => source.models.extend(entry(&here, value, &mut d)),
                "policy" => source.policies.extend(entry(&here, value, &mut d)),
                "event" => source.events.extend(entry(&here, value, &mut d)),
                "listener" => source.listeners.extend(entry(&here, value, &mut d)),
                "job" => source.jobs.extend(entry(&here, value, &mut d)),
                "action" => source.actions.extend(entry(&here, value, &mut d)),
                "notification" => source.notifications.extend(entry(&here, value, &mut d)),
                "command" => source.commands.extend(entry(&here, value, &mut d)),
                "service" => source.services.extend(entry(&here, value, &mut d)),
                "request" => source.requests.extend(entry(&here, value, &mut d)),
                "resource" => source.resources.extend(entry(&here, value, &mut d)),
                "controller" => source.controllers.extend(entry(&here, value, &mut d)),
                "schedule" => source.schedules.extend(entry(&here, value, &mut d)),
                "glossary" => source.glossary.extend(entry(&here, value, &mut d)),
                "page" => source.pages.extend(entry(&here, value, &mut d)),
                "form" => source.forms.extend(entry(&here, value, &mut d)),
                "module" => source.modules.extend(entry(&here, value, &mut d)),
                other => {
                    let diag = Diagnostic::new("json", &Span::new(file, ""), format!("unknown kind `{other}`"));
                    d.push(diag.help(format!("kinds: {}", KINDS.join(", "))));
                }
            }
        }
    }
    (source, d)
}

/// How source files are written: one key per line at the top of an entry,
/// and anything short enough kept on one line, so a field or a step reads
/// as a row.
pub fn pretty(value: &Value) -> String {
    let mut out = String::new();
    write(value, 0, 0, true, &mut out);
    out.push('\n');
    out
}

const WIDTH: usize = 100;

/// A value on one line, as the entries write a short one: `{"call": "is.equal", "args": [1, 2]}`.
pub fn inline(value: &Value) -> String {
    match value {
        Value::Array(items) => format!("[{}]", items.iter().map(inline).collect::<Vec<_>>().join(", ")),
        Value::Object(map) => {
            let pairs: Vec<String> =
                map.iter().map(|(k, v)| format!("{}: {}", Value::from(k.as_str()), inline(v))).collect();
            format!("{{{}}}", pairs.join(", "))
        }
        scalar => scalar.to_string(),
    }
}

/// `used` is what is already on the line before the value; `entry` is true
/// for an entry itself, which is always spread out.
fn write(value: &Value, indent: usize, used: usize, entry: bool, out: &mut String) {
    let pad = "  ".repeat(indent + 1);
    let fits = !entry && used + inline(value).len() <= WIDTH;
    match value {
        Value::Object(map) if !map.is_empty() && !fits => {
            out.push_str("{\n");
            for (i, (key, child)) in map.iter().enumerate() {
                let key = format!("{pad}{}: ", Value::from(key.as_str()));
                out.push_str(&key);
                write(child, indent + 1, key.len(), false, out);
                out.push_str(if i + 1 < map.len() { ",\n" } else { "\n" });
            }
            out.push_str(&format!("{}}}", "  ".repeat(indent)));
        }
        // A list of entries, or of rows such as fields and steps: one per line.
        Value::Array(items) if !items.is_empty() && (!fits || items.iter().any(Value::is_object)) => {
            out.push_str("[\n");
            for (i, child) in items.iter().enumerate() {
                out.push_str(&pad);
                write(child, indent + 1, pad.len(), entry, out);
                out.push_str(if i + 1 < items.len() { ",\n" } else { "\n" });
            }
            out.push_str(&format!("{}]", "  ".repeat(indent)));
        }
        other => out.push_str(&inline(other)),
    }
}

// ------------------------------------------------- reading what was written

/// A step into a JSON value: a key of an object, or an item of a list.
#[derive(Debug, Clone, PartialEq)]
enum Seg {
    Key(String),
    Index(usize),
}

/// The key and the keys there are, from serde's "unknown field `x`, expected
/// one of `a`, `b`".
fn unknown_field(message: &str) -> Option<(String, Vec<String>)> {
    let rest = message.strip_prefix("unknown field `")?;
    let (key, rest) = rest.split_once('`')?;
    let expected = rest.split('`').skip(1).step_by(2).map(str::to_string).collect();
    Some((key.to_string(), expected))
}

/// Where in an entry an unknown key is: the object that has it and whose
/// other keys are most like the ones expected there, first in reading order.
fn path_to_key(value: &Value, key: &str, expected: &[String]) -> Option<Vec<Seg>> {
    fn walk(value: &Value, key: &str, expected: &[String], path: &mut Vec<Seg>, best: &mut Option<(usize, Vec<Seg>)>) {
        match value {
            Value::Object(map) => {
                if map.contains_key(key) {
                    let score = map.keys().filter(|k| expected.contains(k)).count();
                    if best.as_ref().is_none_or(|(b, _)| score > *b) {
                        let mut found = path.clone();
                        found.push(Seg::Key(key.to_string()));
                        *best = Some((score, found));
                    }
                }
                for (k, child) in map {
                    path.push(Seg::Key(k.clone()));
                    walk(child, key, expected, path, best);
                    path.pop();
                }
            }
            Value::Array(items) => {
                for (i, child) in items.iter().enumerate() {
                    path.push(Seg::Index(i));
                    walk(child, key, expected, path, best);
                    path.pop();
                }
            }
            _ => {}
        }
    }
    let mut best = None;
    walk(value, key, expected, &mut Vec::new(), &mut best);
    best.map(|(_, path)| path)
}

/// A path as the diagnostics write a place: `fields.total.minimum`, with an
/// item of a list called by its name when it has one, or else by its number.
fn path_words(value: &Value, path: &[Seg]) -> String {
    let mut words = Vec::new();
    let mut here = Some(value);
    for seg in path {
        match seg {
            Seg::Key(key) => {
                words.push(key.clone());
                here = here.and_then(|v| v.get(key));
            }
            Seg::Index(i) => {
                let item = here.and_then(|v| v.get(i));
                let name = item.and_then(|v| v.get("name")).and_then(Value::as_str);
                words.push(name.map(str::to_string).unwrap_or_else(|| (i + 1).to_string()));
                here = item;
            }
        }
    }
    words.join(".")
}

fn remove_at(value: &mut Value, path: &[Seg]) {
    let Some((last, parents)) = path.split_last() else { return };
    let mut here = Some(value);
    for seg in parents {
        here = match seg {
            Seg::Key(key) => here.and_then(|v| v.get_mut(key)),
            Seg::Index(i) => here.and_then(|v| v.get_mut(i)),
        };
    }
    if let (Some(Value::Object(map)), Seg::Key(key)) = (here, last) {
        map.shift_remove(key);
    }
}

/// The line and column, from 1, of what a path leads to in JSON text: the
/// key itself when the path ends at one.
fn position(text: &str, path: &[Seg]) -> Option<(usize, usize)> {
    let at = Scan { b: text.as_bytes(), i: 0 }.find(path)?;
    let before = &text[..at];
    let line = before.matches('\n').count() + 1;
    let col = before.rsplit('\n').next().unwrap_or("").chars().count() + 1;
    Some((line, col))
}

/// Just enough of a JSON reader to find where a value is written, in text
/// that is already known to be JSON.
struct Scan<'a> {
    b: &'a [u8],
    i: usize,
}

impl Scan<'_> {
    fn ws(&mut self) {
        while self.i < self.b.len() && self.b[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
    }

    fn eat(&mut self, c: u8) -> bool {
        self.ws();
        let here = self.b.get(self.i) == Some(&c);
        if here {
            self.i += 1;
        }
        here
    }

    /// A string at the cursor, read as serde reads it.
    fn string(&mut self) -> Option<String> {
        self.ws();
        let start = self.i;
        if self.b.get(self.i) != Some(&b'"') {
            return None;
        }
        self.i += 1;
        while self.i < self.b.len() {
            match self.b[self.i] {
                b'\\' => self.i += 2,
                b'"' => {
                    self.i += 1;
                    let raw = std::str::from_utf8(&self.b[start..self.i]).ok()?;
                    return serde_json::from_str(raw).ok();
                }
                _ => self.i += 1,
            }
        }
        None
    }

    fn skip(&mut self) -> Option<()> {
        self.ws();
        match self.b.get(self.i)? {
            b'"' => self.string().map(|_| ()),
            b'{' | b'[' => {
                let close = if self.b[self.i] == b'{' { b'}' } else { b']' };
                self.i += 1;
                if self.eat(close) {
                    return Some(());
                }
                loop {
                    if close == b'}' {
                        self.string()?;
                        if !self.eat(b':') {
                            return None;
                        }
                    }
                    self.skip()?;
                    if self.eat(close) {
                        return Some(());
                    }
                    if !self.eat(b',') {
                        return None;
                    }
                }
            }
            _ => {
                while self.i < self.b.len() && !b",]} \t\r\n".contains(&self.b[self.i]) {
                    self.i += 1;
                }
                Some(())
            }
        }
    }

    /// The offset of what the path leads to from the value at the cursor.
    fn find(&mut self, path: &[Seg]) -> Option<usize> {
        self.ws();
        let Some((first, rest)) = path.split_first() else { return Some(self.i) };
        match first {
            Seg::Key(key) => {
                if !self.eat(b'{') {
                    return None;
                }
                loop {
                    self.ws();
                    let at = self.i;
                    let name = self.string()?;
                    if !self.eat(b':') {
                        return None;
                    }
                    if &name == key {
                        return if rest.is_empty() { Some(at) } else { self.find(rest) };
                    }
                    self.skip()?;
                    if !self.eat(b',') {
                        return None;
                    }
                }
            }
            Seg::Index(n) => {
                if !self.eat(b'[') {
                    return None;
                }
                for _ in 0..*n {
                    self.skip()?;
                    if !self.eat(b',') {
                        return None;
                    }
                }
                self.find(rest)
            }
        }
    }
}

/// A file that is not JSON, said plainly: what was expected, what was found
/// in its place, and what usually causes that.
fn not_json(file: &str, text: &str, e: &serde_json::Error) -> Diagnostic {
    let said = e.to_string();
    let what = said.split(" at line ").next().unwrap_or(&said).to_string();
    let line = text.lines().nth(e.line().saturating_sub(1)).unwrap_or("");
    // serde counts the column from 1; 0 is the end of the line before.
    let found: Option<String> = match e.column() {
        0 => None,
        col => line.chars().skip(col - 1).collect::<String>().split_whitespace().next().map(|word| {
            let first = word.chars().next().unwrap_or(' ');
            if first.is_alphanumeric() || first == '_' || first == '-' {
                word.chars().take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '-' || *c == '.').collect()
            } else {
                first.to_string()
            }
        }),
    };
    let shown = |f: &str| format!("`{f}`");
    let (message, help): (String, Option<&str>) = match (what.as_str(), found.as_deref()) {
        (_, _) if text.trim().is_empty() => ("the file is empty".into(), Some("a file holds one entry, or a list of entries")),
        (_, _) if e.classify() == serde_json::error::Category::Eof => (
            "the file ends before everything in it is closed".into(),
            Some("a `}` or `]` is missing at the end, or a text is not closed with `\"`"),
        ),
        ("trailing comma", Some(f)) => (
            format!("a comma before {}, where nothing follows it", shown(f)),
            Some("JSON allows no comma after the last item; remove it"),
        ),
        ("key must be a string", Some(",")) => {
            ("a second comma, where a key was expected".into(), Some("remove one of the two commas"))
        }
        ("key must be a string", Some(f)) if f.chars().next().is_some_and(char::is_alphanumeric) => (
            format!("the key {} is not in double quotes", shown(f)),
            Some("write every key in double quotes: `\"name\": …`"),
        ),
        ("expected value", Some(",")) => ("a comma where a value was expected".into(), Some("a comma is doubled, or a value is missing before it")),
        ("expected value", Some("]" | "}")) => (
            format!("{} where a value was expected", shown(found.as_deref().unwrap_or_default())),
            Some("JSON allows no comma after the last item; remove it"),
        ),
        ("expected value", Some("'")) => ("a text in single quotes".into(), Some("JSON writes texts in double quotes: `\"paid\"`")),
        ("expected `,` or `}`" | "expected `,` or `]`", Some(f)) => (
            format!("{what}, but found {}", shown(f)),
            Some("a comma is probably missing at the end of the item before it"),
        ),
        ("expected `:`", Some(f)) => (format!("expected `:` after the key, but found {}", shown(f)), Some("write a key and its value as `\"key\": value`")),
        ("expected ident", _) => (
            "a word JSON does not know".into(),
            Some("values are numbers, texts in double quotes, true, false, null, lists and objects"),
        ),
        ("trailing characters", Some(f)) => (
            format!("more after the end of the entry: {}", shown(f)),
            Some("a file holds one entry, or a list of them in `[ ]`; remove what is left over"),
        ),
        (w, _) if w.starts_with("control character") => (
            "a text runs on past the end of its line".into(),
            Some("close it with `\"` on the same line; a line break inside a text is written `\\n`"),
        ),
        ("invalid escape", Some(f)) => (format!("`\\{f}` is not an escape JSON knows"), Some("a backslash in a text is written `\\\\`")),
        (_, Some(f)) => (format!("{what}, but found {}", shown(f)), None),
        (_, None) => (format!("{what}, at the end of the line"), None),
    };
    let span = Span { file: file.to_string(), at: String::new(), line: e.line(), col: e.column().max(1) };
    let diag = Diagnostic::new("json", &span, format!("this is not valid JSON: {message}"));
    match help {
        Some(help) => diag.help(help),
        None => diag,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn short_rows_stay_on_one_line() {
        let entry = json!({"kind": "model", "name": "Order", "fields": [
            {"name": "number", "type": "text", "unique": true},
            {"name": "status", "type": "enum", "values": ["draft", "paid"], "default": "draft"}
        ]});
        let text = pretty(&entry);
        assert_eq!(
            text,
            "{\n  \"kind\": \"model\",\n  \"name\": \"Order\",\n  \"fields\": [\n    {\"name\": \"number\", \"type\": \"text\", \"unique\": true},\n    {\"name\": \"status\", \"type\": \"enum\", \"values\": [\"draft\", \"paid\"], \"default\": \"draft\"}\n  ]\n}\n"
        );
        assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), entry);
        // A file that holds a list keeps each entry spread out.
        assert!(pretty(&json!([{"kind": "schedule", "when": "hourly", "job": "A"}])).contains("\n    \"kind\": \"schedule\",\n"));
    }
}
