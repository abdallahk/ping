//! The project on disk: the `highlevel/` folder, the manifest of generated
//! files, the applied schema, and the plan/apply cycle.

use crate::app::{self, ApiChange, AppManifest};
use crate::diag::{Diagnostic, Span};
use crate::source::{Files, Source};
use crate::gen::{self, GenFile};
use crate::schema::{self, Batch, Change, State};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The shape of what `highlevel/state` holds, recorded in its files.json
/// as `state_format` beside `tool_version`. It is a number of its own, not
/// a version, because it changes only when the state does: it is raised
/// when a version writes the state in a way an older one cannot read. A
/// newer Highlevel that keeps the format records the same number, so this
/// one still reads its state; a state in a newer format is refused.
pub const STATE_FORMAT: u64 = 1;
/// The first version that wrote the state in format 1. Versions before it
/// recorded no format: a state without one is format 0 when an older
/// version wrote it, which the next apply rewrites in this version's
/// format, and format 1 otherwise.
const FORMAT_1_SINCE: &str = "0.6.0";
pub const DIR: &str = "highlevel";
/// Everything the tool writes about the project lives here, as JSON.
pub const STATE: &str = "highlevel/state";
/// The app entry, which holds the pin.
const APP: &str = "highlevel/app.json";
/// The key of the app entry that pins the project to a minor version of
/// Highlevel: `"highlevel": "0.6"`. It is in the entries, not the state, so
/// it goes where the project goes, and the team works with one Highlevel.
pub const PIN: &str = "highlevel";
/// Folders under `highlevel/` that hold something other than source entries.
const NOT_SPEC: [&str; 9] =
    ["skills", "templates", "native", "ui", "plugins", "state", ".cache", "brand", "icons"];

pub struct Project {
    pub root: PathBuf,
}

pub fn hash(content: &str) -> String {
    let digest = Sha256::digest(content.as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn to_json<T: Serialize>(value: &T) -> Result<String, String> {
    serde_json::to_string_pretty(value).map(|s| s + "\n").map_err(|e| e.to_string())
}

/// Every file Highlevel wrote, with the hash of its content.
/// Stored in `highlevel/state/files.json`.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Manifest {
    pub tool_version: String,
    /// The state's format, `STATE_FORMAT` as of the last apply.
    #[serde(default)]
    pub state_format: u64,
    pub lang: String,
    pub files: BTreeMap<String, Managed>,
    /// Files taken out of Highlevel's hands, each with the hash of what it
    /// last generated for them: when that changes, the plan says so.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub ejected: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Managed {
    pub hash: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub frozen: bool,
    /// Yours after the first write: never written again and never escaped.
    /// The hash is that of what Highlevel first wrote, so an untouched stub
    /// can be told from one you changed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub owned: bool,
    /// The registry entry in `app.json` the file was written from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Create,
    Update,
    Delete,
    Unchanged,
    Conflict,
}

#[derive(Debug, Serialize)]
pub struct FilePlan {
    pub path: String,
    pub action: Action,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(skip)]
    pub content: Option<String>,
    #[serde(skip)]
    pub frozen: bool,
    /// Yours once written.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub owned: bool,
    /// For a file of yours carried over from its old name: the hash of what
    /// Highlevel would have written, so it still counts as changed by you.
    #[serde(skip)]
    pub stub_hash: Option<String>,
    /// The registry entry the file is written from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// Ejected: never written; the plan only says when what Highlevel would
    /// write for it changes.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub ejected: bool,
}

pub struct Plan {
    pub lang: String,
    pub files: Vec<FilePlan>,
    pub changes: Vec<Change>,
    pub api_changes: Vec<ApiChange>,
    pub state: State,
    /// The app's own files that apply edits in place once the files are
    /// written, or why it could not: the kit's files and the few lines that
    /// wire the generated code in.
    pub own: Result<Vec<crate::wiring::OwnEdit>, String>,
    /// Models whose table changes while files written from them are ejected.
    pub behind: Vec<Behind>,
    /// The older Highlevel that wrote the state in another format, which
    /// apply rewrites in this version's.
    pub state_from: Option<String>,
    /// The older Highlevel that last wrote the state, whatever its format:
    /// the plan holds what this one writes differently beside the changes
    /// to the entries, which `upgrade` shows apart.
    pub applied_with: Option<String>,
}

/// A model whose table changes while files written from it are ejected:
/// Highlevel no longer writes them, so they do not follow the change.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Behind {
    pub model: String,
    pub table: String,
    pub files: Vec<String>,
}

impl Behind {
    pub fn describe(&self) -> String {
        let (them, are) = if self.files.len() == 1 { ("it", "is") } else { ("them", "are") };
        format!(
            "the table {} changes, but {} of {} {are} ejected, so Highlevel leaves {them} as {} {are}: {}. Change {them} to match by hand, or the app may reach for a column that is gone.",
            self.table,
            if self.files.len() == 1 { "a file" } else { "files" },
            self.model,
            if self.files.len() == 1 { "it" } else { "they" },
            self.files.join(", ")
        )
    }
}

/// The generated base a class of yours extends, where each language writes
/// it: in PHP under app/Highlevel/Generated, in Go and Rust beside the class
/// with `_gen` in its name.
pub fn base_of(owned: &str) -> Option<String> {
    if let Some(rest) = owned.strip_prefix("app/") {
        return (owned.ends_with(".php") && !rest.starts_with("Highlevel/")).then(|| format!("app/Highlevel/Generated/{rest}"));
    }
    [".go", ".rs"].iter().find_map(|ext| owned.strip_suffix(ext).filter(|stem| !stem.ends_with("_gen")).map(|stem| format!("{stem}_gen{ext}")))
}

/// The models whose table the schema changes touch, each with its files
/// that are ejected and that Highlevel would now write otherwise.
fn behind(app: &AppManifest, changes: &[Change], files: &[FilePlan]) -> Vec<Behind> {
    let mut out: Vec<Behind> = Vec::new();
    for change in changes {
        let Some(table) = change.table() else { continue };
        for e in app.entities.iter().filter(|e| e.table == table && e.named_connection() == change.connection()) {
            let from = format!("models/{}", e.name);
            let ejected: Vec<String> = files
                .iter()
                .filter(|f| f.ejected && f.note.is_some() && f.from.as_deref() == Some(from.as_str()))
                .map(|f| f.path.clone())
                .collect();
            if !ejected.is_empty() && !out.iter().any(|b| b.model == e.name) {
                out.push(Behind { model: e.name.clone(), table: table.to_string(), files: ejected });
            }
        }
    }
    out
}

impl Plan {
    pub fn count(&self, action: Action) -> usize {
        self.files.iter().filter(|f| f.action == action).count()
    }

    pub fn is_empty(&self) -> bool {
        self.files.iter().all(|f| f.action == Action::Unchanged)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum BodyState {
    Written,
    Stub,
    Missing,
}

/// A generated file without the comment at its top that says it is
/// generated: two or three `//` lines, a `/* … */` block or a Blade comment,
/// and the blank line after it.
pub fn without_header(text: &str) -> String {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let Some(at) = lines.iter().take(12).position(|l| l.contains("Generated by Highlevel.")) else {
        return text.to_string();
    };
    let line = lines[at].trim_start();
    let (start, mut end) = if line.starts_with("//") {
        let mut end = at;
        while end + 1 < lines.len() && lines[end + 1].trim_start().starts_with("//") {
            end += 1;
        }
        (at, end)
    } else if line.starts_with('*') && at > 0 && lines[at - 1].trim() == "/*" {
        let end = (at..lines.len()).find(|&i| lines[i].trim() == "*/").unwrap_or(at);
        // A block that goes on to say more keeps what it says after its first paragraph.
        if let Some(gap) = (at..end).find(|&i| lines[i].trim() == "*") {
            return lines[..at].concat() + &lines[gap + 1..].concat();
        }
        (at - 1, end)
    } else if line.starts_with("{{--") || line.starts_with("/*") || line.starts_with("<!--") {
        (at, at)
    } else {
        return text.to_string();
    };
    if end + 1 < lines.len() && lines[end + 1].trim().is_empty() {
        end += 1;
    }
    lines[..start].concat() + &lines[end + 1..].concat()
}

/// What `apply` does with a file that is yours once written: write it when it
/// is missing, and otherwise leave it. A file that was generated in full
/// before, and was never changed, becomes yours in its place.
fn owned_action(managed: Option<&Managed>, disk: Option<&str>, new_hash: &str, force: bool) -> (Action, Option<String>) {
    let say = |s: &str| Some(s.to_string());
    match (managed, disk) {
        (Some(m), Some(_)) if m.owned => (Action::Unchanged, None),
        (Some(_), None) => (Action::Create, say("was deleted; written again, since the generated code uses it")),
        (Some(m), Some(disk)) if hash(disk) == m.hash => {
            (Action::Update, say("yours from now on: what is generated moves to a class it extends"))
        }
        (Some(_), Some(_)) if force => (Action::Update, say("escaped; the hand edit is replaced by a class of yours")),
        (Some(_), Some(_)) => (
            Action::Conflict,
            say("escaped: edited by hand since it was generated. Move the change out and apply: the file becomes yours"),
        ),
        (None, None) => (Action::Create, say("yours from now on")),
        (None, Some(disk)) if hash(disk) == new_hash => (Action::Unchanged, None),
        (None, Some(_)) if force => (Action::Update, say("overwriting a file Highlevel did not write")),
        (None, Some(_)) => (Action::Conflict, say("already exists and was not written by Highlevel")),
    }
}

/// What to run in a folder with no project, as `doctor` says it: `init` in
/// an app, to add the entries to it; `new` where there is no app either.
fn how_to_start(folder: &Path, it: &str) -> String {
    match crate::doctor::detect(folder) {
        Some(kit) => format!("{it} holds {}: run `highlevel init` in it to add Highlevel's entries to that app.", kit.name),
        None => format!(
            "{it} holds no app either. Run `highlevel new <name>`: it makes ./<name>, an app from the php-react kit with its entries. \
             To add them to an app you have, run `highlevel init` in its folder instead."
        ),
    }
}

/// A change to the schema that cannot be made, on the model and field that
/// ask for it. `before` is the entries on disk when `source` is an edit not
/// written yet: a field the edit adds is not there, so the way on is to add
/// it again, as it may be added, not to change it.
fn schema_diagnostic(source: &Source, app: &AppManifest, problem: &schema::Problem, before: Option<&Source>) -> Diagnostic {
    let entity = app.entities.iter().find(|e| e.table == problem.table);
    let model = entity.and_then(|e| source.model(&e.name));
    let field = match (entity, &problem.column) {
        (Some(e), Some(column)) => e.fields.iter().find(|f| f.column.as_ref() == Some(column)),
        _ => None,
    };
    let at = match (entity, field) {
        (Some(e), Some(f)) => format!("{}: fields.{}", e.name, f.name),
        (Some(e), None) if problem.why == schema::Why::Moved => format!("{}: connection", e.name),
        (Some(e), None) => e.name.clone(),
        (None, _) => String::new(),
    };
    let file = model.map(|m| m.file.clone()).unwrap_or_else(|| format!("{STATE}/schema.json"));
    let diag = Diagnostic::new("schema", &Span::new(&file, at), problem.message.clone());
    let Some(decl) = model.zip(field).and_then(|(m, f)| m.field(&f.name)) else { return diag };
    let name = model.map(|m| m.name.as_str()).unwrap_or_default();
    let unwritten = before.is_some_and(|b| b.model(name).and_then(|m| m.field(&decl.name)).is_none());
    let verb = if unwritten { "add" } else { "change" };
    let command = |text: String| format!("`highlevel {verb} field {name} {text}`");
    match problem.why {
        schema::Why::NewRequired => diag.help(format!(
            "make it optional, {}, or give it a default, {}",
            command(crate::ops::field_text(decl, true, None)),
            command(crate::ops::field_text(decl, false, Some("<value>")))
        )),
        // A record to point to is not a default anyone would want.
        schema::Why::NowRequired if decl.is_relation() => {
            diag.help(format!("keep it optional, {}", command(crate::ops::field_text(decl, true, None))))
        }
        schema::Why::NowRequired => diag.help(format!(
            "give it a default, {}, or keep it optional, {}",
            command(crate::ops::field_text(decl, false, Some("<value>"))),
            command(crate::ops::field_text(decl, true, None))
        )),
        schema::Why::Moved | schema::Why::Retargeted => diag,
    }
}

impl Project {
    pub fn dir(&self) -> PathBuf {
        self.root.join(DIR)
    }

    /// Find the project: the given folder, or the nearest parent holding `highlevel/app.json`.
    pub fn locate(explicit: Option<&Path>) -> Result<Project, String> {
        if let Some(root) = explicit {
            if root.join(DIR).is_dir() {
                return Ok(Project { root: root.to_path_buf() });
            }
            return Err(format!("{} has no {DIR}/ folder. {}", root.display(), how_to_start(root, "It")));
        }
        let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
        for dir in cwd.ancestors() {
            if dir.join(DIR).join("app.json").is_file() {
                return Ok(Project { root: dir.to_path_buf() });
            }
        }
        Err(format!("no {DIR}/ folder found here or in any parent folder. {}", how_to_start(&cwd, "This folder")))
    }

    /// Every source file: the `.json` files in `highlevel/`, outside the
    /// folders the tool keeps for other things. Keyed by path relative to the project root.
    pub fn sources(&self) -> Result<Files, String> {
        let mut out = Files::new();
        self.collect(&self.dir(), &mut out)?;
        Ok(out)
    }

    fn collect(&self, dir: &Path, out: &mut Files) -> Result<(), String> {
        let entries = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if path.is_dir() {
                if !NOT_SPEC.contains(&name.as_str()) {
                    self.collect(&path, out)?;
                }
            } else if name.ends_with(".json") {
                let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                out.insert(self.rel(&path), text);
            }
        }
        Ok(())
    }

    /// Whether a path names an entry file: a `.json` file under `highlevel/`,
    /// outside the folders kept for other things, with nothing that climbs out.
    pub fn is_source(rel: &str) -> bool {
        let Some(inner) = rel.strip_prefix(DIR).and_then(|r| r.strip_prefix('/')) else { return false };
        let parts: Vec<&str> = inner.split('/').collect();
        let plain = |p: &&str| !p.is_empty() && *p != "." && *p != ".." && !p.contains('\\') && !p.contains(':');
        inner.ends_with(".json")
            && parts.iter().all(plain)
            && parts.last().is_some_and(|name| name.len() > ".json".len())
            && (parts.len() == 1 || !NOT_SPEC.contains(&parts[0]))
    }

    pub fn rel(&self, path: &Path) -> String {
        path.strip_prefix(&self.root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/")
    }

    pub fn read(&self, rel: &str) -> Option<String> {
        fs::read_to_string(self.root.join(rel)).ok()
    }

    pub fn write(&self, rel: &str, content: &str) -> Result<(), String> {
        let path = self.root.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        // Write beside the target, then rename, so a file is never half-written.
        let tmp = path.with_extension("highlevel-tmp");
        fs::write(&tmp, content).map_err(|e| format!("{}: {e}", tmp.display()))?;
        fs::rename(&tmp, &path).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Delete a file, and the folders it leaves empty, up to `highlevel/`.
    pub fn remove(&self, rel: &str) -> Result<(), String> {
        let path = self.root.join(rel);
        if path.exists() {
            fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        let top = self.root.join(DIR);
        let mut dir = path.parent();
        while let Some(d) = dir.filter(|d| d.starts_with(&top) && *d != top) {
            if fs::remove_dir(d).is_err() {
                break;
            }
            dir = d.parent();
        }
        Ok(())
    }

    fn json<T: for<'a> Deserialize<'a> + Default>(&self, rel: &str) -> Result<T, String> {
        match self.read(rel) {
            Some(text) => serde_json::from_str(&text).map_err(|e| format!("{rel}: {e}")),
            None => Ok(T::default()),
        }
    }

    pub fn manifest(&self) -> Result<Manifest, String> {
        // Nothing is read from a state in a format this version cannot read.
        let writer = self.writer()?;
        let mut manifest: Manifest = self.json(&format!("{STATE}/files.json"))?;
        // The format an older version wrote without recording it, kept as it was.
        if let Some(writer) = writer {
            manifest.state_format = writer.format;
        }
        Ok(manifest)
    }

    /// Which Highlevel last wrote the state, and in which format. A state
    /// in a format newer than this one reads is refused, naming both
    /// versions: this one cannot tell what it holds.
    pub fn writer(&self) -> Result<Option<Writer>, String> {
        let path = format!("{STATE}/files.json");
        let Some(text) = self.read(&path) else { return Ok(None) };
        // Read as plain JSON: a newer format may not fit this version's.
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else { return Ok(None) };
        let Some(written) = value["tool_version"].as_str() else { return Ok(None) };
        let format = match value.get("state_format") {
            None => match version(written) {
                Some(was) if was < version(FORMAT_1_SINCE).unwrap_or_default() => 0,
                _ => 1,
            },
            // A format this version has no number for is newer than it.
            Some(format) => format.as_u64().unwrap_or(u64::MAX),
        };
        if format > STATE_FORMAT {
            let shown = if format == u64::MAX { "a newer state format".to_string() } else { format!("state format {format}") };
            return Err(format!(
                "{STATE} was written by Highlevel {written} in {shown}, and this is Highlevel {VERSION}, which reads state format {STATE_FORMAT} and older: \
                 it cannot tell what that state holds. Use Highlevel {written} or later in this project. {} Nothing was changed.",
                Writer::how_to_get(written)
            ));
        }
        Ok(Some(Writer { version: written.to_string(), format }))
    }

    /// The version of Highlevel that last wrote the state, when it wrote it
    /// in an older format: the next apply rewrites it.
    pub fn state_version(&self) -> Result<Option<String>, String> {
        Ok(self.writer()?.filter(Writer::older_format).map(|w| w.version))
    }

    /// Nothing is written over a state a newer Highlevel wrote: what this
    /// one writes is older, and would take the place of the newer code. Nor
    /// to a project pinned to another minor version of Highlevel.
    pub fn writable(&self) -> Result<(), String> {
        match self.hold()? {
            Some(hold) => Err(hold.refusal(None)),
            None => Ok(()),
        }
    }

    /// What keeps this Highlevel from writing to the project, if anything:
    /// a pin to a newer minor version, a state a newer Highlevel wrote, or
    /// a pin to an older minor version, which `upgrade --apply` moves. A
    /// state in a format this one cannot read is the `Err`.
    pub fn hold(&self) -> Result<Option<Hold>, String> {
        let writer = self.writer()?;
        let pin = self.pin().and_then(Result::ok);
        let this = this_minor();
        if let Some(pin) = pin.filter(|p| *p > this) {
            return Ok(Some(Hold::Pin(pin)));
        }
        if let Some(writer) = writer.filter(Writer::newer) {
            return Ok(Some(Hold::State(writer)));
        }
        Ok(pin.filter(|p| *p < this).map(Hold::Pin))
    }

    /// The minor version of Highlevel the project is pinned to, as
    /// `highlevel` in highlevel/app.json gives it: `None` with no pin, and
    /// the text of one that is not a minor version as the `Err`, which
    /// `check` refuses.
    pub fn pin(&self) -> Option<Result<(u64, u64), String>> {
        let text = self.read(APP)?;
        let value: serde_json::Value = serde_json::from_str(&text).ok()?;
        let pin = app_entry(&value)?.get(PIN)?;
        Some(pin.as_str().and_then(minor).ok_or_else(|| pin.as_str().map_or_else(|| pin.to_string(), String::from)))
    }

    /// Pin the project to this minor version of Highlevel, in place of the
    /// pin it has, if any. The app entry keeps its other keys as they are,
    /// with the pin after its name.
    pub fn set_pin(&self) -> Result<(), String> {
        let text = self.read(APP).ok_or_else(|| format!("{APP} is missing."))?;
        let mut value: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{APP}: {e}"))?;
        let entry = app_entry_mut(&mut value).ok_or_else(|| format!("{APP} holds no app entry."))?;
        let pin = serde_json::Value::from(shown_minor(this_minor()));
        if let Some(was) = entry.get_mut(PIN) {
            *was = pin;
        } else {
            let at = entry.keys().position(|k| k == "name").map_or(entry.len(), |i| i + 1);
            entry.shift_insert(at, PIN.to_string(), pin);
        }
        self.write(APP, &crate::source::pretty(&value))
    }

    /// The app as of the last apply.
    pub fn app(&self) -> Result<AppManifest, String> {
        let path = format!("{STATE}/app.json");
        match self.read(&path) {
            Some(text) => AppManifest::from_json(&text).map_err(|e| format!("{path}: {e}")),
            None => Ok(AppManifest::default()),
        }
    }

    pub fn state(&self) -> Result<State, String> {
        self.json(&format!("{STATE}/schema.json"))
    }

    /// How many batch records there are, counting up from the first.
    pub fn batch_count(&self) -> u32 {
        (1..).take_while(|n| self.root.join(Self::batch_path(*n)).is_file()).count() as u32
    }

    /// Check that the stored schema agrees with the batch records.
    pub fn verify_state(&self) -> Result<(), String> {
        let state = self.state()?;
        let batches = self.batches(self.batch_count())?;
        schema::verify(&state, &batches).map_err(|problem| {
            format!(
                "{STATE}/schema.json cannot be trusted: {problem}. Restore the state folder from \
                 version control, or run `highlevel state --repair` to rebuild schema.json from the batch records."
            )
        })
    }

    /// Rebuild schema.json from the batch records, which are the source of truth.
    pub fn repair_state(&self, app: &AppManifest) -> Result<State, String> {
        let mut state = schema::replay(&self.batches(self.batch_count())?);
        state.schema.connections = app.connections.clone();
        let content = to_json(&state)?;
        let path = format!("{STATE}/schema.json");
        self.write(&path, &content)?;
        let mut manifest = self.manifest()?;
        manifest.files.insert(path, Managed { hash: hash(&content), frozen: false, owned: false, from: None });
        self.write(&format!("{STATE}/files.json"), &to_json(&manifest)?)?;
        Ok(state)
    }

    pub fn batch_path(batch: u32) -> String {
        format!("{STATE}/migrations/{batch:06}.json")
    }

    /// The recorded change batches, oldest first.
    pub fn batches(&self, count: u32) -> Result<Vec<Batch>, String> {
        (1..=count)
            .map(|n| {
                let path = Self::batch_path(n);
                let text = self.read(&path).ok_or_else(|| {
                    format!("{path} is missing. It records batch {n} of the schema history; restore it from version control.")
                })?;
                serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))
            })
            .collect()
    }

    // ------------------------------------------------------- native bodies

    pub fn body_path(name: &str, lang: &str) -> String {
        format!("{DIR}/native/{name}.{}", gen::stub_extension(lang))
    }

    pub fn body_state(&self, name: &str, lang: &str) -> BodyState {
        match self.read(&Self::body_path(name, lang)) {
            None => BodyState::Missing,
            Some(text) if text.contains(gen::stub_marker(lang)) => BodyState::Stub,
            Some(_) => BodyState::Written,
        }
    }

    /// Native functions with no real body yet in this language.
    pub fn unwritten(&self, app: &AppManifest, lang: &str) -> Vec<String> {
        app.services
            .iter()
            .filter(|n| self.body_state(&n.name, lang) != BodyState::Written)
            .map(|n| n.name.clone())
            .collect()
    }

    /// Reserve every declared function in all three languages by writing missing stubs.
    /// A Go or Rust stub still as Highlevel wrote it before that language was
    /// generated is written again as one of the app's code, which compiles.
    pub fn ensure_stubs(&self, app: &AppManifest) -> Result<Vec<String>, String> {
        let mut created = Vec::new();
        for n in &app.services {
            for lang in crate::check::LANGUAGES {
                let path = Self::body_path(&n.name, lang);
                let stale = match lang {
                    "go" => self.read(&path).is_some_and(|text| text == gen::legacy_go_stub(n)),
                    "rust" => self.read(&path).is_some_and(|text| text == gen::legacy_rust_stub(n)),
                    _ => false,
                };
                if stale || self.read(&path).is_none() {
                    self.write(&path, &gen::stub(lang, app, n))?;
                    created.push(path);
                }
            }
        }
        Ok(created)
    }

    /// Take files out of Highlevel's hands: it no longer writes them, and its
    /// plan says when what it would write for them changes. Their header,
    /// which says not to edit them, goes.
    pub fn eject(&self, paths: &[String]) -> Result<(), String> {
        let mut manifest = self.manifest()?;
        for path in paths {
            let managed = manifest.files.remove(path).ok_or_else(|| format!("{path} is not a file Highlevel writes"))?;
            if let Some(text) = self.read(path) {
                let bare = without_header(&text);
                if bare != text {
                    self.write(path, &bare)?;
                }
            }
            manifest.ejected.insert(path.clone(), managed.hash);
        }
        self.write(&format!("{STATE}/files.json"), &to_json(&manifest)?)
    }

    /// Leave Highlevel: every file it wrote loses its header, and its state
    /// goes. The entries in highlevel/ are left, and so are the native
    /// functions' bodies, which the code loads. The files changed.
    pub fn leave(&self) -> Result<Vec<String>, String> {
        let manifest = self.manifest()?;
        let mut changed = Vec::new();
        for path in manifest.files.keys().chain(manifest.ejected.keys()).filter(|p| !p.starts_with(STATE)) {
            if let Some(text) = self.read(path) {
                let bare = without_header(&text);
                if bare != text {
                    self.write(path, &bare)?;
                    changed.push(path.clone());
                }
            }
        }
        let state = self.root.join(STATE);
        if state.exists() {
            fs::remove_dir_all(&state).map_err(|e| format!("{}: {e}", state.display()))?;
        }
        Ok(changed)
    }

    /// Generated files that were edited by hand: their content no longer
    /// matches the hash recorded when Highlevel wrote them. While any file is
    /// escaped, `apply` refuses to run without `--force`.
    pub fn escaped(&self) -> Result<Vec<String>, String> {
        let manifest = self.manifest()?;
        Ok(manifest
            .files
            .iter()
            .filter(|(path, managed)| !managed.owned && self.read(path).is_some_and(|disk| hash(&disk) != managed.hash))
            .map(|(path, _)| path.clone())
            .collect())
    }

    /// The files outside `highlevel/`, in two lists: those Highlevel wrote
    /// and that are as it left them, and every other file with why it is not
    /// one of those. After `apply --no-app`, everything beside the entries is
    /// of the first kind until someone changes it.
    pub fn written_here(&self) -> (Vec<String>, Vec<(String, &'static str)>) {
        // Enough of the other files to name; a big folder is not read to its end.
        const ENOUGH: usize = 20;
        let manifest = self.manifest().unwrap_or_default();
        let mut files = Vec::new();
        let mut theirs = Vec::new();
        let mut dirs = vec![self.root.clone()];
        while let Some(dir) = dirs.pop() {
            for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
                let (path, name) = (entry.path(), entry.file_name());
                let Ok(kind) = entry.file_type() else { continue };
                if (dir == self.root && name == DIR) || name == ".DS_Store" {
                    continue;
                }
                if kind.is_dir() {
                    dirs.push(path);
                } else if kind.is_file() {
                    files.push(self.rel(&path));
                } else if theirs.len() < ENOUGH {
                    theirs.push((self.rel(&path), "a link, not a file Highlevel writes"));
                }
            }
            if files.len() > 50_000 {
                theirs.push((self.rel(&dir), "in a folder too big to be read to its end"));
                break;
            }
        }
        files.sort();
        // The kit's files Highlevel reached into after writing them, as it left them.
        let mut wired: Option<BTreeMap<String, String>> = None;
        let mut ours = Vec::new();
        for rel in files {
            if theirs.len() >= ENOUGH {
                break;
            }
            let disk = fs::read(self.root.join(&rel)).ok().and_then(|bytes| String::from_utf8(bytes).ok());
            let why = match (manifest.files.get(&rel), disk) {
                _ if manifest.ejected.contains_key(&rel) => Some("ejected, so yours"),
                (_, None) => Some("not a file Highlevel writes"),
                (Some(m), Some(disk)) if hash(&disk) == m.hash => None,
                (Some(_), Some(disk)) if wired.get_or_insert_with(|| self.wired_as_applied(&manifest)).get(&rel) == Some(&disk) => None,
                (Some(_), Some(_)) => Some("changed since Highlevel wrote it"),
                // A generated file of an earlier state, which says what it is.
                (None, Some(disk)) if disk.lines().take(12).any(|l| l.contains("Generated by Highlevel. Do not edit this file.")) => None,
                (None, Some(_)) => Some("not written by Highlevel"),
            };
            match why {
                None => ours.push(rel),
                Some(why) => theirs.push((rel, why)),
            }
        }
        theirs.sort();
        (ours, theirs)
    }

    /// What the last apply left in the app's own files it wired after
    /// writing them, worked out again from the app as it was then.
    fn wired_as_applied(&self, manifest: &Manifest) -> BTreeMap<String, String> {
        let Ok(app) = self.app() else { return BTreeMap::new() };
        if manifest.lang.is_empty() {
            return BTreeMap::new();
        }
        match self.plan(&app, &manifest.lang, false) {
            Ok(plan) => crate::wiring::as_written(self, &app, &manifest.lang, &plan.files).unwrap_or_default(),
            Err(_) => BTreeMap::new(),
        }
    }

    // --------------------------------------------------------- plan/apply

    /// What `plan` would refuse about these entries, found before it is
    /// asked: a state it cannot plan on, and a change to the applied schema
    /// that cannot be made safely, shown on the entry that asks for it. The
    /// messages are the ones `plan` gives, so `check` and every change to the
    /// entries refuse the same thing in the same words.
    pub fn plan_problems(&self, source: &Source, app: &AppManifest) -> Vec<Diagnostic> {
        self.problems(source, app, None)
    }

    /// The same for an edit not written yet, beside the entries on disk
    /// (`before`): a field the edit would add is not there, so its way on
    /// is to add it again, with a default or as optional.
    pub fn edit_problems(&self, source: &Source, app: &AppManifest, before: &Source) -> Vec<Diagnostic> {
        self.problems(source, app, Some(before))
    }

    fn problems(&self, source: &Source, app: &AppManifest, before: Option<&Source>) -> Vec<Diagnostic> {
        let in_state = |file: &str, message: String| Diagnostic::new("state", &Span::new(&format!("{STATE}/{file}"), ""), message);
        if let Err(e) = self.manifest() {
            return vec![in_state("files.json", e)];
        }
        if let Err(e) = self.verify_state() {
            return vec![in_state("schema.json", e)];
        }
        let applied = match self.app() {
            Ok(applied) => applied,
            Err(e) => return vec![in_state("app.json", e)],
        };
        let state = match self.state() {
            Ok(state) => state,
            Err(e) => return vec![in_state("schema.json", e)],
        };
        match schema::diff(&state, &schema::from_app(app), app.uses_roles(), &schema::renames(app, &applied)) {
            Ok(_) => Vec::new(),
            Err(problems) => problems.iter().map(|p| schema_diagnostic(source, app, p, before)).collect(),
        }
    }

    /// Work out what `apply` would do, without touching anything.
    ///
    /// The only description of the app this takes is the manifest: the
    /// schema, the migrations and the code are all worked out from it.
    pub fn plan(&self, app: &AppManifest, lang: &str, force: bool) -> Result<Plan, Vec<String>> {
        if !gen::has_emitter(lang) {
            return Err(vec![format!(
                "this build does not generate {lang}. It generates php, go and rust."
            )]);
        }
        let writer = self.writer().map_err(|e| vec![e])?;
        let state_from = writer.as_ref().filter(|w| w.older_format()).map(|w| w.version.clone());
        let applied_with = writer.filter(Writer::older).map(|w| w.version);
        let manifest = self.manifest().map_err(|e| vec![e])?;
        // Nothing is planned on top of a state that does not add up.
        self.verify_state().map_err(|e| vec![e])?;
        let state = self.state().map_err(|e| vec![e])?;
        let applied = self.app().map_err(|e| vec![e])?;
        let schema = schema::from_app(app);
        let changes = schema::diff(&state, &schema, app.uses_roles(), &schema::renames(app, &applied))
            .map_err(|problems| problems.into_iter().map(|p| p.message).collect::<Vec<_>>())?;

        let mut next = State { schema, batch: state.batch, users_role: state.users_role };
        // Every recorded batch becomes one migration in the target language.
        let mut batches = self.batches(self.batch_count()).map_err(|e| vec![e])?;
        let mut record = None;
        if !changes.is_empty() {
            next.batch += 1;
            next.users_role = state.users_role || app.uses_roles();
            let batch = Batch { batch: next.batch, changes: changes.clone() };
            record = Some(GenFile {
                path: Self::batch_path(next.batch),
                content: to_json(&batch).map_err(|e| vec![e])?,
                frozen: true,
                owned: false,
                from: None,
            });
            batches.push(batch);
        }
        let mut generated = generate(app, lang, &batches);
        generated.extend(record);
        // The state itself: the whole app and its schema, as data.
        let mut api_changes = app::api_changes(&applied.routes, &app.routes);
        api_changes.extend(app::value_changes(&applied, app));
        generated.push(GenFile::new(format!("{STATE}/app.json"), app.to_json().map_err(|e| vec![e])?));
        generated.push(GenFile::new(format!("{STATE}/schema.json"), to_json(&next).map_err(|e| vec![e])?));

        let carried = self.carried(app, &manifest, &generated);
        let mut files = Vec::new();
        for file in &generated {
            let on_disk = self.read(&file.path);
            let new_hash = hash(&file.content);
            if let Some((old, content)) = carried.get(&file.path) {
                files.push(FilePlan {
                    path: file.path.clone(),
                    action: Action::Create,
                    note: Some(format!("yours, carried over from {old} with your changes")),
                    content: Some(content.clone()),
                    frozen: false,
                    owned: true,
                    stub_hash: Some(new_hash),
                    from: file.from.clone(),
                    ejected: false,
                });
                continue;
            }
            // An ejected file is the developer's: what would be written is only news.
            if let Some(last) = manifest.ejected.get(&file.path) {
                let note = (last != &new_hash).then(|| "ejected; Highlevel would write it differently now, and leaves it as it is".to_string());
                files.push(FilePlan {
                    path: file.path.clone(),
                    action: Action::Unchanged,
                    note,
                    content: Some(file.content.clone()),
                    frozen: file.frozen,
                    owned: false,
                    stub_hash: None,
                    from: file.from.clone(),
                    ejected: true,
                });
                continue;
            }
            let (action, note) = if file.owned {
                owned_action(manifest.files.get(&file.path), on_disk.as_deref(), &new_hash, force)
            } else {
                match (manifest.files.get(&file.path), &on_disk) {
                (Some(_), None) => (Action::Create, Some("was deleted; restoring".to_string())),
                // The file no longer matches the hash recorded when it was written.
                (Some(managed), Some(disk)) if hash(disk) != managed.hash => {
                    if force {
                        (Action::Update, Some("escaped; overwriting the hand edit".to_string()))
                    } else {
                        (Action::Conflict, Some("escaped: edited by hand since it was generated".to_string()))
                    }
                }
                // Written once: an untouched migration is left exactly as it is.
                (Some(_), Some(_)) if file.frozen => (Action::Unchanged, None),
                (Some(managed), Some(_)) if managed.hash == new_hash => (Action::Unchanged, None),
                (Some(_), Some(_)) => (Action::Update, None),
                (None, None) => (Action::Create, None),
                (None, Some(disk)) if hash(disk) == new_hash => (Action::Unchanged, None),
                (None, Some(_)) => {
                    if force {
                        (Action::Update, Some("overwriting a file Highlevel did not write".to_string()))
                    } else {
                        (
                            Action::Conflict,
                            Some("already exists and was not written by Highlevel".to_string()),
                        )
                    }
                }
                }
            };
            files.push(FilePlan {
                path: file.path.clone(),
                action,
                note,
                content: Some(file.content.clone()),
                frozen: file.frozen,
                owned: file.owned,
                stub_hash: None,
                from: file.from.clone(),
                ejected: false,
            });
        }
        // Ejected files nothing generates any more are let go of.
        for path in manifest.ejected.keys().filter(|p| !generated.iter().any(|g| &g.path == *p)) {
            files.push(FilePlan {
                path: path.clone(),
                action: Action::Unchanged,
                note: Some("ejected, and no longer generated; it stays as it is".to_string()),
                content: None,
                frozen: false,
                owned: false,
                stub_hash: None,
                from: None,
                ejected: true,
            });
        }
        // Files generated before that the app no longer calls for.
        for (path, managed) in &manifest.files {
            if managed.frozen || generated.iter().any(|g| &g.path == path) {
                continue;
            }
            let moved = carried.iter().find(|(_, (old, _))| old == path).map(|(new, _)| new);
            let (action, note) = match self.read(path) {
                None => continue,
                Some(_) if moved.is_some() => {
                    (Action::Delete, Some(format!("moved to {}, with your changes", moved.unwrap())))
                }
                // Yours, as Highlevel wrote it: it goes with its entry.
                Some(disk) if managed.owned && hash(&disk) == managed.hash => {
                    (Action::Delete, Some("yours, but never changed; it goes with its entry".to_string()))
                }
                // Yours and changed: never deleted. Forced, it is left as it is and forgotten.
                Some(_) if managed.owned && force => {
                    (Action::Unchanged, Some("yours and changed; kept as it is, and no longer tracked".to_string()))
                }
                Some(_) if managed.owned => (
                    Action::Conflict,
                    Some("yours and changed, but nothing generated uses it any more: delete it, or `highlevel eject` it to keep it".to_string()),
                ),
                Some(disk) if hash(&disk) != managed.hash && !force => {
                    (Action::Conflict, Some("escaped: no longer generated, but edited by hand".to_string()))
                }
                Some(_) => (Action::Delete, None),
            };
            files.push(FilePlan { path: path.clone(), action, note, content: None, frozen: false, owned: managed.owned, stub_hash: None, from: None, ejected: false });
        }
        files.sort_by(|a, b| a.path.cmp(&b.path));
        // What apply goes on to change in the app's own files, worked out on a copy.
        let own = crate::wiring::preview(self, app, lang, &files);
        let behind = behind(app, &changes, &files);
        Ok(Plan { lang: lang.to_string(), files, changes, api_changes, state: next, own, behind, state_from, applied_with })
    }

    /// Classes of yours that a renamed entity takes with it. A class you
    /// changed is not left behind under the old name: it is written under the
    /// new one, its class and the class it extends renamed, and the rest as
    /// you wrote it. One you never changed is simply written again.
    fn carried(&self, app: &AppManifest, manifest: &Manifest, generated: &[GenFile]) -> BTreeMap<String, (String, String)> {
        let mut carried = BTreeMap::new();
        for file in generated.iter().filter(|f| f.owned) {
            if manifest.files.contains_key(&file.path) || self.read(&file.path).is_some() {
                continue;
            }
            let Some((dir, name)) = file.path.rsplit_once('/') else { continue };
            let Some(stem) = name.strip_suffix(".php") else { continue };
            for e in &app.entities {
                let Some(was) = e.was.as_deref().filter(|_| stem.contains(&e.name)) else { continue };
                let old_stem = stem.replacen(&e.name, was, 1);
                let old = format!("{dir}/{old_stem}.php");
                let still_generated = generated.iter().any(|g| g.path == old);
                let Some(managed) = manifest.files.get(&old).filter(|m| m.owned && !still_generated) else { continue };
                let Some(disk) = self.read(&old).filter(|disk| hash(disk) != managed.hash) else { continue };
                let content = disk
                    .replacen(&format!("\\{old_stem} as Generated;"), &format!("\\{stem} as Generated;"), 1)
                    .replacen(&format!("class {old_stem} extends Generated"), &format!("class {stem} extends Generated"), 1);
                carried.insert(file.path.clone(), (old, content));
                break;
            }
            // A renamed domain takes the class to its folder and namespace.
            let Some((domain, tail)) = file.path.strip_prefix("app/Domains/").and_then(|rest| rest.split_once('/')) else { continue };
            if carried.contains_key(&file.path) {
                continue;
            }
            let moved: Vec<(&String, &str)> = manifest
                .files
                .iter()
                .filter(|(_, managed)| managed.owned)
                .filter_map(|(path, _)| {
                    let (was, rest) = path.strip_prefix("app/Domains/")?.split_once('/')?;
                    (rest == tail && was != domain && !generated.iter().any(|g| &g.path == path)).then_some((path, was))
                })
                .collect();
            let [(old, was)] = moved[..] else { continue };
            let Some(disk) = self.read(old).filter(|disk| manifest.files.get(old).is_some_and(|m| hash(disk) != m.hash)) else { continue };
            let content = disk.replace(&format!("\\Domains\\{was}\\"), &format!("\\Domains\\{domain}\\"));
            carried.insert(file.path.clone(), (old.clone(), content));
        }
        carried
    }

    /// What Highlevel last wrote to a file, rebuilt from the app and the
    /// batches as they were applied. `None` when it cannot be told: the
    /// file was never written, or what is rebuilt is not what was recorded
    /// (another version of Highlevel wrote it).
    pub fn last_written(&self, path: &str) -> Option<String> {
        let manifest = self.manifest().ok()?;
        let recorded = manifest.files.get(path)?;
        let app = self.app().ok()?;
        let batches = self.batches(self.batch_count()).ok()?;
        generate(&app, &manifest.lang, &batches).into_iter().find(|f| f.path == path).map(|f| f.content).filter(|content| hash(content) == recorded.hash)
    }

    /// Carry out a plan and record what was written. `upgrade` is for
    /// `upgrade --apply`, which writes to a project pinned to an older
    /// Highlevel, and then moves the pin.
    pub fn apply(&self, plan: &Plan, upgrade: bool) -> Result<(), String> {
        match self.hold()? {
            Some(hold) if !(upgrade && hold.moved_by_upgrade()) => return Err(hold.refusal(None)),
            _ => {}
        }
        let mut manifest = self.manifest()?;
        manifest.tool_version = VERSION.to_string();
        manifest.state_format = STATE_FORMAT;
        manifest.lang = plan.lang.clone();
        for file in &plan.files {
            if file.ejected {
                match &file.content {
                    Some(content) => manifest.ejected.insert(file.path.clone(), hash(content)),
                    None => manifest.ejected.remove(&file.path),
                };
                continue;
            }
            match (file.action, &file.content) {
                (Action::Create | Action::Update, Some(content)) => {
                    self.write(&file.path, content)?;
                    let recorded = file.stub_hash.clone().unwrap_or_else(|| hash(content));
                    manifest
                        .files
                        .insert(file.path.clone(), Managed { hash: recorded, frozen: file.frozen, owned: file.owned, from: file.from.clone() });
                }
                (Action::Unchanged, Some(content)) => {
                    manifest
                        .files
                        .entry(file.path.clone())
                        .or_insert(Managed { hash: hash(content), frozen: file.frozen, owned: file.owned, from: None })
                        .from = file.from.clone();
                }
                // Yours and kept, but no longer anything Highlevel writes.
                (Action::Unchanged, None) => {
                    manifest.files.remove(&file.path);
                }
                (Action::Delete, _) => {
                    let path = self.root.join(&file.path);
                    fs::remove_file(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                    manifest.files.remove(&file.path);
                    // A folder left empty goes too: a renamed domain's, say.
                    let mut dir = path.parent();
                    while let Some(d) = dir.filter(|d| d.starts_with(&self.root) && *d != self.root) {
                        if fs::remove_dir(d).is_err() {
                            break;
                        }
                        dir = d.parent();
                    }
                }
                _ => {}
            }
        }
        self.write(&format!("{STATE}/files.json"), &to_json(&manifest)?)
    }
}

/// Which Highlevel last wrote a project's state, as its files.json says.
#[derive(Debug, Clone, PartialEq)]
pub struct Writer {
    /// `tool_version`.
    pub version: String,
    /// `state_format`, or, where an older version recorded none, the
    /// format it wrote.
    pub format: u64,
}

impl Writer {
    /// A newer Highlevel than this one: its state is read, when this one
    /// reads its format, but never written over. A version that cannot be
    /// read as one is not taken for an older one.
    pub fn newer(&self) -> bool {
        version(&self.version).is_none_or(|was| was > version(VERSION).unwrap_or_default())
    }

    /// An older Highlevel than this one: `upgrade` moves the project on.
    pub fn older(&self) -> bool {
        version(&self.version).is_some_and(|was| was < version(VERSION).unwrap_or_default())
    }

    /// A state in an older format, which the next apply rewrites.
    pub fn older_format(&self) -> bool {
        self.format < STATE_FORMAT
    }

    /// Where a version of Highlevel comes from, for now.
    fn how_to_get(version: &str) -> String {
        format!("There are no prebuilt binaries yet: build Highlevel {version} from its source, as README.md's Install says.")
    }
}

/// What keeps this Highlevel from writing to a project. Commands that only
/// read run, after a line that says so; those that write are refused.
#[derive(Debug, Clone, PartialEq)]
pub enum Hold {
    /// The state a newer Highlevel wrote, in a format this one reads.
    State(Writer),
    /// A pin to another minor version of Highlevel than this one. To a
    /// newer one, as a newer state is; to an older one until `upgrade
    /// --apply` moves it.
    Pin((u64, u64)),
}

impl Hold {
    /// A pin to an older minor version, which `upgrade --apply` moves to this one.
    pub fn moved_by_upgrade(&self) -> bool {
        matches!(self, Hold::Pin(pin) if *pin < this_minor())
    }

    /// What holds the project, at the start of what is said about it.
    fn what(&self) -> String {
        match self {
            Hold::State(writer) => format!("{STATE} was written by Highlevel {}", writer.version),
            Hold::Pin(pin) => format!("this project is pinned to Highlevel {} (`{PIN}` in {APP})", shown_minor(*pin)),
        }
    }

    /// The Highlevel that writes to the project.
    fn writes(&self) -> String {
        match self {
            Hold::State(writer) => writer.version.clone(),
            Hold::Pin(pin) => shown_minor(*pin),
        }
    }

    /// What a command that only reads says first.
    pub fn warning(&self) -> String {
        let v = self.writes();
        if self.moved_by_upgrade() {
            return format!(
                "{}, and this is Highlevel {VERSION}: this one reads it, and leaves writing to Highlevel {v} until `highlevel upgrade --apply` moves the pin to {}.",
                self.what(),
                shown_minor(this_minor())
            );
        }
        format!("{}, and this is Highlevel {VERSION}: this one reads it, and leaves writing to Highlevel {v} or later.", self.what())
    }

    /// Why a command that writes is refused, naming the command where it is known.
    pub fn refusal(&self, command: Option<&str>) -> String {
        let what = command.map_or("changing this project".to_string(), |c| format!("`highlevel {c}`"));
        let v = self.writes();
        let reads = "Commands that only read, such as `status`, `check` and `plan`, still run here. Nothing was changed.";
        if self.moved_by_upgrade() {
            let this = shown_minor(this_minor());
            return format!(
                "{}, and this is Highlevel {VERSION}: a newer Highlevel does not write to a project pinned to an older one until the pin is moved, so {what} is left to Highlevel {v}. \
                 Run `highlevel upgrade` to see what Highlevel {VERSION} writes differently, then `highlevel upgrade --apply` to write it and move the pin to {this}; \
                 or work on this project with Highlevel {v}: there are no prebuilt binaries yet, so build it from its source, as README.md's Install says. {reads}",
                self.what()
            );
        }
        let why = match self {
            Hold::State(_) => "an older Highlevel does not write over what a newer one wrote",
            Hold::Pin(_) => "an older Highlevel does not write to a project pinned to a newer one",
        };
        format!(
            "{}, and this is Highlevel {VERSION}: {why}, so {what} is left to Highlevel {v} or later. {} {reads}",
            self.what(),
            Writer::how_to_get(&v)
        )
    }
}

/// The app entry in what highlevel/app.json holds: the file itself, or the
/// one of its entries that is the app.
fn app_entry(value: &serde_json::Value) -> Option<&serde_json::Map<String, serde_json::Value>> {
    let is_app = |v: &&serde_json::Value| v.get("kind").and_then(serde_json::Value::as_str) == Some("app");
    match value {
        serde_json::Value::Array(entries) => entries.iter().find(is_app)?.as_object(),
        entry => entry.as_object(),
    }
}

fn app_entry_mut(value: &mut serde_json::Value) -> Option<&mut serde_json::Map<String, serde_json::Value>> {
    match value {
        serde_json::Value::Array(entries) => entries.iter_mut().find(|v| v.get("kind").and_then(serde_json::Value::as_str) == Some("app"))?.as_object_mut(),
        entry => entry.as_object_mut(),
    }
}

/// A pin as written: `0.6` is (0, 6). Anything else, a patch version
/// among it, is not one.
pub fn minor(text: &str) -> Option<(u64, u64)> {
    let (major, minor) = text.split_once('.')?;
    let number = |part: &str| (!part.is_empty() && part.chars().all(|c| c.is_ascii_digit())).then(|| part.parse::<u64>().ok()).flatten();
    Some((number(major)?, number(minor)?))
}

/// This Highlevel's minor version, which a project is pinned to: patch
/// versions within it are free.
pub fn this_minor() -> (u64, u64) {
    let (major, minor, _) = version(VERSION).unwrap_or_default();
    (major, minor)
}

/// A minor version as a pin writes it: `0.6`.
pub fn shown_minor((major, minor): (u64, u64)) -> String {
    format!("{major}.{minor}")
}

/// What a writer that gave the project its first pin says.
pub fn pinned_line() -> String {
    format!("Pinned this project to Highlevel {} (`{PIN}` in {APP}).", shown_minor(this_minor()))
}

/// A version as numbers to compare: `0.6.0` is (0, 6, 0). A pre-release
/// counts as its release. Not a version: `None`.
pub fn version(text: &str) -> Option<(u64, u64, u64)> {
    let core = text.trim().trim_start_matches('v').split(['-', '+']).next()?;
    let mut parts = core.split('.').map(|p| p.parse::<u64>().ok());
    let major = parts.next()??;
    let minor = parts.next().unwrap_or(Some(0))?;
    let patch = parts.next().unwrap_or(Some(0))?;
    parts.next().is_none().then_some((major, minor, patch))
}

/// Every file Highlevel writes for an app in a language, but the state:
/// the code, the OpenAPI documents, and a migration for each batch.
fn generate(app: &AppManifest, lang: &str, batches: &[Batch]) -> Vec<GenFile> {
    let mut generated: Vec<GenFile> = match lang {
        "go" => gen::go::generate(app),
        "rust" => gen::rust::generate(app),
        _ => gen::php::generate(app),
    };
    generated.extend(gen::openapi::generate(app));
    for batch in batches {
        match lang {
            "go" => generated.extend(gen::go::migrations(&batch.changes, batch.batch)),
            "rust" => generated.extend(gen::rust::migrations(&batch.changes, batch.batch)),
            _ => generated.extend(gen::php::migrations(&batch.changes, batch.batch)),
        }
    }
    if lang == "go" {
        generated.extend(gen::go::migration_list(app, batches));
    }
    // The tables of Laravel's packages that the port has no migrations of.
    if lang == "rust" {
        generated.extend(gen::rust::framework_migrations(app));
    }
    // Every PHP file comes out the way Pint's Laravel preset leaves it.
    for file in &mut generated {
        if file.path.ends_with(".php") && !file.path.ends_with(".blade.php") {
            file.content = gen::php_tidy::tidy(&file.content);
        }
    }
    generated
}

#[cfg(test)]
mod header_tests {
    use super::{base_of, version, without_header, Project, Writer, STATE, STATE_FORMAT, VERSION};

    #[test]
    fn a_state_in_a_newer_format_is_refused_and_a_newer_highlevels_is_read_but_not_written() {
        assert_eq!(version("0.6.0"), Some((0, 6, 0)));
        assert_eq!(version("0.7"), Some((0, 7, 0)));
        assert_eq!(version("1.0.0-beta.2"), Some((1, 0, 0)));
        assert_eq!(version("next"), None);
        let dir = std::env::temp_dir().join(format!("highlevel-state-version-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(STATE)).unwrap();
        let project = Project { root: dir.clone() };
        let written = |v: &str, format: Option<&str>| {
            let format = format.map(|f| format!("\"state_format\": {f}, ")).unwrap_or_default();
            std::fs::write(dir.join(STATE).join("files.json"), format!("{{\"tool_version\": \"{v}\", {format}\"lang\": \"php\", \"files\": {{}}}}")).unwrap()
        };
        let writer = |v: &str, format: u64| Some(Writer { version: v.to_string(), format });

        // A newer format: nothing of it is read.
        written("99.0.0", Some("2"));
        let refused = project.writer().unwrap_err();
        assert!(refused.starts_with(&format!("{STATE} was written by Highlevel 99.0.0 in state format 2, and this is Highlevel {VERSION}, which reads state format {STATE_FORMAT} and older")), "{refused}");
        assert!(refused.contains("build Highlevel 99.0.0 from its source") && refused.ends_with("Nothing was changed."), "{refused}");
        assert!(project.manifest().is_err() && project.state_version().is_err() && project.writable().is_err());
        written("99.0.0", Some("\"two\""));
        assert!(project.writer().unwrap_err().contains("in a newer state format"));

        // A newer version in this format: read, and refused only to write.
        written("99.0.0", Some("1"));
        assert_eq!(project.writer(), Ok(writer("99.0.0", 1)));
        assert!(project.manifest().is_ok());
        assert_eq!(project.state_version(), Ok(None));
        let newer = project.writer().unwrap().unwrap();
        assert!(newer.newer() && !newer.older());
        let refusal = project.writable().unwrap_err();
        assert_eq!(
            refusal,
            format!(
                "{STATE} was written by Highlevel 99.0.0, and this is Highlevel {VERSION}: an older Highlevel does not write over what a newer one wrote, so changing this project is left to Highlevel 99.0.0 or later. \
                 There are no prebuilt binaries yet: build Highlevel 99.0.0 from its source, as README.md's Install says. Commands that only read, such as `status`, `check` and `plan`, still run here. Nothing was changed."
            )
        );
        assert!(project.hold().unwrap().unwrap().refusal(Some("apply")).contains(", so `highlevel apply` is left to Highlevel 99.0.0 or later."));
        assert_eq!(project.hold().unwrap().unwrap().warning(), format!("{STATE} was written by Highlevel 99.0.0, and this is Highlevel {VERSION}: this one reads it, and leaves writing to Highlevel 99.0.0 or later."));
        // No format recorded: from 0.6.0 on, that is format 1.
        written("99.1.0", None);
        assert_eq!(project.writer(), Ok(writer("99.1.0", 1)));
        assert!(project.writable().is_err());
        written("a later one", None);
        assert!(project.writer().unwrap().unwrap().newer() && project.writable().is_err());

        // This version, and older ones; one before 0.6.0 wrote the format the next apply rewrites.
        written(VERSION, Some("1"));
        assert_eq!((project.state_version(), project.writable()), (Ok(None), Ok(())));
        written("0.3.0", None);
        assert_eq!(project.writer(), Ok(writer("0.3.0", 0)));
        assert_eq!(project.state_version(), Ok(Some("0.3.0".to_string())));
        let older = project.writer().unwrap().unwrap();
        assert!(older.older() && older.older_format() && !older.newer() && project.writable().is_ok());
        assert_eq!(project.manifest().map(|m| m.state_format), Ok(0));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_project_is_pinned_to_a_minor_version_and_written_to_by_that_one_alone() {
        use super::{minor, shown_minor, this_minor, Hold};
        assert_eq!((minor("0.6"), minor("12.30")), (Some((0, 6)), Some((12, 30))));
        for wrong in ["0.6.3", "zero", "0", "0.", ".6", "v0.6", "0.6-beta", " 0.6"] {
            assert_eq!(minor(wrong), None, "{wrong}");
        }
        let dir = std::env::temp_dir().join(format!("highlevel-pin-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("highlevel")).unwrap();
        let project = Project { root: dir.clone() };
        let app = |pin: &str| std::fs::write(dir.join("highlevel/app.json"), format!("{{\n  \"kind\": \"app\",\n  \"name\": \"shop\",{pin}\n  \"targets\": [\"php\"]\n}}\n")).unwrap();
        let this = shown_minor(this_minor());

        // None yet: nothing holds the project, and the first pin goes after the name.
        app("");
        assert_eq!((project.pin(), project.hold()), (None, Ok(None)));
        project.set_pin().unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("highlevel/app.json")).unwrap(), format!("{{\n  \"kind\": \"app\",\n  \"name\": \"shop\",\n  \"highlevel\": \"{this}\",\n  \"targets\": [\"php\"]\n}}\n"));
        assert_eq!((project.pin(), project.writable()), (Some(Ok(this_minor())), Ok(())));

        // An older one: read, and written to only by the upgrade that moves it.
        app("\n  \"highlevel\": \"0.5\",");
        let hold = project.hold().unwrap().unwrap();
        assert_eq!(hold, Hold::Pin((0, 5)));
        assert!(hold.moved_by_upgrade());
        assert_eq!(
            hold.warning(),
            format!("this project is pinned to Highlevel 0.5 (`highlevel` in highlevel/app.json), and this is Highlevel {VERSION}: this one reads it, and leaves writing to Highlevel 0.5 until `highlevel upgrade --apply` moves the pin to {this}.")
        );
        assert!(hold.refusal(Some("add")).contains(", so `highlevel add` is left to Highlevel 0.5. Run `highlevel upgrade` to see what"), "{}", hold.refusal(Some("add")));
        assert_eq!(project.writable(), Err(hold.refusal(None)));
        project.set_pin().unwrap();
        assert_eq!(project.pin(), Some(Ok(this_minor())));
        assert!(std::fs::read_to_string(dir.join("highlevel/app.json")).unwrap().contains(&format!("\"name\": \"shop\",\n  \"highlevel\": \"{this}\",\n  \"targets\"")));

        // A newer one, as a newer Highlevel's state: left to that version or a later one.
        app("\n  \"highlevel\": \"99.0\",");
        let hold = project.hold().unwrap().unwrap();
        assert!(!hold.moved_by_upgrade());
        assert_eq!(
            hold.refusal(Some("apply")),
            format!(
                "this project is pinned to Highlevel 99.0 (`highlevel` in highlevel/app.json), and this is Highlevel {VERSION}: an older Highlevel does not write to a project pinned to a newer one, \
                 so `highlevel apply` is left to Highlevel 99.0 or later. There are no prebuilt binaries yet: build Highlevel 99.0 from its source, as README.md's Install says. \
                 Commands that only read, such as `status`, `check` and `plan`, still run here. Nothing was changed."
            )
        );

        // One that is not a version holds nothing: `check` refuses it. In a list of entries, the app's is read.
        app("\n  \"highlevel\": 0.6,");
        assert_eq!((project.pin(), project.hold()), (Some(Err("0.6".to_string())), Ok(None)));
        std::fs::write(dir.join("highlevel/app.json"), "[{\"kind\": \"term\", \"name\": \"x\"}, {\"kind\": \"app\", \"name\": \"shop\", \"highlevel\": \"0.5\"}]").unwrap();
        assert_eq!(project.pin(), Some(Ok((0, 5))));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_class_of_yours_has_its_base_where_each_language_writes_it() {
        assert_eq!(base_of("app/Domains/Sales/Models/Order.php").as_deref(), Some("app/Highlevel/Generated/Domains/Sales/Models/Order.php"));
        assert_eq!(base_of("models/order.go").as_deref(), Some("models/order_gen.go"));
        assert_eq!(base_of("src/models/order.rs").as_deref(), Some("src/models/order_gen.rs"));
        assert_eq!(base_of("app/Highlevel/Generated/Domains/Sales/Models/Order.php"), None);
        assert_eq!(base_of("models/order_gen.go"), None);
        assert_eq!(base_of("resources/js/components/custom/chart.tsx"), None);
    }

    #[test]
    fn the_generated_header_comes_off_and_the_code_stays() {
        let php = "<?php\n\n// Generated by Highlevel. Do not edit this file.\n// Change the entries in highlevel/ and run `highlevel apply`.\n// Your own code goes in App\\Models\\Order, which extends this class.\n\nnamespace App;\n\n// a comment of the code's own\n";
        assert_eq!(without_header(php), "<?php\n\nnamespace App;\n\n// a comment of the code's own\n");
        let tsx = "// Generated by Highlevel. Do not edit this file.\n// Change the entries in highlevel/ and run `highlevel apply`.\n\nimport x from 'y';\n";
        assert_eq!(without_header(tsx), "import x from 'y';\n");
        let css = "/*\n * Generated by Highlevel. Do not edit this file.\n * The tokens are in highlevel/ui.json.\n *\n * Laid over the kit's own.\n */\n\nhtml:root {}\n";
        assert_eq!(without_header(css), "/*\n * Laid over the kit's own.\n */\n\nhtml:root {}\n");
        let blade = "{{-- Generated by Highlevel. Do not edit this file. --}}\n<link rel=\"icon\">\n";
        assert_eq!(without_header(blade), "<link rel=\"icon\">\n");
        assert_eq!(without_header("<?php\n\nnamespace App;\n"), "<?php\n\nnamespace App;\n");
    }
}
