//! Modules: prebuilt, tested entries for the services apps most often speak
//! to, such as Stripe, Slack or Claude, kept in the binary and added to a
//! project when it asks for one.
//!
//! A module is entries like any others: actions written in steps, with their
//! tests, that call `http.send` and read their keys with `secret.get`. Added,
//! they live in `highlevel/modules/<name>/`, beside a `module.json` that says
//! which module and version they came from and holds the SHA-256 of each file
//! as it was written. So a file changed by hand since is neither overwritten
//! by a newer version nor taken out unasked.

use crate::ops::{self, Ctx, Edit, Failure};
use crate::source::{pretty, ModuleDecl, Source};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

/// One module as the binary holds it: its manifest and its files, by their
/// path under the module's folder.
pub struct Packed {
    pub name: &'static str,
    manifest: &'static str,
    files: &'static [(&'static str, &'static str)],
}

macro_rules! packed {
    ($name:literal: $($file:literal),* $(,)?) => {
        Packed {
            name: $name,
            manifest: include_str!(concat!("modules/", $name, "/module.json")),
            files: &[$(($file, include_str!(concat!("modules/", $name, "/", $file)))),*],
        }
    };
}

/// Every module, in the order the catalogue lists them.
pub const CATALOGUE: &[Packed] = &[
    packed!("stripe": "actions/StripeCheckout.json", "actions/StripePaid.json", "actions/StripeRefund.json"),
    packed!("paddle": "actions/PaddleCheckout.json", "actions/PaddlePaid.json"),
    packed!("lemonsqueezy": "actions/LemonCheckout.json", "actions/LemonPaid.json"),
    packed!("slack": "actions/SlackPost.json"),
    packed!("discord": "actions/DiscordPost.json"),
    packed!("telegram": "actions/TelegramSend.json"),
    packed!("twilio": "actions/TwilioSms.json"),
    packed!("whatsapp": "actions/WhatsAppText.json", "actions/WhatsAppTemplate.json"),
    packed!("onesignal": "actions/PushNotify.json"),
    packed!("mailchimp": "actions/MailchimpSubscribe.json"),
    packed!("hubspot": "actions/HubSpotContact.json"),
    packed!("claude": "actions/ClaudeAsk.json", "actions/ClaudeAskWith.json"),
    packed!("turnstile": "actions/TurnstilePassed.json"),
    packed!("webhooks": "actions/WebhookSend.json"),
    packed!("github": "actions/GitHubIssue.json"),
    packed!("linear": "actions/LinearIssue.json"),
    packed!("gravatar": "actions/GravatarUrl.json", "actions/GravatarName.json"),
    packed!("notion": "actions/NotionPage.json"),
    packed!("airtable": "actions/AirtableAdd.json", "actions/AirtableFind.json"),
    packed!("calendar": "actions/CalendarInvite.json", "actions/CalendarLink.json"),
    packed!("posthog": "actions/PostHogCapture.json", "actions/PostHogFlag.json"),
    packed!("mapbox": "actions/MapboxAddress.json", "actions/MapboxCoordinates.json"),
    packed!("ipinfo": "actions/IpCountry.json"),
    packed!("frankfurter": "actions/CurrencyRate.json", "actions/CurrencyConvert.json"),
    packed!("vat": "actions/VatNumberValid.json"),
];

/// Where the modules of a project are written.
pub const DIR: &str = "highlevel/modules";

impl Packed {
    /// What the module is, as its manifest says.
    pub fn decl(&self) -> ModuleDecl {
        let mut value: Value = serde_json::from_str(self.manifest).expect("a module's manifest is JSON");
        if let Some(object) = value.as_object_mut() {
            object.shift_remove("kind");
        }
        serde_json::from_value(value).expect("a module's manifest is a module")
    }

    /// Its entries as `modules` lists them: kind and name, and for an action
    /// what it takes, what it gives back and how many tests it carries.
    pub fn described(&self) -> Vec<Value> {
        let mut out = Vec::new();
        for (_, text) in self.files {
            let value: Value = serde_json::from_str(text).unwrap_or(Value::Null);
            let list = match value {
                Value::Array(list) => list,
                one => vec![one],
            };
            for entry in list {
                let (Some(kind), Some(name)) = (entry["kind"].as_str(), entry["name"].as_str()) else { continue };
                let mut one = json!({ "kind": kind, "name": name });
                if kind == "action" {
                    let params: Vec<String> = entry["params"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|p| format!("{}: {}{}", p["name"].as_str().unwrap_or_default(), p["type"].as_str().unwrap_or_default(), if p["optional"] == true { "?" } else { "" }))
                        .collect();
                    one["params"] = json!(params);
                    one["returns"] = entry["returns"]["type"].clone();
                    one["tests"] = json!(entry["tests"].as_array().map_or(0, Vec::len));
                }
                out.push(one);
            }
        }
        out
    }

    /// The names of the entries it adds, by kind: `action` → `StripeRefund`.
    pub fn entries(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for (_, text) in self.files {
            let value: Value = serde_json::from_str(text).unwrap_or(Value::Null);
            let list = match value {
                Value::Array(list) => list,
                one => vec![one],
            };
            for entry in list {
                if let (Some(kind), Some(name)) = (entry["kind"].as_str(), entry["name"].as_str()) {
                    out.push((kind.to_string(), name.to_string()));
                }
            }
        }
        out
    }

    /// The primitives its steps call on, with the provider each is given
    /// when the app has none: a module that sends requests needs `http`.
    fn primitives(&self) -> Vec<(&'static str, &'static str)> {
        let mut out = Vec::new();
        for f in crate::stdlib::FUNCTIONS.iter().filter(|f| f.uses.is_some()) {
            let quoted = format!("\"{}\"", f.name);
            let uses = f.uses.unwrap_or_default();
            if self.files.iter().any(|(_, text)| text.contains(&quoted)) && !out.iter().any(|(p, _)| *p == uses) {
                out.push((uses, provider(uses)));
            }
        }
        out
    }
}

/// The provider a primitive is given when a module turns it on.
fn provider(primitive: &str) -> &'static str {
    match primitive {
        "storage" => "local",
        "cache" => "file",
        "mail" => "log",
        "queue" => "database",
        "scheduler" => "cron",
        _ => "laravel",
    }
}

pub fn find(name: &str) -> Option<&'static Packed> {
    CATALOGUE.iter().find(|m| m.name == name)
}

fn folder(name: &str) -> String {
    format!("{DIR}/{name}")
}

fn hash(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// How a module stands in the project: not added, added as the catalogue
/// has it, or added at an older version; and the files changed by hand or gone.
pub fn standing(source: &Source, files: &std::collections::BTreeMap<String, String>, packed: &Packed) -> Value {
    let Some(added) = source.modules.iter().find(|m| m.name == packed.name) else {
        return json!({ "added": false });
    };
    let base = folder(packed.name);
    let mut changed = Vec::new();
    let mut gone = Vec::new();
    for (rel, sum) in &added.files {
        match files.get(&format!("{base}/{rel}")) {
            Some(text) if hash(text) != *sum => changed.push(rel.clone()),
            Some(_) => {}
            None => gone.push(rel.clone()),
        }
    }
    let latest = packed.decl().version;
    json!({ "added": true, "version": added.version, "update": added.version != latest, "changed": changed, "gone": gone })
}

/// Whether a module of the catalogue reads this setting.
pub fn reads(name: &str) -> bool {
    CATALOGUE.iter().any(|packed| packed.decl().settings.iter().any(|s| s.name == name))
}

/// The catalogue, each module with how it stands in the project, and which
/// of its settings the project's `.env` gives a value: their names alone.
pub fn list(source: Option<&Source>, files: Option<&std::collections::BTreeMap<String, String>>, env: Option<&str>) -> Value {
    let modules: Vec<Value> = CATALOGUE
        .iter()
        .map(|packed| {
            let decl = packed.decl();
            let mut out = serde_json::to_value(&decl).unwrap_or(Value::Null);
            if let Some(object) = out.as_object_mut() {
                object.remove("files");
                object.insert("entries".into(), Value::Array(packed.described()));
                if let (Some(source), Some(files)) = (source, files) {
                    let mut project = standing(source, files, packed);
                    let set: Vec<&str> = decl.settings.iter().map(|s| s.name.as_str()).filter(|name| crate::doctor::env_sets(env, name)).collect();
                    project["set"] = json!(set);
                    project["env"] = json!(env.is_some());
                    object.insert("project".into(), project);
                }
            }
            out
        })
        .collect();
    json!({ "ok": true, "modules": modules })
}

/// The catalogue as text, for the terminal: by category, what each does,
/// and which are added.
pub fn render(list: &Value) -> String {
    let mut out = String::new();
    let mut category = "";
    let modules = list["modules"].as_array().cloned().unwrap_or_default();
    let mut sorted: Vec<&Value> = modules.iter().collect();
    sorted.sort_by_key(|m| m["category"].as_str().unwrap_or_default().to_string());
    for m in sorted {
        let this = m["category"].as_str().unwrap_or_default();
        if this != category {
            out.push_str(&format!("{}{this}\n", if category.is_empty() { "" } else { "\n" }));
            category = this;
        }
        let project = &m["project"];
        let mark = match (project["added"].as_bool(), project["update"].as_bool()) {
            (Some(true), Some(true)) => format!("  added at {}, {} is out", project["version"].as_str().unwrap_or_default(), m["version"].as_str().unwrap_or_default()),
            (Some(true), _) => "  added".to_string(),
            _ => String::new(),
        };
        out.push_str(&format!("  {:<11} {}{mark}\n", m["name"].as_str().unwrap_or_default(), m["summary"].as_str().unwrap_or_default()));
    }
    out.push_str("\nAdd one with `highlevel add module <name>`; `highlevel modules <name>` says what it adds and reads.\n");
    out
}

/// One module as text: what it adds, the settings it reads and where they are found.
pub fn render_one(m: &Value) -> String {
    let mut out = format!("{} {} ({})\n\n{}\n", m["title"].as_str().unwrap_or_default(), m["version"].as_str().unwrap_or_default(), m["category"].as_str().unwrap_or_default(), m["summary"].as_str().unwrap_or_default());
    if let Some(about) = m["about"].as_str() {
        out.push_str(&format!("\n{about}\n"));
    }
    out.push_str("\nIt adds:\n");
    for e in m["entries"].as_array().into_iter().flatten() {
        out.push_str(&format!("  {} {}\n", e["kind"].as_str().unwrap_or_default(), e["name"].as_str().unwrap_or_default()));
    }
    let settings = m["settings"].as_array().cloned().unwrap_or_default();
    if !settings.is_empty() {
        out.push_str("\nIt reads from .env:\n");
        let set: Vec<&str> = m["project"]["set"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let env = m["project"]["env"].as_bool();
        for s in &settings {
            let name = s["name"].as_str().unwrap_or_default();
            let mark = match env {
                Some(true) if set.contains(&name) => "  (set)",
                Some(_) => "  (not set yet)",
                None => "",
            };
            out.push_str(&format!("  {:<24} {}{mark}\n", name, s["about"].as_str().unwrap_or_default()));
            if let Some(found) = s["where"].as_str() {
                out.push_str(&format!("  {:<24} {found}\n", ""));
            }
        }
    }
    if let Some(docs) = m["docs"].as_str() {
        out.push_str(&format!("\nThe service's own documentation: {docs}\n"));
    }
    let project = &m["project"];
    out.push_str(&match project["added"].as_bool() {
        Some(true) => format!("\nAdded at {}. `highlevel remove module {}` takes it out.\n", project["version"].as_str().unwrap_or_default(), m["name"].as_str().unwrap_or_default()),
        Some(false) => format!("\n`highlevel add module {}` adds it.\n", m["name"].as_str().unwrap_or_default()),
        None => String::new(),
    });
    out
}

/// What is said of a module the catalogue does not have.
pub fn no_such(name: &str) -> String {
    let hint = crate::check::suggest(name, CATALOGUE.iter().map(|m| m.name)).map(|s| format!(" {}", capital(&s))).unwrap_or_default();
    format!("There is no module `{name}`.{hint} `highlevel modules` lists them.")
}

fn unknown(name: &str) -> Failure {
    Failure::Usage(no_such(name))
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|c| c.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default()
}

/// Add a module, or bring one added before up to the catalogue's version.
/// A file changed by hand since it was added is kept unless `force`.
pub fn add(ctx: &Ctx, name: &str, force: bool) -> Result<Edit, Failure> {
    let packed = find(name).ok_or_else(|| unknown(name))?;
    let decl = packed.decl();
    let base = folder(name);
    let manifest_path = format!("{base}/module.json");
    let before = ctx.source.modules.iter().find(|m| m.name == name);
    // An entry of the app's own with a name the module uses would be declared twice.
    for (kind, entry) in packed.entries() {
        let theirs = match kind.as_str() {
            "action" => ctx.source.action(&entry).map(|a| a.file.clone()),
            "model" => ctx.source.model(&entry).map(|m| m.file.clone()),
            "job" => ctx.source.job(&entry).map(|j| j.file.clone()),
            "notification" => ctx.source.notification(&entry).map(|n| n.file.clone()),
            _ => None,
        };
        if let Some(file) = theirs.filter(|file| !file.starts_with(&format!("{base}/"))) {
            return Err(Failure::Usage(format!("The app has {} {kind} `{entry}` of its own, in {file}, and {} adds one of that name. Rename yours first: `highlevel rename {kind} {entry} <new name>`.", if kind == "action" { "an" } else { "a" }, decl.title)));
        }
    }
    let mut files = Vec::new();
    let mut kept = Vec::new();
    for (rel, text) in packed.files {
        let path = format!("{base}/{rel}");
        match ctx.files.get(&path) {
            Some(now) if now == text => {}
            Some(now) => {
                let as_added = before.and_then(|b| b.files.get(*rel)).is_some_and(|sum| *sum == hash(now));
                if as_added || force {
                    files.push((path, text.to_string()));
                } else {
                    kept.push(path);
                }
            }
            None => files.push((path, text.to_string())),
        }
    }
    if !kept.is_empty() {
        return Err(Failure::Usage(format!(
            "{} {} changed since {} was added, and adding it again would write over {}. `--force` writes over {}; or keep yours and leave the module as it is.",
            ops::and_list(&kept),
            if kept.len() == 1 { "was" } else { "were" },
            decl.title,
            if kept.len() == 1 { "it" } else { "them" },
            if kept.len() == 1 { "it" } else { "them" },
        )));
    }
    // The files an older version had and this one has not go, unless they were changed.
    let mut delete = Vec::new();
    let mut notes = Vec::new();
    if let Some(before) = before {
        for (rel, sum) in &before.files {
            if packed.files.iter().any(|(r, _)| r == rel) {
                continue;
            }
            let path = format!("{base}/{rel}");
            match ctx.files.get(&path) {
                Some(now) if hash(now) == *sum || force => delete.push(path),
                Some(_) => notes.push(format!("{path} is no longer part of {}, and was changed since, so it stays: remove it when it is not needed.", decl.title)),
                None => {}
            }
        }
    }
    let same = before.is_some_and(|b| b.version == decl.version);
    if same && files.is_empty() && delete.is_empty() {
        return Err(Failure::Usage(format!("{} {} is added already. `highlevel modules {name}` says what it adds.", decl.title, decl.version)));
    }
    let mut written = decl.clone();
    written.files = packed.files.iter().map(|(rel, text)| (rel.to_string(), hash(text))).collect();
    let mut manifest = serde_json::to_value(&written).unwrap_or(Value::Null);
    if let Value::Object(object) = &mut manifest {
        let mut ordered = Map::new();
        ordered.insert("kind".into(), json!("module"));
        ordered.extend(std::mem::take(object));
        *object = ordered;
    }
    files.insert(0, (manifest_path, pretty(&manifest)));
    // Whatever its steps call on, the app is given.
    let missing: Vec<(&str, &str)> = packed.primitives().into_iter().filter(|(p, _)| !ctx.source.primitive(p)).collect();
    if !missing.is_empty() {
        let Some(app) = &ctx.source.app else {
            return Err(Failure::Usage("The project has no app entry.".into()));
        };
        files.push(ops::rewrite(ctx, &app.file, "app", None, |entry| {
            let primitives = entry.entry("primitives").or_insert_with(|| json!({}));
            if let Value::Object(primitives) = primitives {
                for (primitive, provider) in &missing {
                    primitives.insert(primitive.to_string(), Value::from(*provider));
                }
                primitives.sort_keys();
            }
        })?);
        let turned: Vec<String> = missing.iter().map(|(p, v)| format!("`{p}` (`{v}`)")).collect();
        notes.push(format!("The app's primitives now have {}, which {} calls on.", ops::and_list(&turned), decl.title));
    }
    if !decl.settings.is_empty() {
        let names: Vec<String> = decl.settings.iter().map(|s| format!("`{}`", s.name)).collect();
        let one = names.len() == 1;
        notes.push(format!("{} reads {} from .env. `apply` lists {} in .env.example, and `highlevel modules {name}` says where {} found.", decl.title, ops::and_list(&names), if one { "it" } else { "them" }, if one { "it is" } else { "each is" }));
    }
    let entries = packed.entries();
    let what: Vec<String> = entries.iter().map(|(_, n)| n.clone()).collect();
    let summary = match before {
        Some(b) if b.version != decl.version => format!("module {name}, from {} to {}: {}", b.version, decl.version, ops::and_list(&what)),
        _ => format!("module {name} {}: {}", decl.version, ops::and_list(&what)),
    };
    Ok(Edit {
        files,
        delete,
        summary,
        notes,
        verb: before.filter(|b| b.version != decl.version).map(|_| "Updated").or(before.map(|_| "Restored")),
        ..Edit::default()
    })
}

/// Take a module out: its manifest and the files it added. A file changed
/// by hand since is kept unless `force`, and so is any entry that is still
/// used, which `check` would refuse to lose.
pub fn remove(ctx: &Ctx, name: &str, force: bool) -> Result<Edit, Failure> {
    let Some(added) = ctx.source.modules.iter().find(|m| m.name == name) else {
        return Err(match find(name) {
            Some(packed) => Failure::Usage(format!("{} is not added. `highlevel add module {name}` adds it.", packed.decl().title)),
            None => unknown(name),
        });
    };
    let base = folder(name);
    let mut delete = vec![added.file.clone()];
    let mut changed = Vec::new();
    for (rel, sum) in &added.files {
        let path = format!("{base}/{rel}");
        match ctx.files.get(&path) {
            Some(now) if hash(now) != *sum && !force => changed.push(path),
            Some(_) => delete.push(path),
            None => {}
        }
    }
    if !changed.is_empty() {
        return Err(Failure::Usage(format!(
            "{} {} changed since {} was added. `--force` takes {} out all the same.",
            ops::and_list(&changed),
            if changed.len() == 1 { "was" } else { "were" },
            added.title,
            if changed.len() == 1 { "it" } else { "them" },
        )));
    }
    let mut notes = Vec::new();
    if !added.settings.is_empty() {
        let names: Vec<String> = added.settings.iter().map(|s| format!("`{}`", s.name)).collect();
        notes.push(format!("{} may stay in .env; nothing reads {} now.", ops::and_list(&names), if names.len() == 1 { "it" } else { "them" }));
    }
    Ok(Edit { delete, summary: format!("module {name}"), notes, ..Edit::default() })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every file in a module's folder is packed, and every packed file is in its folder.
    #[test]
    fn the_catalogue_holds_every_file_of_every_module() {
        let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src/modules"));
        let mut folders: Vec<String> = std::fs::read_dir(root).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
        folders.sort();
        let mut names: Vec<String> = CATALOGUE.iter().map(|m| m.name.to_string()).collect();
        names.sort();
        assert_eq!(folders, names, "a module's folder that the catalogue does not list, or the other way round");
        for packed in CATALOGUE {
            let decl = packed.decl();
            assert_eq!(decl.name, packed.name);
            let row = format!("| `{}` · {} | {} |", decl.name, decl.category, decl.summary);
            assert!(include_str!("../docs/modules.md").contains(&row), "docs/modules.md's catalogue has no row {row}");
            assert!(decl.files.is_empty(), "{}: the catalogue's manifest lists no files; adding a module does", packed.name);
            let mut on_disk = Vec::new();
            let mut stack = vec![root.join(packed.name)];
            while let Some(dir) = stack.pop() {
                for e in std::fs::read_dir(&dir).unwrap() {
                    let path = e.unwrap().path();
                    if path.is_dir() {
                        stack.push(path);
                    } else {
                        let rel = path.strip_prefix(root.join(packed.name)).unwrap().to_string_lossy().replace('\\', "/");
                        if rel != "module.json" {
                            on_disk.push(rel);
                        }
                    }
                }
            }
            on_disk.sort();
            let mut packed_files: Vec<String> = packed.files.iter().map(|(rel, _)| rel.to_string()).collect();
            packed_files.sort();
            assert_eq!(on_disk, packed_files, "{}: its files and the catalogue's list differ", packed.name);
            for (rel, text) in packed.files {
                assert_eq!(*text, pretty(&serde_json::from_str::<Value>(text).unwrap()), "{}/{rel} is not written as `highlevel format` writes it", packed.name);
            }
        }
    }
}
