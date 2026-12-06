//! The project on disk: the `highlevel/` folder, the manifest of generated
//! files, the applied schema, and the plan/apply cycle.

use crate::app::{self, ApiChange, AppManifest};
use crate::source::Files;
use crate::gen::{self, GenFile};
use crate::schema::{self, Batch, Change, State};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const DIR: &str = "highlevel";
/// Everything the tool writes about the project lives here, as JSON.
pub const STATE: &str = "highlevel/state";
/// Folders under `highlevel/` that hold something other than source entries.
const NOT_SPEC: [&str; 8] =
    ["skills", "templates", "native", "ui", "plugins", "state", ".cache", "brand"];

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
    pub lang: String,
    pub files: BTreeMap<String, Managed>,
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
}

pub struct Plan {
    pub lang: String,
    pub files: Vec<FilePlan>,
    pub changes: Vec<Change>,
    pub api_changes: Vec<ApiChange>,
    pub state: State,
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
            return Err(format!(
                "{} has no {DIR}/ folder. Run `highlevel init` there to create one.",
                root.display()
            ));
        }
        let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
        for dir in cwd.ancestors() {
            if dir.join(DIR).join("app.json").is_file() {
                return Ok(Project { root: dir.to_path_buf() });
            }
        }
        Err(format!(
            "no {DIR}/ folder found here or in any parent folder. Run `highlevel init` to create one."
        ))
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
        self.json(&format!("{STATE}/files.json"))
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
    pub fn ensure_stubs(&self, app: &AppManifest) -> Result<Vec<String>, String> {
        let mut created = Vec::new();
        for n in &app.services {
            for lang in crate::check::LANGUAGES {
                let path = Self::body_path(&n.name, lang);
                if self.read(&path).is_none() {
                    self.write(&path, &gen::stub(lang, app, n))?;
                    created.push(path);
                }
            }
        }
        Ok(created)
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

    // --------------------------------------------------------- plan/apply

    /// Work out what `apply` would do, without touching anything.
    ///
    /// The only description of the app this takes is the manifest: the
    /// schema, the migrations and the code are all worked out from it.
    pub fn plan(&self, app: &AppManifest, lang: &str, force: bool) -> Result<Plan, Vec<String>> {
        if !gen::has_emitter(lang) {
            return Err(vec![format!(
                "the {lang} emitter is not part of v0.1. This build generates php; \
                 go and rust are planned for v0.5."
            )]);
        }
        let manifest = self.manifest().map_err(|e| vec![e])?;
        // Nothing is planned on top of a state that does not add up.
        self.verify_state().map_err(|e| vec![e])?;
        let state = self.state().map_err(|e| vec![e])?;
        let schema = schema::from_app(app);
        let changes = schema::diff(&state, &schema, app.uses_roles(), &schema::renames(app))?;

        let mut generated: Vec<GenFile> = gen::php::generate(app);
        generated.extend(gen::openapi::generate(app));
        let mut next = State { schema, batch: state.batch, users_role: state.users_role };
        // Every recorded batch becomes one migration in the target language.
        let mut batches = self.batches(self.batch_count()).map_err(|e| vec![e])?;
        if !changes.is_empty() {
            next.batch += 1;
            next.users_role = state.users_role || app.uses_roles();
            let batch = Batch { batch: next.batch, changes: changes.clone() };
            generated.push(GenFile {
                path: Self::batch_path(next.batch),
                content: to_json(&batch).map_err(|e| vec![e])?,
                frozen: true,
                owned: false,
                from: None,
            });
            batches.push(batch);
        }
        for batch in &batches {
            generated.extend(gen::php::migrations(&batch.changes, batch.batch));
        }
        // The state itself: the whole app and its schema, as data.
        let api_changes = app::api_changes(&self.app().map_err(|e| vec![e])?.routes, &app.routes);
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
                    Some("yours and changed, but the class it extends is no longer generated: delete it, or `highlevel eject` it to keep it".to_string()),
                ),
                Some(disk) if hash(&disk) != managed.hash && !force => {
                    (Action::Conflict, Some("escaped: no longer generated, but edited by hand".to_string()))
                }
                Some(_) => (Action::Delete, None),
            };
            files.push(FilePlan { path: path.clone(), action, note, content: None, frozen: false, owned: managed.owned, stub_hash: None, from: None });
        }
        files.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(Plan { lang: lang.to_string(), files, changes, api_changes, state: next })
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
        }
        carried
    }

    /// Carry out a plan and record what was written.
    pub fn apply(&self, plan: &Plan) -> Result<(), String> {
        let mut manifest = self.manifest()?;
        manifest.tool_version = VERSION.to_string();
        manifest.lang = plan.lang.clone();
        for file in &plan.files {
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
                }
                _ => {}
            }
        }
        self.write(&format!("{STATE}/files.json"), &to_json(&manifest)?)
    }
}
