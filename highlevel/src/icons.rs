//! Icons: what marks each thing on the pages.
//!
//! An icon is lucide's, by the name lucide-react exports it under
//! (`Receipt`), or one of the app's own: an SVG in `highlevel/icons/`, named
//! the same way (`Ledger`). The two share one set of names, so a name says
//! which icon it is wherever it is written: in a slot, on a page, on a
//! block, as the brand's mark.
//!
//! What an icon marks is a slot, keyed in `ui.json`'s `icons`:
//!
//! - `Order`: a model, in the navigation, its pages' headers, its empty tables;
//! - `Order.pay`: an endpoint of the model's own, on its button wherever it is drawn;
//! - `Order.status=paid`: a value of an enum field, on its badge, filter and option;
//! - `domain:Sales`: a domain's heading in the navigation;
//! - `notification:OrderPaid`: a notification's line in the bell.
//!
//! A slot the app leaves out takes an icon from the words of its name
//! (`icons/words.txt`): a model always (a table when no word is known), a
//! notification always (a bell), an endpoint and a domain when a word is
//! known, and the values of an enum all together or not at all, so that the
//! badges of one field never mix. The standard actions (create, edit,
//! delete, export, import) are not slots: each is drawn alike on every
//! model, so it is known at a glance wherever it is.
//!
//! lucide's names and shapes are those of the version the starter kits pin,
//! held here (`icons/lucide.txt`), so a name is checked and an icon drawn
//! before `npm install`. Once the app has lucide-react installed, its own
//! list is the one names are held to.

use crate::source::Source;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::OnceLock;

/// Where the app's own icons are kept, one SVG each, named for the icon.
pub const DIR: &str = "highlevel/icons";
/// The largest icon of the app's own.
pub const MAX_BYTES: usize = 64 * 1024;
/// The icon of a model none of whose words is known.
pub const MODEL: &str = "Table2";
/// The icon of a notification none of whose words is known.
pub const NOTIFICATION: &str = "Bell";
/// The icon of a page of the app's own that names none.
pub const PAGE: &str = "LayoutGrid";
/// The standard actions, and the icon each has on every model.
pub const STANDARD: [(&str, &str); 5] = [("create", "Plus"), ("edit", "Pencil"), ("delete", "Trash2"), ("export", "Download"), ("import", "Upload")];

/// What a slot can be, for a refusal to show.
pub const SLOTS: &str = "a model (`Order`), an endpoint (`Order.pay`), a value of an enum (`Order.status=paid`), a domain (`domain:Sales`) or a notification (`notification:OrderPaid`)";

const LUCIDE: &str = include_str!("icons/lucide.txt");
const WORDS: &str = include_str!("icons/words.txt");

// ---------------------------------------------------------------- lucide

/// lucide's icons as held here: each name with its shapes, or `=` and the
/// name an older one now goes by.
fn lucide() -> &'static BTreeMap<&'static str, &'static str> {
    static TABLE: OnceLock<BTreeMap<&'static str, &'static str>> = OnceLock::new();
    TABLE.get_or_init(|| LUCIDE.lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once('\t')).collect())
}

/// Whether lucide has an icon of this name, as held here.
pub fn is_lucide(name: &str) -> bool {
    lucide().contains_key(name)
}

/// Every name lucide-react exports an icon under, as held here.
pub fn lucide_names() -> impl Iterator<Item = &'static str> {
    lucide().keys().copied()
}

/// The name lucide gives an icon now: `Home` is `House`.
pub fn current(name: &str) -> Option<&'static str> {
    let (key, line) = lucide().get_key_value(name)?;
    Some(line.strip_prefix('=').unwrap_or(key))
}

/// An icon's shapes, as SVG elements in a 24 by 24 box, as lucide draws
/// them (in lines of the current colour, 2 wide).
pub fn lucide_shapes(name: &str) -> Option<String> {
    let line = lucide().get(current(name)?)?;
    let mut out = String::new();
    for part in line.split('|') {
        match part.split_once(';') {
            Some((tag, attributes)) if tag.chars().all(|c| c.is_ascii_lowercase()) => {
                out.push('<');
                out.push_str(tag);
                for attribute in attributes.split(';') {
                    let (key, value) = attribute.split_once('=')?;
                    out.push_str(&format!(" {key}=\"{}\"", crate::brand::xml(value)));
                }
                out.push_str("/>");
            }
            _ => out.push_str(&format!("<path d=\"{}\"/>", crate::brand::xml(part))),
        }
    }
    Some(out)
}

/// The names the app's own lucide-react exports icons under, when it is
/// installed: then they are the names an icon is held to.
pub fn installed(root: &Path) -> Option<BTreeSet<String>> {
    crate::brand::lucide_files(root).map(|files| files.into_keys().collect())
}

// ---------------------------------------------------------------- names

/// The icons a name can be: lucide's (the app's lucide-react once it is
/// installed, else the version held here) and the app's own.
pub struct Names<'a> {
    pub installed: Option<&'a BTreeSet<String>>,
    pub own: &'a BTreeMap<String, String>,
}

impl<'a> Names<'a> {
    pub fn of(source: &'a Source) -> Names<'a> {
        Names { installed: source.assets.lucide.as_ref(), own: &source.assets.own }
    }

    pub fn lucide(&self, name: &str) -> bool {
        match self.installed {
            Some(names) => names.contains(name),
            None => is_lucide(name),
        }
    }

    pub fn own(&self, name: &str) -> bool {
        self.own.contains_key(name)
    }

    pub fn has(&self, name: &str) -> bool {
        self.lucide(name) || self.own(name)
    }

    /// Why a name is not an icon, and the way on: the nearest name there is.
    pub fn problem(&self, name: &str) -> Option<(String, String)> {
        if self.has(name) {
            return None;
        }
        let lucide: Vec<&str> = match self.installed {
            Some(names) => names.iter().map(String::as_str).collect(),
            None => lucide_names().collect(),
        };
        let near = crate::check::suggest(name, lucide.into_iter().chain(self.own.keys().map(String::as_str)));
        if !pascal_ok(name) {
            let help = near.unwrap_or_else(|| "icons are named as lucide-react exports them, in PascalCase: `Receipt`, `Users`, `Package`".into());
            return Some((format!("`{name}` is not the name of an icon"), help));
        }
        let help = near.unwrap_or_else(|| "icons are named as lucide-react exports them (`Receipt`, `ShoppingBag`; lucide.dev lists them), or are the app's own, in highlevel/icons/".into());
        Some((format!("there is no icon `{name}`"), help))
    }

    /// A refusal for a name that is not an icon, in a sentence.
    pub fn refusal(&self, name: &str) -> Option<String> {
        self.problem(name).map(|(what, help)| match help.strip_prefix("did you mean") {
            Some(rest) => format!("{}. Did you mean{rest} Nothing was changed.", capitalised(&what)),
            None => format!("{}: {help}. Nothing was changed.", capitalised(&what)),
        })
    }
}

fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// Whether a name is written as an icon's: PascalCase letters and digits.
pub fn pascal_ok(name: &str) -> bool {
    name.chars().next().is_some_and(|c| c.is_ascii_uppercase()) && name.chars().all(|c| c.is_ascii_alphanumeric()) && name.len() <= 60
}

// ---------------------------------------------------------------- words

/// The table of words and the icons they stand for.
fn table() -> &'static BTreeMap<&'static str, &'static str> {
    static TABLE: OnceLock<BTreeMap<&'static str, &'static str>> = OnceLock::new();
    TABLE.get_or_init(|| WORDS.lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once('\t')).collect())
}

/// The words of a name, in lower case: `OrderItem`, `ship_paid`,
/// `out-of-stock`, `PDFReport` (`pdf`, `report`). Digits stand apart.
pub fn words(name: &str) -> Vec<String> {
    let chars: Vec<char> = name.chars().collect();
    let mut out = Vec::new();
    let mut word = String::new();
    for (i, &c) in chars.iter().enumerate() {
        if !c.is_alphanumeric() {
            if !word.is_empty() {
                out.push(std::mem::take(&mut word));
            }
            continue;
        }
        if let Some(&prev) = word.is_empty().then_some(None).unwrap_or_else(|| chars.get(i.wrapping_sub(1))) {
            let next_lower = chars.get(i + 1).is_some_and(|n| n.is_lowercase());
            let breaks = (c.is_uppercase() && (prev.is_lowercase() || prev.is_ascii_digit() || (prev.is_uppercase() && next_lower)))
                || (c.is_ascii_digit() != prev.is_ascii_digit());
            if breaks {
                out.push(std::mem::take(&mut word));
            }
        }
        word.extend(c.to_lowercase());
    }
    if !word.is_empty() {
        out.push(word);
    }
    out
}

/// The forms a word is looked up in: as it is, in the singular, and the
/// verb a past tense or an -ing form comes from (`shipped`, `ship`).
fn forms(word: &str) -> Vec<String> {
    let mut out = vec![word.to_string()];
    let mut add = |form: String| {
        if form.len() >= 2 && !out.contains(&form) {
            out.push(form);
        }
    };
    if let Some(stem) = word.strip_suffix("ies") {
        add(format!("{stem}y"));
    }
    if ["sses", "xes", "ches", "shes", "zes"].iter().any(|end| word.ends_with(end)) {
        add(word[..word.len() - 2].to_string());
    }
    if word.ends_with('s') && !["ss", "us", "is"].iter().any(|end| word.ends_with(end)) {
        add(word[..word.len() - 1].to_string());
    }
    for end in ["ed", "ing"] {
        if let Some(stem) = word.strip_suffix(end) {
            if end == "ed" {
                add(format!("{stem}e"));
            }
            add(stem.to_string());
            if end == "ing" {
                add(format!("{stem}e"));
            }
            // `shipped` and `shipping` are `ship`; `cancelled` is `cancel`.
            let b = stem.as_bytes();
            if b.len() >= 3 && b[b.len() - 1] == b[b.len() - 2] && !b"aeiou".contains(&b[b.len() - 1]) {
                add(stem[..stem.len() - 1].to_string());
            }
        }
    }
    out
}

/// The icon the words of a name stand for, if one does, and lucide (as the
/// app has it) has that icon. `head_first`: the first word is the one that
/// matters, as an endpoint is named for what it does (`ship_paid`); else the
/// last, as a model is named for what it is (`OrderItem`). A phrase of the
/// table wins over its words.
pub fn from_words(name: &str, head_first: bool, has: &dyn Fn(&str) -> bool) -> Option<&'static str> {
    let words = words(name);
    let n = words.len();
    let phrase = |start: usize, len: usize| -> Option<&'static str> {
        let head = words[start..start + len - 1].join(" ");
        forms(&words[start + len - 1]).iter().find_map(|last| {
            let key = if head.is_empty() { last.clone() } else { format!("{head} {last}") };
            table().get(key.as_str()).copied().filter(|icon| has(icon))
        })
    };
    if head_first {
        (0..n).find_map(|start| (1..=3.min(n - start)).rev().find_map(|len| phrase(start, len)))
    } else {
        (1..=n).rev().find_map(|end| (1..=3.min(end)).rev().find_map(|len| phrase(end - len, len)))
    }
}

// ---------------------------------------------------------------- slots

/// What an icon marks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Slot {
    /// A model: `Order`.
    Model(String),
    /// An endpoint of a model's own: `Order.pay`.
    Endpoint(String, String),
    /// A value of an enum field: `Order.status=paid`.
    Value(String, String, String),
    /// A domain's heading in the navigation: `domain:Sales`.
    Domain(String),
    /// A notification in the bell: `notification:OrderPaid`.
    Notification(String),
}

impl Slot {
    /// A slot from its key in `icons`.
    pub fn parse(key: &str) -> Result<Slot, String> {
        let bad = || format!("`{key}` is not something an icon marks: that is {SLOTS}");
        if let Some((kind, name)) = key.split_once(':') {
            return match kind {
                "domain" if !name.is_empty() => Ok(Slot::Domain(name.into())),
                "notification" if !name.is_empty() => Ok(Slot::Notification(name.into())),
                _ => Err(bad()),
            };
        }
        match key.split_once('.') {
            None if !key.is_empty() => Ok(Slot::Model(key.into())),
            Some((model, rest)) if !model.is_empty() && !rest.is_empty() => match rest.split_once('=') {
                Some((field, value)) if !field.is_empty() && !value.is_empty() && !value.contains('=') => Ok(Slot::Value(model.into(), field.into(), value.into())),
                Some(_) => Err(bad()),
                None if !rest.contains('.') => Ok(Slot::Endpoint(model.into(), rest.into())),
                None => Err(bad()),
            },
            _ => Err(bad()),
        }
    }

    /// Its key in `icons`.
    pub fn key(&self) -> String {
        match self {
            Slot::Model(m) => m.clone(),
            Slot::Endpoint(m, e) => format!("{m}.{e}"),
            Slot::Value(m, f, v) => format!("{m}.{f}={v}"),
            Slot::Domain(d) => format!("domain:{d}"),
            Slot::Notification(n) => format!("notification:{n}"),
        }
    }

    /// What it marks, in a word.
    pub fn kind(&self) -> &'static str {
        match self {
            Slot::Model(_) => "model",
            Slot::Endpoint(..) => "endpoint",
            Slot::Value(..) => "value",
            Slot::Domain(_) => "domain",
            Slot::Notification(_) => "notification",
        }
    }

    /// The model it belongs to, if it belongs to one.
    pub fn model(&self) -> Option<&str> {
        match self {
            Slot::Model(m) | Slot::Endpoint(m, _) | Slot::Value(m, _, _) => Some(m),
            _ => None,
        }
    }
}

/// A model, as far as icons go: its endpoints and its fields, each enum
/// with its values.
#[derive(Debug, Default, Clone)]
pub struct ModelNames {
    pub name: String,
    pub endpoints: Vec<String>,
    /// Every field, with its values when it is an enum.
    pub fields: Vec<(String, Option<Vec<String>>)>,
}

/// The kinds of entry whose domains are the app's: a heading in the navigation.
const IN_DOMAINS: [&str; 12] = ["model", "policy", "event", "listener", "job", "action", "notification", "command", "request", "resource", "controller", "page"];

/// What the keys of `icons` can name: the app's models, their endpoints and
/// enums, its domains and its notifications.
#[derive(Debug, Default)]
pub struct Named {
    pub models: Vec<ModelNames>,
    pub domains: Vec<String>,
    pub notifications: Vec<String>,
}

/// Why a key names nothing.
pub enum Miss {
    /// A name that is not there, with the names that are.
    Unknown { what: String, name: String, options: Vec<String> },
    /// Something that is there and takes no icon of its own, and the way on.
    Not { what: String, help: String },
}

impl Miss {
    /// The refusal, in a sentence, with the nearest name there is.
    pub fn sentence(&self) -> String {
        match self {
            Miss::Unknown { what, name, options } => {
                let near = crate::check::suggest(name, options.iter().map(String::as_str)).map(|s| format!(" {}", capitalised(&s))).unwrap_or_default();
                // `endpoint of Order`: Order has no endpoint `pya`.
                match what.split_once(" of ") {
                    Some((thing, owner)) => format!("{owner} has no {thing} `{name}`.{near}"),
                    None => format!("There is no {what} `{name}`.{near}"),
                }
            }
            Miss::Not { what, help } => format!("{}. {}.", capitalised(what), capitalised(help)),
        }
    }
}

impl Named {
    /// What the app's entries name.
    pub fn of(source: &Source) -> Named {
        let mut models: Vec<ModelNames> = source
            .models
            .iter()
            .map(|m| ModelNames {
                name: m.name.clone(),
                endpoints: Vec::new(),
                fields: m.fields.iter().map(|f| (f.name.clone(), (f.kind == "enum").then(|| f.values.clone()))).collect(),
            })
            .collect();
        for c in &source.controllers {
            if !models.iter().any(|m| m.name == c.entity) && c.entity == "User" {
                models.push(ModelNames { name: "User".into(), ..ModelNames::default() });
            }
            if let Some(m) = models.iter_mut().find(|m| m.name == c.entity) {
                for e in &c.endpoints {
                    if !m.endpoints.contains(&e.name) {
                        m.endpoints.push(e.name.clone());
                    }
                }
            }
        }
        let mut domains: Vec<String> = Vec::new();
        let all = [
            source.models.iter().map(|e| e.domain.clone()).collect::<Vec<_>>(),
            source.policies.iter().map(|e| e.domain.clone()).collect(),
            source.events.iter().map(|e| e.domain.clone()).collect(),
            source.listeners.iter().map(|e| e.domain.clone()).collect(),
            source.jobs.iter().map(|e| e.domain.clone()).collect(),
            source.actions.iter().map(|e| e.domain.clone()).collect(),
            source.notifications.iter().map(|e| e.domain.clone()).collect(),
            source.commands.iter().map(|e| e.domain.clone()).collect(),
            source.requests.iter().map(|e| e.domain.clone()).collect(),
            source.resources.iter().map(|e| e.domain.clone()).collect(),
            source.controllers.iter().map(|e| e.domain.clone()).collect(),
            source.pages.iter().map(|e| e.domain.clone()).collect(),
        ];
        for domain in all.into_iter().flatten().flatten() {
            if !domains.contains(&domain) {
                domains.push(domain);
            }
        }
        domains.sort();
        Named { models, domains, notifications: source.notifications.iter().map(|n| n.name.clone()).collect() }
    }

    /// What entries name, read as they are written: for a change that
    /// reaches across them before they are read again.
    pub fn of_entries<'e>(entries: impl Iterator<Item = &'e Map<String, Value>>) -> Named {
        let text = |e: &Map<String, Value>, key: &str| e.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
        let mut named = Named::default();
        let mut endpoints: Vec<(String, String)> = Vec::new();
        for e in entries {
            let kind = e.get("kind").and_then(Value::as_str).unwrap_or_default();
            if let Some(domain) = e.get("domain").and_then(Value::as_str).filter(|_| IN_DOMAINS.contains(&kind)) {
                if !named.domains.iter().any(|d| d == domain) {
                    named.domains.push(domain.to_string());
                }
            }
            match e.get("kind").and_then(Value::as_str) {
                Some("model") => {
                    let fields = e
                        .get("fields")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                        .map(|f| {
                            let values = f.get("values").and_then(Value::as_array).map(|v| v.iter().filter_map(|x| x.as_str().map(String::from)).collect());
                            (f["name"].as_str().unwrap_or_default().to_string(), values.filter(|_| f["type"] == "enum"))
                        })
                        .collect();
                    named.models.push(ModelNames { name: text(e, "name"), endpoints: Vec::new(), fields });
                }
                Some("controller") => {
                    for endpoint in e.get("endpoints").and_then(Value::as_array).into_iter().flatten() {
                        endpoints.push((text(e, "model"), endpoint["name"].as_str().unwrap_or_default().to_string()));
                    }
                }
                Some("notification") => named.notifications.push(text(e, "name")),
                _ => {}
            }
        }
        for (model, endpoint) in endpoints {
            if model == "User" && !named.models.iter().any(|m| m.name == "User") {
                named.models.push(ModelNames { name: "User".into(), ..ModelNames::default() });
            }
            if let Some(m) = named.models.iter_mut().find(|m| m.name == model) {
                if !m.endpoints.contains(&endpoint) {
                    m.endpoints.push(endpoint);
                }
            }
        }
        named.domains.sort();
        named
    }

    fn model(&self, name: &str) -> Option<&ModelNames> {
        self.models.iter().find(|m| m.name == name)
    }

    /// Whether a slot names something the app has, and if not, why.
    pub fn check(&self, slot: &Slot) -> Result<(), Miss> {
        let unknown = |what: &str, name: &str, options: Vec<String>| Err(Miss::Unknown { what: what.into(), name: name.into(), options });
        let model_of = |name: &str| -> Result<&ModelNames, Miss> {
            self.model(name).ok_or_else(|| Miss::Unknown { what: "model".into(), name: name.into(), options: self.models.iter().map(|m| m.name.clone()).collect() })
        };
        match slot {
            // The kit's users are there whether the app has an entry for them or not.
            Slot::Model(m) if m == "User" => Ok(()),
            Slot::Model(m) => model_of(m).map(|_| ()),
            Slot::Endpoint(model, e) => {
                let m = model_of(model)?;
                if m.endpoints.contains(e) {
                    return Ok(());
                }
                let others = if m.endpoints.is_empty() { format!("{model} has no endpoints of its own") } else { format!("{model}'s own endpoints take icons: {}", m.endpoints.join(", ")) };
                if let Some((_, icon)) = STANDARD.iter().find(|(name, _)| name == e).or_else(|| ["update", "list", "show"].contains(&e.as_str()).then_some(&("", ""))) {
                    let drawn = if icon.is_empty() { "alike".to_string() } else { format!("with {icon}") };
                    return Err(Miss::Not { what: format!("`{e}` is a standard action, drawn {drawn} on every model so that it reads the same everywhere"), help: others });
                }
                if let Some((field, values)) = m.fields.iter().find(|(f, _)| f == e) {
                    let help = match values {
                        Some(values) => format!("its values take icons: `{model}.{field}={}`", values.first().map(String::as_str).unwrap_or("value")),
                        None => format!("only the values of an enum take icons, and endpoints; {others}"),
                    };
                    return Err(Miss::Not { what: format!("`{model}.{field}` is a field"), help });
                }
                unknown(&format!("endpoint of {model}"), e, m.endpoints.clone())
            }
            Slot::Value(model, field, value) => {
                let m = model_of(model)?;
                let Some((_, values)) = m.fields.iter().find(|(f, _)| f == field) else {
                    return unknown(&format!("field of {model}"), field, m.fields.iter().filter(|(_, v)| v.is_some()).map(|(f, _)| f.clone()).collect());
                };
                let Some(values) = values else {
                    return Err(Miss::Not { what: format!("`{model}.{field}` is not an enum"), help: "only the values of an enum take icons, for its badges, its filter and its options".into() });
                };
                if values.contains(value) {
                    Ok(())
                } else {
                    unknown(&format!("value of {model}.{field}"), value, values.clone())
                }
            }
            Slot::Domain(d) => {
                if self.domains.contains(d) {
                    Ok(())
                } else {
                    unknown("domain", d, self.domains.clone())
                }
            }
            Slot::Notification(n) => {
                if self.notifications.contains(n) {
                    Ok(())
                } else {
                    unknown("notification", n, self.notifications.clone())
                }
            }
        }
    }

    /// Whether a key names something the app has.
    pub fn names(&self, key: &str) -> bool {
        Slot::parse(key).is_ok_and(|slot| self.check(&slot).is_ok())
    }
}

// ---------------------------------------------------------------- resolved

/// A slot's icon, as the pages draw it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Icon {
    /// lucide-react's name for it, or the name of one of the app's own.
    pub name: String,
    /// One of the app's own, in `highlevel/icons/`.
    pub own: bool,
    /// Chosen in `ui.json`; else it is the default the words of the name give.
    pub set: bool,
}

/// Read as the manifest holds it, or as an older one did: a model's icon by
/// its name alone, as chosen.
impl<'de> Deserialize<'de> for Icon {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Icon, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Full {
            name: String,
            #[serde(default)]
            own: bool,
            #[serde(default)]
            set: bool,
        }
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Form {
            Name(String),
            Full(Full),
        }
        Ok(match Form::deserialize(d)? {
            Form::Name(name) => Icon { name, own: false, set: true },
            Form::Full(f) => Icon { name: f.name, own: f.own, set: f.set },
        })
    }
}

/// Every slot the app has, with its icon: the one set for it, else its
/// default, else none. A key set for something not listed (the kit's
/// `User`) comes after the rest.
pub fn resolve(named: &Named, set: &BTreeMap<String, String>, names: &Names) -> Vec<(Slot, Option<Icon>)> {
    let chosen = |slot: &Slot| set.get(&slot.key()).map(|n| Icon { name: n.clone(), own: names.own(n), set: true });
    let has = |icon: &str| names.lucide(icon);
    let default = |name: &str, head_first: bool| from_words(name, head_first, &has).map(|n| Icon { name: n.to_string(), own: false, set: false });
    let fallback = |icon: &str| Some(Icon { name: icon.to_string(), own: false, set: false });
    let mut out: Vec<(Slot, Option<Icon>)> = Vec::new();
    for m in &named.models {
        let slot = Slot::Model(m.name.clone());
        let icon = chosen(&slot).or_else(|| default(&m.name, false)).or_else(|| fallback(MODEL));
        out.push((slot, icon));
        for e in &m.endpoints {
            let slot = Slot::Endpoint(m.name.clone(), e.clone());
            let icon = chosen(&slot).or_else(|| default(e, true));
            out.push((slot, icon));
        }
        for (field, values) in &m.fields {
            let Some(values) = values else { continue };
            let slots: Vec<Slot> = values.iter().map(|v| Slot::Value(m.name.clone(), field.clone(), v.clone())).collect();
            let icons: Vec<Option<Icon>> = slots.iter().zip(values).map(|(slot, v)| chosen(slot).or_else(|| default(v, false))).collect();
            // All the values of a field, or none of their defaults.
            let whole = icons.iter().all(Option::is_some);
            out.extend(slots.into_iter().zip(icons).map(|(slot, icon)| (slot, if whole { icon } else { icon.filter(|i| i.set) })));
        }
    }
    for d in &named.domains {
        let slot = Slot::Domain(d.clone());
        let icon = chosen(&slot).or_else(|| default(d, false));
        out.push((slot, icon));
    }
    for n in &named.notifications {
        let slot = Slot::Notification(n.clone());
        let icon = chosen(&slot).or_else(|| default(n, false)).or_else(|| fallback(NOTIFICATION));
        out.push((slot, icon));
    }
    for (key, name) in set {
        if !out.iter().any(|(slot, _)| slot.key() == *key) {
            if let Ok(slot) = Slot::parse(key) {
                out.push((slot, Some(Icon { name: name.clone(), own: names.own(name), set: true })));
            }
        }
    }
    out
}

/// Every slot of the app's entries, with its icon.
pub fn of(source: &Source) -> Vec<(Slot, Option<Icon>)> {
    let set = source.ui.as_ref().map(|u| u.icons.clone()).unwrap_or_default();
    resolve(&Named::of(source), &set, &Names::of(source))
}

/// The icon a model is drawn with, where the manifest gives none: from the
/// words of its name, or a table.
pub fn model_default(model: &str) -> &'static str {
    from_words(model, false, &is_lucide).unwrap_or(MODEL)
}

// ---------------------------------------------------------------- keeping keys true

/// Give the keys of an `icons` object new names, keeping their order:
/// `change` gives a slot's new key, or none to keep it.
pub fn rename_keys(icons: &mut Map<String, Value>, change: &dyn Fn(&Slot) -> Option<Slot>) {
    *icons = std::mem::take(icons)
        .into_iter()
        .map(|(key, value)| match Slot::parse(&key).ok().and_then(|slot| change(&slot)) {
            Some(slot) => (slot.key(), value),
            None => (key, value),
        })
        .collect();
}

/// Take out the keys that name nothing the app has any more. The keys taken out.
pub fn prune(icons: &mut Map<String, Value>, named: &Named) -> Vec<String> {
    let gone: Vec<String> = icons.keys().filter(|key| !named.names(key)).cloned().collect();
    for key in &gone {
        icons.shift_remove(key);
    }
    gone
}

// ---------------------------------------------------------------- the app's own

/// The app's own icons in a project, by name.
pub fn own(root: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let Ok(entries) = std::fs::read_dir(root.join(DIR)) else { return out };
    for entry in entries.flatten() {
        let file = entry.file_name().to_string_lossy().to_string();
        if let Some(name) = file.strip_suffix(".svg").filter(|_| entry.path().is_file()) {
            if let Ok(text) = std::fs::read_to_string(entry.path()) {
                out.insert(name.to_string(), text);
            }
        }
    }
    out
}

/// Where an icon of the app's own is kept.
pub fn own_path(name: &str) -> String {
    format!("{DIR}/{name}.svg")
}

/// Why a name cannot be an icon of the app's own, if it cannot. `app` is
/// the app's name, for a name to suggest in place of lucide's.
pub fn own_name_problem(name: &str, names: &Names, app: &str) -> Option<String> {
    if !pascal_ok(name) || name.len() > 40 {
        return Some(format!("`{name}` cannot name an icon: it is written in PascalCase, letters and digits, as lucide's are: `Ledger`, `ShopMark`"));
    }
    if names.lucide(name) {
        let prefix = crate::names::studly(app);
        let prefix = if pascal_ok(&prefix) && prefix != name { prefix } else { "My".to_string() };
        let other = format!("{prefix}{name}");
        return Some(format!("`{name}` is lucide's: an icon of your own takes a name lucide does not have, so that each name is one icon, such as `{other}`"));
    }
    None
}

/// Why an SVG cannot be an icon of the app's own, if it cannot: it is drawn
/// inside the pages, so nothing in it may run, load or reach past it.
pub fn own_problem(svg: &str) -> Option<String> {
    if svg.len() > MAX_BYTES {
        return Some(format!("the SVG is {} KB; an icon may be at most {} KB", svg.len().div_ceil(1024), MAX_BYTES / 1024));
    }
    if let Some(problem) = crate::brand::svg_problem_of(svg, "an icon") {
        return Some(problem);
    }
    let lower = svg.to_ascii_lowercase();
    if lower.contains("<style") {
        return Some("the SVG holds a <style> element, which would style the whole page the icon is drawn in; give its shapes their colours as attributes (fill, stroke)".into());
    }
    if lower.contains("<image") {
        return Some("the SVG holds a picture (<image>); an icon is drawn in shapes, in the colour of the text around it".into());
    }
    None
}

/// An SVG as the app keeps its own icons: drawn as lucide's are, in a square
/// box, in the colour of the text around it (`currentColor` where it was
/// black, or had no colour), its ids its own (`ledger-…`), and nothing
/// around it that a browser does not draw.
pub fn import_own(name: &str, bytes: &[u8]) -> Result<String, String> {
    if bytes.is_empty() {
        return Err("the file is empty".into());
    }
    if bytes.len() > MAX_BYTES {
        return Err(format!("the file is {} KB; an icon may be at most {} KB", bytes.len().div_ceil(1024), MAX_BYTES / 1024));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| "the file is not an SVG; an icon of your own is one".to_string())?.trim_start_matches('\u{feff}');
    if let Some(problem) = own_problem(text) {
        return Err(problem);
    }
    let (attributes, body) = root(text).ok_or("the SVG's <svg> element is not closed")?;
    let [x, y, w, h] = view_box(&attributes)?;
    // A square box, the drawing in its middle.
    let (x, y, side) = if w > h { (x, y - (w - h) / 2.0, w) } else { (x - (h - w) / 2.0, y, h) };
    let mut paint: Vec<(String, String)> = Vec::new();
    let style = attributes.iter().find(|(k, _)| k == "style").map(|(_, v)| declarations(v)).unwrap_or_default();
    for key in PAINT {
        let value = style.iter().find(|(k, _)| k == key).or_else(|| attributes.iter().find(|(k, _)| k == key)).map(|(_, v)| v.clone());
        if let Some(value) = value {
            paint.push((key.to_string(), if black(&value) { "currentColor".into() } else { value }));
        }
    }
    // What has no colour of its own is drawn black: in the text's colour, here.
    if !paint.iter().any(|(k, _)| k == "fill") {
        paint.insert(0, ("fill".into(), "currentColor".into()));
    }
    let prefix = crate::names::snake(name).replace('_', "-");
    let body = repaint(&without_comments(&body), &prefix);
    // One element to a line, as written, without the indentation around it.
    let body: Vec<&str> = body.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let paint: String = paint.iter().map(|(k, v)| format!(" {k}=\"{}\"", attr(v))).collect();
    let out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{} {} {} {}\"{paint}>\n{}\n</svg>\n",
        number(x),
        number(y),
        number(side),
        number(side),
        body.join("\n")
    );
    match own_problem(&out) {
        Some(problem) => Err(problem),
        None => Ok(out),
    }
}

/// An icon of the app's own, taken apart to be drawn: its box, the colours
/// and lines its `<svg>` gives everything in it, and what it holds.
#[derive(Debug, Clone, PartialEq)]
pub struct OwnParts {
    pub view_box: String,
    pub paint: Vec<(String, String)>,
    pub body: String,
}

pub fn own_parts(svg: &str) -> Option<OwnParts> {
    let (attributes, body) = root(svg)?;
    let view_box = attributes.iter().find(|(k, _)| k == "viewBox").map(|(_, v)| v.clone()).unwrap_or_else(|| "0 0 24 24".into());
    let paint = PAINT.iter().filter_map(|key| attributes.iter().find(|(k, _)| k == key).cloned()).collect();
    Some(OwnParts { view_box, paint, body: body.trim().to_string() })
}

/// What an `<svg>` gives everything in it, as lucide's do.
const PAINT: [&str; 11] = [
    "fill",
    "stroke",
    "stroke-width",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-miterlimit",
    "stroke-dasharray",
    "fill-rule",
    "clip-rule",
    "fill-opacity",
    "stroke-opacity",
];

/// The attributes of a start tag's inside: `a="1" b='2' c`.
fn attributes(tag: &str) -> Vec<(String, String)> {
    let b = tag.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        while i < b.len() && (b[i].is_ascii_whitespace() || b[i] == b'/') {
            i += 1;
        }
        let start = i;
        while i < b.len() && !b[i].is_ascii_whitespace() && !matches!(b[i], b'=' | b'/' | b'>') {
            i += 1;
        }
        if start == i {
            i += 1;
            continue;
        }
        let key = tag[start..i].to_string();
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i < b.len() && b[i] == b'=' {
            i += 1;
            while i < b.len() && b[i].is_ascii_whitespace() {
                i += 1;
            }
            let value = if i < b.len() && (b[i] == b'"' || b[i] == b'\'') {
                let quote = b[i];
                let from = i + 1;
                i = from;
                while i < b.len() && b[i] != quote {
                    i += 1;
                }
                let v = tag[from..i.min(b.len())].to_string();
                i += 1;
                v
            } else {
                let from = i;
                while i < b.len() && !b[i].is_ascii_whitespace() {
                    i += 1;
                }
                tag[from..i].to_string()
            };
            out.push((key, value));
        } else {
            out.push((key, String::new()));
        }
    }
    out
}

/// Where a tag that starts at `at` ends: its `>`, outside quotes.
fn tag_end(text: &str, at: usize) -> Option<usize> {
    let mut quote: Option<u8> = None;
    for (i, &c) in text.as_bytes().iter().enumerate().skip(at) {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == b'"' || c == b'\'' => quote = Some(c),
            None if c == b'>' => return Some(i),
            None => {}
        }
    }
    None
}

/// The outer `<svg>`'s attributes, and what it holds.
fn root(text: &str) -> Option<(Vec<(String, String)>, String)> {
    let lower = text.to_ascii_lowercase();
    let start = lower.match_indices("<svg").map(|(i, _)| i).find(|&i| lower.as_bytes().get(i + 4).is_some_and(|c| c.is_ascii_whitespace() || *c == b'>' || *c == b'/'))?;
    let end = tag_end(text, start)?;
    let closed = text[..end].ends_with('/');
    let attributes = attributes(&text[start + 4..if closed { end - 1 } else { end }]);
    if closed {
        return Some((attributes, String::new()));
    }
    let close = lower.rfind("</svg")?;
    (close > end).then(|| (attributes, text[end + 1..close].to_string()))
}

/// The box an `<svg>` draws in: its viewBox, else its width and height.
fn view_box(attributes: &[(String, String)]) -> Result<[f64; 4], String> {
    let get = |key: &str| attributes.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v.trim().to_string());
    let no_size = "the SVG has no size: its <svg> needs a viewBox, such as viewBox=\"0 0 24 24\"".to_string();
    if let Some(vb) = get("viewBox") {
        let numbers: Vec<f64> = vb.split(|c: char| c.is_whitespace() || c == ',').filter(|s| !s.is_empty()).filter_map(|s| s.parse().ok()).collect();
        return match numbers.as_slice() {
            [x, y, w, h] if *w > 0.0 && *h > 0.0 && [x, y, w, h].iter().all(|n| n.is_finite()) => Ok([*x, *y, *w, *h]),
            _ => Err(format!("the SVG's viewBox `{vb}` is not four numbers, its width and height above 0")),
        };
    }
    let size = |key: &str| get(key).and_then(|v| v.trim_end_matches("px").trim().parse::<f64>().ok()).filter(|v| *v > 0.0 && v.is_finite());
    match (size("width"), size("height")) {
        (Some(w), Some(h)) => Ok([0.0, 0.0, w, h]),
        _ => Err(no_size),
    }
}

/// The declarations of a `style` attribute.
fn declarations(style: &str) -> Vec<(String, String)> {
    style
        .split(';')
        .filter_map(|d| d.split_once(':'))
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
        .filter(|(k, v)| !k.is_empty() && !v.is_empty())
        .collect()
}

/// Whether a colour is black, as most drawing programs write it.
fn black(value: &str) -> bool {
    let v: String = value.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_lowercase();
    matches!(v.as_str(), "#000" | "#000000" | "#000f" | "#000000ff" | "black" | "rgb(0,0,0)")
}

fn without_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("<!--") {
        out.push_str(&rest[..at]);
        rest = rest[at..].find("-->").map_or("", |end| &rest[at + end + 3..]);
    }
    out.push_str(rest);
    out
}

/// An attribute's value, in double quotes.
fn attr(value: &str) -> String {
    value.replace('"', "&quot;")
}

/// Every tag of a drawing again, black made the text's colour and each id
/// made the icon's own, so that two icons on one page never share one.
fn repaint(body: &str, prefix: &str) -> String {
    let colours = ["fill", "stroke", "stop-color", "flood-color", "lighting-color", "color"];
    let own_ids = |value: &str| -> String {
        let mut v = value.replace("url(#", &format!("url(#{prefix}-"));
        if let Some(id) = v.strip_prefix('#') {
            v = format!("#{prefix}-{id}");
        }
        v
    };
    let mut out = String::with_capacity(body.len());
    let mut i = 0;
    while let Some(at) = body[i..].find('<') {
        let start = i + at;
        out.push_str(&body[i..start]);
        let rest = &body[start..];
        // Ends, character data and the like go through as they are.
        if rest.starts_with("</") || rest.starts_with("<!") || rest.starts_with("<?") {
            let end = if rest.starts_with("<![CDATA[") { rest.find("]]>").map(|e| e + 2) } else { tag_end(body, start).map(|e| e - start) };
            let Some(end) = end else {
                out.push_str(rest);
                return out;
            };
            out.push_str(&rest[..=end]);
            i = start + end + 1;
            continue;
        }
        let Some(end) = tag_end(body, start) else {
            out.push_str(rest);
            return out;
        };
        let inner = &body[start + 1..end];
        let closed = inner.ends_with('/');
        let inner = inner.trim_end_matches('/');
        let name_end = inner.find(|c: char| c.is_whitespace()).unwrap_or(inner.len());
        let name = &inner[..name_end];
        out.push('<');
        out.push_str(name);
        for (key, value) in attributes(&inner[name_end..]) {
            let lower = key.to_ascii_lowercase();
            let value = if colours.contains(&lower.as_str()) && black(&value) {
                "currentColor".to_string()
            } else if lower == "style" {
                declarations(&value)
                    .into_iter()
                    .map(|(k, v)| format!("{k}:{}", if colours.contains(&k.as_str()) && black(&v) { "currentColor".to_string() } else { own_ids(&v) }))
                    .collect::<Vec<_>>()
                    .join(";")
            } else if lower == "id" {
                format!("{prefix}-{value}")
            } else if lower == "href" || lower == "xlink:href" || value.contains("url(#") {
                own_ids(&value)
            } else {
                value
            };
            out.push_str(&format!(" {key}=\"{}\"", attr(&value)));
        }
        out.push_str(if closed { "/>" } else { ">" });
        i = end + 1;
    }
    out.push_str(&body[i..]);
    out
}

fn number(v: f64) -> String {
    let s = format!("{v:.4}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".to_string() } else { s.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none() -> BTreeMap<String, String> {
        BTreeMap::new()
    }

    #[test]
    fn lucide_is_held_here_with_its_older_names() {
        assert!(is_lucide("Receipt") && is_lucide("LayoutGrid") && is_lucide("Table2"));
        // An older name is still a name lucide-react exports, for the icon it now names.
        assert!(is_lucide("Home"));
        assert_eq!(current("Home"), Some("House"));
        assert_eq!(current("Receipt"), Some("Receipt"));
        assert!(!is_lucide("ReceiptIcon") && !is_lucide("LucideReceipt") && !is_lucide("receipt"));
        assert!(lucide_names().count() > 1700);
        assert_eq!(lucide_shapes("X").unwrap(), "<path d=\"M18 6 6 18\"/><path d=\"m6 6 12 12\"/>");
        assert!(lucide_shapes("CirclePlay").unwrap().contains("<polygon points=\"10 8 16 12 10 16 10 8\"/>"));
        assert_eq!(lucide_shapes("Home"), lucide_shapes("House"));
        assert_eq!(lucide_shapes("Nope"), None);
    }

    #[test]
    fn every_word_stands_for_an_icon_lucide_has_by_its_name_now() {
        assert!(table().len() >= 600, "{}", table().len());
        for (word, icon) in table() {
            assert_eq!(current(icon), Some(*icon), "`{word}` stands for `{icon}`, which is not one of lucide's names now");
            assert!(!word.is_empty() && word.chars().all(|c| c.is_ascii_lowercase() || c == ' '), "`{word}`");
            assert!(words(word).len() <= 3, "`{word}`");
        }
    }

    #[test]
    fn names_are_split_into_their_words() {
        assert_eq!(words("OrderItem"), ["order", "item"]);
        assert_eq!(words("ship_paid"), ["ship", "paid"]);
        assert_eq!(words("out-of-stock"), ["out", "of", "stock"]);
        assert_eq!(words("PDFReport"), ["pdf", "report"]);
        assert_eq!(words("Order2Lines"), ["order", "2", "lines"]);
        assert_eq!(words("Sales"), ["sales"]);
    }

    #[test]
    fn a_name_gives_the_icon_its_word_stands_for() {
        let any = |_: &str| true;
        for (name, head_first, icon) in [
            ("Order", false, "Receipt"),
            ("Customer", false, "Users"),
            ("Product", false, "Package"),
            ("Invoice", false, "FileText"),
            ("User", false, "User"),
            ("Payment", false, "CreditCard"),
            ("OrderItem", false, "Package"),
            ("Categories", false, "Shapes"),
            ("Sales", false, "BadgeDollarSign"),
            ("OrderPaid", false, "CircleCheck"),
            ("OrderShipped", false, "Truck"),
            ("pay", true, "CreditCard"),
            ("ship_paid", true, "Truck"),
            ("mark_shipped", true, "Truck"),
            ("cancel", true, "X"),
            ("refund", true, "Undo2"),
            ("approve", true, "Check"),
            ("archive", true, "Archive"),
            ("exported", false, "Download"),
            ("draft", false, "FilePen"),
            ("paid", false, "CircleCheck"),
            ("pending", false, "Clock"),
            ("shipped", false, "Truck"),
            ("cancelled", false, "CircleX"),
            ("out_of_stock", false, "PackageX"),
            ("in_progress", false, "LoaderCircle"),
        ] {
            assert_eq!(from_words(name, head_first, &any), Some(icon), "{name}");
        }
        assert_eq!(from_words("frobnicate", true, &any), None);
        assert_eq!(from_words("Zorp", false, &any), None);
        // An icon the app's lucide-react does not have is no default.
        assert_eq!(from_words("Order", false, &|icon| icon != "Receipt"), None);
        assert_eq!(model_default("Zorp"), "Table2");
    }

    fn shop() -> Named {
        Named {
            models: vec![
                ModelNames {
                    name: "Order".into(),
                    endpoints: vec!["pay".into(), "frobnicate".into()],
                    fields: vec![
                        ("number".into(), None),
                        ("status".into(), Some(vec!["draft".into(), "paid".into(), "shipped".into()])),
                        ("mood".into(), Some(vec!["paid".into(), "zorp".into()])),
                    ],
                },
                ModelNames { name: "Zorp".into(), ..ModelNames::default() },
            ],
            domains: vec!["Sales".into(), "Zone".into()],
            notifications: vec!["OrderPaid".into(), "Zorped".into()],
        }
    }

    #[test]
    fn every_slot_has_its_icon_set_or_by_default() {
        let own: BTreeMap<String, String> = [("Ledger".to_string(), String::new())].into();
        let names = Names { installed: None, own: &own };
        let set: BTreeMap<String, String> = [("Zorp".to_string(), "Ledger".to_string()), ("Order.frobnicate".to_string(), "Sparkles".to_string())].into();
        let all: BTreeMap<String, Option<Icon>> = resolve(&shop(), &set, &names).into_iter().map(|(s, i)| (s.key(), i)).collect();
        let icon = |key: &str| all[key].as_ref().map(|i| (i.name.as_str(), i.own, i.set));
        assert_eq!(icon("Order"), Some(("Receipt", false, false)));
        assert_eq!(icon("Zorp"), Some(("Ledger", true, true)));
        assert_eq!(icon("Order.pay"), Some(("CreditCard", false, false)));
        assert_eq!(icon("Order.frobnicate"), Some(("Sparkles", false, true)));
        assert_eq!(icon("Order.status=draft"), Some(("FilePen", false, false)));
        assert_eq!(icon("Order.status=shipped"), Some(("Truck", false, false)));
        // Not every value of `mood` is known, so none of them has a default.
        assert_eq!(icon("Order.mood=paid"), None);
        assert_eq!(icon("Order.mood=zorp"), None);
        assert_eq!(icon("domain:Sales"), Some(("BadgeDollarSign", false, false)));
        assert_eq!(icon("domain:Zone"), None);
        assert_eq!(icon("notification:OrderPaid"), Some(("CircleCheck", false, false)));
        assert_eq!(icon("notification:Zorped"), Some(("Bell", false, false)));
        // One value set completes the field: the rest keep their defaults.
        let set: BTreeMap<String, String> = [("Order.mood=zorp".to_string(), "Sparkles".to_string())].into();
        let all: BTreeMap<String, Option<Icon>> = resolve(&shop(), &set, &names).into_iter().map(|(s, i)| (s.key(), i)).collect();
        assert_eq!(all["Order.mood=paid"].as_ref().map(|i| i.name.as_str()), Some("CircleCheck"));
        assert!(resolve(&shop(), &none(), &names).iter().all(|(s, _)| shop().names(&s.key())));
    }

    #[test]
    fn a_key_names_something_or_says_what_is_near() {
        let named = shop();
        for key in ["Order", "User", "Order.pay", "Order.status=paid", "domain:Sales", "notification:OrderPaid"] {
            assert!(named.names(key), "{key}");
        }
        let said = |key: &str| named.check(&Slot::parse(key).unwrap()).err().unwrap().sentence();
        assert_eq!(said("Ordr"), "There is no model `Ordr`. Did you mean `Order`?");
        assert_eq!(said("Order.pya"), "Order has no endpoint `pya`. Did you mean `pay`?");
        assert_eq!(said("Order.status=payd"), "Order.status has no value `payd`. Did you mean `paid`?");
        assert_eq!(said("domain:Sale"), "There is no domain `Sale`. Did you mean `Sales`?");
        assert_eq!(said("Order.create"), "`create` is a standard action, drawn with Plus on every model so that it reads the same everywhere. Order's own endpoints take icons: pay, frobnicate.");
        assert!(said("Order.status").contains("`Order.status` is a field. Its values take icons: `Order.status=draft`."), "{}", said("Order.status"));
        assert!(said("Order.number=x").starts_with("`Order.number` is not an enum"));
        for bad in ["", "Order.", "Order.a.b", "Order.status=", "kind:Order", "domain:", "Order.a=b=c"] {
            assert!(Slot::parse(bad).is_err(), "{bad}");
        }
        assert_eq!(Slot::parse("Order.status=paid").unwrap(), Slot::Value("Order".into(), "status".into(), "paid".into()));
        for key in ["Order", "Order.pay", "Order.status=paid", "domain:Sales", "notification:OrderPaid"] {
            assert_eq!(Slot::parse(key).unwrap().key(), key);
        }
    }

    #[test]
    fn an_icon_name_is_lucides_or_the_apps_own_or_near_one() {
        let own: BTreeMap<String, String> = [("Ledger".to_string(), String::new())].into();
        let names = Names { installed: None, own: &own };
        assert!(names.problem("Receipt").is_none() && names.problem("Ledger").is_none() && names.problem("Home").is_none());
        assert_eq!(names.problem("receipt").unwrap().1, "did you mean `Receipt`?");
        assert_eq!(names.problem("Reciept").unwrap().1, "did you mean `Receipt`?");
        assert_eq!(names.problem("Ledgr").unwrap().1, "did you mean `Ledger`?");
        assert!(names.problem("not an icon").unwrap().0.contains("is not the name of an icon"));
        // Once lucide-react is installed, its own names are the ones that count.
        let installed: BTreeSet<String> = ["Receipt".to_string()].into();
        let names = Names { installed: Some(&installed), own: &own };
        assert!(names.problem("Receipt").is_none() && names.problem("Users").is_some());
        assert!(own_name_problem("Receipt", &Names { installed: None, own: &own }, "shop").unwrap().contains("such as `ShopReceipt`"));
        assert!(own_name_problem("ledger", &names, "shop").is_some());
        assert!(own_name_problem("Ledger", &names, "shop").is_none());
    }

    #[test]
    fn an_svg_of_your_own_is_drawn_as_lucides_are() {
        let svg = "<?xml version=\"1.0\"?>\n<!-- made by hand -->\n<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" width=\"32px\" height=\"16\" class=\"x\">\n  <defs><linearGradient id=\"g\"><stop stop-color=\"#000\"/></linearGradient></defs>\n  <path d=\"M0 0h32v16z\" fill=\"black\" style=\"stroke: #000000; opacity: .5\"/>\n  <rect width=\"4\" height=\"4\" fill=\"url(#g)\"/><use xlink:href=\"#g\"/>\n</svg>";
        let out = import_own("CashBook", svg.as_bytes()).unwrap();
        assert!(out.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 -8 32 32\" fill=\"currentColor\">\n<defs>"), "{out}");
        assert!(out.contains("<linearGradient id=\"cash-book-g\"><stop stop-color=\"currentColor\"/>"), "{out}");
        assert!(out.contains("<path d=\"M0 0h32v16z\" fill=\"currentColor\" style=\"stroke:currentColor;opacity:.5\"/>"), "{out}");
        assert!(out.contains("fill=\"url(#cash-book-g)\"/><use xlink:href=\"#cash-book-g\"/>"), "{out}");
        assert!(!out.contains("made by hand") && !out.contains("class=") && out.ends_with("\n</svg>\n"), "{out}");
        let parts = own_parts(&out).unwrap();
        assert_eq!(parts.view_box, "0 -8 32 32");
        assert_eq!(parts.paint, [("fill".to_string(), "currentColor".to_string())]);
        assert!(parts.body.starts_with("<defs>"));
        // A drawing in lines keeps its own colours and lines.
        let lines = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"#000\" stroke-width=\"2\"><circle cx=\"12\" cy=\"12\" r=\"10\"/></svg>";
        let out = import_own("Ring", lines.as_bytes()).unwrap();
        assert!(out.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\">\n<circle cx=\"12\" cy=\"12\" r=\"10\"/>\n</svg>"), "{out}");
        // Nothing that runs, loads or styles the page; and a size to draw at.
        for (bad, why) in [
            ("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 1 1\"><script>alert(1)</script></svg>", "a script; an icon may only be a picture"),
            ("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 1 1\" onload=\"x()\"></svg>", "event handler"),
            ("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 1 1\"><style>body{display:none}</style></svg>", "<style>"),
            ("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 1 1\"><image href=\"data:image/png;base64,AA\"/></svg>", "<image>"),
            ("<svg xmlns=\"http://www.w3.org/2000/svg\"><path d=\"M0 0\"/></svg>", "no size"),
            ("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 0 4\"><path d=\"M0 0\"/></svg>", "is not four numbers"),
            ("hello", "is not an SVG"),
        ] {
            let e = import_own("Bad", bad.as_bytes()).unwrap_err();
            assert!(e.contains(why), "{bad}: {e}");
        }
        assert!(import_own("Big", &vec![b' '; MAX_BYTES + 1]).unwrap_err().contains("at most 64 KB"));
    }

    #[test]
    fn keys_follow_what_they_name_and_go_with_it() {
        let mut icons: Map<String, Value> = serde_json::from_str(r#"{"Order": "Receipt", "Order.pay": "CreditCard", "Order.status=paid": "Check", "OrderItem": "Package", "notification:OrderPaid": "Bell"}"#).unwrap();
        rename_keys(&mut icons, &|slot| match slot {
            Slot::Model(m) if m == "Order" => Some(Slot::Model("Sale".into())),
            Slot::Endpoint(m, e) if m == "Order" => Some(Slot::Endpoint("Sale".into(), e.clone())),
            Slot::Value(m, f, v) if m == "Order" => Some(Slot::Value("Sale".into(), f.clone(), v.clone())),
            _ => None,
        });
        assert_eq!(icons.keys().collect::<Vec<_>>(), ["Sale", "Sale.pay", "Sale.status=paid", "OrderItem", "notification:OrderPaid"]);
        let named = Named { models: vec![ModelNames { name: "Sale".into(), endpoints: vec!["pay".into()], fields: vec![] }], ..Named::default() };
        assert_eq!(prune(&mut icons, &named), ["Sale.status=paid", "OrderItem", "notification:OrderPaid"]);
        assert_eq!(icons.keys().collect::<Vec<_>>(), ["Sale", "Sale.pay"]);
    }

    #[test]
    fn an_older_manifest_holds_a_models_icon_by_its_name() {
        let icon: Icon = serde_json::from_str("\"Receipt\"").unwrap();
        assert_eq!(icon, Icon { name: "Receipt".into(), own: false, set: true });
        let icon: Icon = serde_json::from_str(r#"{"name": "Ledger", "own": true, "set": false}"#).unwrap();
        assert_eq!(icon, Icon { name: "Ledger".into(), own: true, set: false });
    }
}
