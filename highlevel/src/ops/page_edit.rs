//! Pages and their blocks, changed one at a time: a custom page added or
//! removed, a block added, changed, moved or taken out. A model's page that
//! has no entry of its own is written out from its default blocks the first
//! time one of its blocks changes, and goes back to them when it is removed.

use super::{pretty, usage, Ctx, Edit, Failure};
use crate::names::snake;
use crate::pages::{component, CATALOG};
use crate::source::Source;
use serde_json::{json, Map, Value};

type Entry = Map<String, Value>;

/// What a page name names: a custom page, or a view of a model's resource.
enum Named {
    Custom(String),
    View(String, String),
}

fn named(ctx: &Ctx, name: &str) -> Result<Named, Failure> {
    if ctx.source.ui.is_none() {
        return usage("The app has no pages yet. Turn them on with `highlevel add ui`.");
    }
    if let Some((model, view)) = name.split_once('.') {
        if !crate::pages::VIEWS.contains(&view) {
            return usage(format!("`{view}` is not a view of a model's resource; views: {}", crate::pages::VIEWS.join(", ")));
        }
        if ctx.source.model(model).is_none() {
            return usage(format!("There is no model `{model}`."));
        }
        return Ok(Named::View(model.to_string(), view.to_string()));
    }
    Ok(Named::Custom(name.to_string()))
}

fn is_page(e: &Value, which: &Named) -> bool {
    let text = |key: &str| e.get(key).and_then(Value::as_str);
    text("kind") == Some("page")
        && match which {
            Named::Custom(name) => text("name") == Some(name) && text("resource").is_none(),
            Named::View(model, view) => text("resource") == Some(model) && text("view") == Some(view),
        }
}

/// The file a page entry is written in, if it has one.
fn file_of(ctx: &Ctx, which: &Named) -> Option<String> {
    ctx.files.iter().find_map(|(path, content)| {
        let value: Value = serde_json::from_str(content).ok()?;
        let found = match &value {
            Value::Array(items) => items.iter().any(|e| is_page(e, which)),
            single => is_page(single, which),
        };
        found.then(|| path.clone())
    })
}

/// Change a page's entry where it is written, writing one out first for a
/// model's page that has none.
fn change_page(ctx: &Ctx, name: &str, change: impl FnOnce(&mut Entry) -> Result<String, Failure>) -> Result<Edit, Failure> {
    let which = named(ctx, name)?;
    let (path, mut value) = match file_of(ctx, &which) {
        Some(path) => {
            let value: Value = serde_json::from_str(&ctx.files[&path]).map_err(|e| Failure::Usage(format!("{path}: {e}")))?;
            (path, value)
        }
        None => match &which {
            Named::Custom(name) => return usage(format!("There is no page `{name}`. Add it with `highlevel add page {name}`.")),
            Named::View(model, view) => {
                let app = crate::app::from_source(ctx.source).map_err(Failure::Usage)?;
                let Some(c) = app.controllers.iter().find(|c| c.entity == *model && Some(&c.api) == app.ui.as_ref().map(|u| &u.api)) else {
                    return usage(format!("{model} has no pages: the pages' API does not serve it. Add it with `highlevel add resource {model}`."));
                };
                if !crate::pages::views_of(c).contains(&view.as_str()) {
                    return usage(format!("{model} has no {view} page: its controller does not serve it."));
                }
                let blocks = crate::pages::default_blocks(&app, c, view);
                let domain = ctx.source.model(model).and_then(|m| m.domain.clone());
                let path = Source::path(domain.as_deref(), "pages", None, &format!("{model}.{view}"));
                (path, json!({ "kind": "page", "resource": model, "view": view, "blocks": blocks }))
            }
        },
    };
    let entry = match &mut value {
        Value::Array(items) => items.iter_mut().find(|e| is_page(e, &which)),
        single => Some(single),
    };
    let Some(Value::Object(entry)) = entry else { return usage(format!("{path} no longer holds the page.")) };
    let summary = change(entry)?;
    Ok(Edit { files: vec![(path, pretty(&value))], summary, ..Edit::default() })
}

pub struct PageArgs<'a> {
    pub name: &'a str,
    pub title: Option<&'a str>,
    pub path: Option<&'a str>,
    pub icon: Option<&'a str>,
    pub range: Option<&'a str>,
    pub allow: &'a [String],
    pub nav: Option<bool>,
    pub domain: Option<&'a str>,
}

/// A custom page, with a header to start from.
pub fn add_page(ctx: &Ctx, args: &PageArgs) -> Result<Edit, Failure> {
    if let Named::View(..) = named(ctx, args.name)? {
        return usage("A model's pages are there already. Change one with `highlevel add block` or `highlevel write`.");
    }
    let name = args.name;
    if !name.chars().next().is_some_and(|c| c.is_ascii_uppercase()) || !name.chars().all(|c| c.is_ascii_alphanumeric()) {
        return usage(format!("A page is named in StudlyCase, as a model is: `{}`.", crate::names::studly(name)));
    }
    if file_of(ctx, &Named::Custom(name.to_string())).is_some() {
        return usage(format!("Page `{name}` already exists."));
    }
    let mut entry = Entry::new();
    entry.insert("kind".into(), json!("page"));
    entry.insert("name".into(), json!(name));
    if let Some(domain) = args.domain {
        entry.insert("domain".into(), json!(domain));
    }
    if let Some(title) = args.title {
        entry.insert("title".into(), json!(title));
    }
    if let Some(path) = args.path {
        entry.insert("path".into(), json!(path.trim_matches('/')));
    }
    if let Some(icon) = args.icon {
        entry.insert("icon".into(), json!(icon));
    }
    if !args.allow.is_empty() {
        entry.insert("allow".into(), json!(args.allow));
    }
    if let Some(nav) = args.nav {
        entry.insert("nav".into(), json!(nav));
    }
    if let Some(range) = args.range {
        entry.insert("range".into(), json!(range));
    }
    entry.insert("blocks".into(), json!([{ "type": "header" }]));
    let path = Source::path(args.domain, "pages", None, name);
    if ctx.files.contains_key(&path) {
        return usage(format!("{path} already exists."));
    }
    Ok(Edit { files: vec![(path, pretty(&Value::Object(entry)))], summary: format!("page {name}"), ..Edit::default() })
}

/// A custom page goes; a model's page goes back to its default blocks.
pub fn remove_page(ctx: &Ctx, name: &str) -> Result<Edit, Failure> {
    let which = named(ctx, name)?;
    let Some(path) = file_of(ctx, &which) else {
        return match which {
            Named::Custom(name) => usage(format!("There is no page `{name}`.")),
            Named::View(..) => usage(format!("{name} has its default blocks already.")),
        };
    };
    let mut value: Value = serde_json::from_str(&ctx.files[&path]).map_err(|e| Failure::Usage(format!("{path}: {e}")))?;
    let summary = match which {
        Named::Custom(_) => format!("page {name}"),
        Named::View(..) => format!("the blocks written for {name}, which has its default ones again"),
    };
    let left = match &mut value {
        Value::Array(items) => {
            items.retain(|e| !is_page(e, &which));
            !items.is_empty()
        }
        _ => false,
    };
    // A page at the foot of the sidebar leaves it too.
    let mut docs = super::Docs::load(ctx)?;
    if left {
        docs.files.insert(path, value);
    } else {
        docs.files.remove(&path);
    }
    Ok(docs.finish(ctx, summary))
}

// ------------------------------------------------------------------ blocks

/// A block, from JSON or from its type and `prop=value` pairs:
/// `stat model=Order measure=sum:total compare=true`.
pub fn block(words: &[String]) -> Result<Value, String> {
    let Some(first) = words.first() else { return Err("say what block: `stat model=Order`, or its JSON".into()) };
    let mut b = if first.trim_start().starts_with('{') {
        let value: Value = serde_json::from_str(first).map_err(|e| format!("the block is not valid JSON: {e}"))?;
        if !value.is_object() {
            return Err("a block is a JSON object".into());
        }
        value
    } else {
        json!({ "type": first })
    };
    for pair in &words[1..] {
        let (key, value) = pair.split_once('=').ok_or_else(|| format!("`{pair}` is not prop=value"))?;
        b[key] = prop_value(value);
    }
    let ty = b.get("type").and_then(Value::as_str).unwrap_or_default().to_string();
    if component(&ty).is_none() {
        let names: Vec<&str> = CATALOG.iter().map(|c| c.name).collect();
        return Err(format!("there is no component `{ty}`; components: {}", names.join(", ")));
    }
    Ok(b)
}

/// An id from a title: `Orders by day` gives `orders_by_day`.
fn id_from(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('_') {
            out.push('_');
        }
    }
    let out = out.trim_end_matches('_').to_string();
    // An id starts with a letter.
    if out.starts_with(|c: char| c.is_ascii_digit()) {
        format!("block_{out}")
    } else {
        out
    }
}

/// A prop's value: JSON when it reads as JSON, text otherwise.
fn prop_value(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|_| Value::from(text))
}

/// The ids a page's blocks have, as the page gives them: a block's own, or
/// its type, numbered when it is taken.
struct Ids(Vec<String>);

impl Ids {
    fn take(&mut self, b: &Entry) -> Option<String> {
        let ty = b.get("type").and_then(Value::as_str)?;
        component(ty)?;
        let base = match b.get("id").and_then(Value::as_str) {
            Some(id) if !id.is_empty() => snake(id),
            _ => ty.to_string(),
        };
        let mut id = base.clone();
        let mut n = 2;
        while self.0.contains(&id) {
            id = format!("{base}_{n}");
            n += 1;
        }
        self.0.push(id.clone());
        Some(id)
    }
}

/// Where a block is: the list it is in, by the path of indexes to it.
#[derive(Clone, Debug)]
enum Step {
    Block(usize),
    Tab(usize),
}

fn find(list: &[Value], ids: &mut Ids, wanted: &str, at: &mut Vec<Step>) -> bool {
    for (i, b) in list.iter().enumerate() {
        let Some(map) = b.as_object() else { continue };
        let id = ids.take(map);
        at.push(Step::Block(i));
        if id.as_deref() == Some(wanted) {
            return true;
        }
        if let Some(inner) = map.get("blocks").and_then(Value::as_array) {
            if find(inner, ids, wanted, at) {
                return true;
            }
        }
        for (t, tab) in map.get("tabs").and_then(Value::as_array).into_iter().flatten().enumerate() {
            if let Some(inner) = tab.get("blocks").and_then(Value::as_array) {
                at.push(Step::Tab(t));
                if find(inner, ids, wanted, at) {
                    return true;
                }
                at.pop();
            }
        }
        at.pop();
    }
    false
}

/// Every id the page's blocks have.
fn all_ids(list: &[Value], ids: &mut Ids) {
    for b in list {
        let Some(map) = b.as_object() else { continue };
        ids.take(map);
        if let Some(inner) = map.get("blocks").and_then(Value::as_array) {
            all_ids(inner, ids);
        }
        for tab in map.get("tabs").and_then(Value::as_array).into_iter().flatten() {
            if let Some(inner) = tab.get("blocks").and_then(Value::as_array) {
                all_ids(inner, ids);
            }
        }
    }
}

fn locate(entry: &Entry, id: &str) -> Option<Vec<Step>> {
    let list = entry.get("blocks").and_then(Value::as_array)?;
    let mut at = Vec::new();
    find(list, &mut Ids(Vec::new()), id, &mut at).then_some(at)
}

/// The list of blocks a path leads into, and the block's place in it.
fn list_at<'e>(entry: &'e mut Entry, path: &[Step]) -> Option<(&'e mut Vec<Value>, usize)> {
    let (last, rest) = path.split_last()?;
    let Step::Block(index) = last else { return None };
    let mut list = entry.get_mut("blocks")?.as_array_mut()?;
    let mut i = 0;
    while i < rest.len() {
        let Step::Block(b) = rest[i] else { return None };
        let block = list.get_mut(b)?;
        match rest.get(i + 1) {
            Some(Step::Tab(t)) => {
                list = block.get_mut("tabs")?.get_mut(*t)?.get_mut("blocks")?.as_array_mut()?;
                i += 2;
            }
            _ => {
                list = block.get_mut("blocks")?.as_array_mut()?;
                i += 1;
            }
        }
    }
    Some((list, *index))
}

fn ids_text(entry: &Entry) -> String {
    let mut ids = Ids(Vec::new());
    all_ids(entry.get("blocks").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default(), &mut ids);
    ids.0.join(", ")
}

fn missing<T>(page: &str, id: &str, entry: &Entry) -> Result<T, Failure> {
    usage(format!("The page {page} has no block `{id}`; blocks: {}", ids_text(entry)))
}

/// Where a new block goes.
pub struct Place<'a> {
    /// Into a grid or a section, or a tabs block's tab, by id.
    pub into: Option<&'a str>,
    /// The tab of a tabs block, by its label.
    pub tab: Option<&'a str>,
    /// Before a block, by id, in whatever it is in.
    pub before: Option<&'a str>,
    /// At the end of the page, or of `into`: how a move says it goes last.
    pub last: bool,
}

/// Add a block to a page, with an id of its own when it has none.
pub fn add_block(ctx: &Ctx, page: &str, mut b: Value, place: &Place) -> Result<Edit, Failure> {
    change_page(ctx, page, |entry| {
        let blocks = entry.entry("blocks").or_insert_with(|| json!([]));
        if !blocks.is_array() {
            *blocks = json!([]);
        }
        // An id that says what it is: its title or label, else its type.
        let mut ids = Ids(Vec::new());
        all_ids(entry["blocks"].as_array().map(Vec::as_slice).unwrap_or_default(), &mut ids);
        let ty = b["type"].as_str().unwrap_or_default().to_string();
        let base = match b.get("id").and_then(Value::as_str) {
            Some(id) if !id.is_empty() => {
                if ids.0.contains(&snake(id)) {
                    return usage(format!("The page {page} has a block `{}` already.", snake(id)));
                }
                snake(id)
            }
            _ => b.get("title").or_else(|| b.get("label")).and_then(Value::as_str).map(id_from).filter(|s| !s.is_empty()).unwrap_or_else(|| ty.clone()),
        };
        // A grid or a section starts empty, ready for blocks to go into it.
        if matches!(ty.as_str(), "grid" | "section") && b.get("blocks").is_none() {
            b["blocks"] = json!([]);
        }
        let mut id = base.clone();
        let mut n = 2;
        while ids.0.contains(&id) {
            id = format!("{base}_{n}");
            n += 1;
        }
        // The id first, after the type, where a reader looks for it.
        if let Value::Object(map) = &mut b {
            map.remove("id");
            map.shift_insert(1, "id".into(), json!(id));
        }
        let to = match (place.before, place.into) {
            (Some(before), _) => {
                let Some(path) = locate(entry, before) else { return missing(page, before, entry) };
                let Some((list, index)) = list_at(entry, &path) else { return missing(page, before, entry) };
                list.insert(index, b);
                format!("before {before}")
            }
            (None, Some(into)) => {
                let Some(path) = locate(entry, into) else { return missing(page, into, entry) };
                let Some((list, index)) = list_at(entry, &path) else { return missing(page, into, entry) };
                let host = &mut list[index];
                let kind = host["type"].as_str().unwrap_or_default().to_string();
                match kind.as_str() {
                    "grid" | "section" => {
                        let inner = host.as_object_mut().map(|m| m.entry("blocks").or_insert_with(|| json!([])));
                        match inner.and_then(Value::as_array_mut) {
                            Some(inner) => inner.push(b),
                            None => return usage(format!("The blocks of {into} are not a list.")),
                        }
                        format!("into {into}")
                    }
                    "tabs" => {
                        let tabs = host.get_mut("tabs").and_then(Value::as_array_mut);
                        let Some(tabs) = tabs else { return usage(format!("{into} has no tabs.")) };
                        let labels: Vec<String> = tabs.iter().filter_map(|t| t["label"].as_str().map(str::to_string)).collect();
                        let Some(label) = place.tab else {
                            return usage(format!("Say which tab of {into} with --tab: {}.", labels.join(", ")));
                        };
                        let Some(tab) = tabs.iter_mut().find(|t| t["label"] == json!(label)) else {
                            return usage(format!("{into} has no tab `{label}`; tabs: {}.", labels.join(", ")));
                        };
                        match tab.as_object_mut().map(|m| m.entry("blocks").or_insert_with(|| json!([]))).and_then(Value::as_array_mut) {
                            Some(inner) => inner.push(b),
                            None => return usage(format!("The blocks of the tab {label} are not a list.")),
                        }
                        format!("into the tab {label} of {into}")
                    }
                    other => return usage(format!("{into} is a {other}; blocks go into a grid, a section or a tab.")),
                }
            }
            (None, None) => {
                if let Some(list) = entry.get_mut("blocks").and_then(Value::as_array_mut) {
                    list.push(b);
                }
                "at the end".to_string()
            }
        };
        Ok(format!("block {id} ({ty}) on {page}, {to}"))
    })
}

/// Set a block's props, `prop=value`; `prop=null` takes one out.
pub fn change_block(ctx: &Ctx, page: &str, id: &str, pairs: &[String]) -> Result<Edit, Failure> {
    if pairs.is_empty() {
        return usage("Say what changes: prop=value, or prop=null to take a prop out.");
    }
    let mut changes: Vec<(String, Value)> = Vec::new();
    for pair in pairs {
        let Some((key, value)) = pair.split_once('=') else { return usage(format!("`{pair}` is not prop=value.")) };
        if key == "type" {
            return usage("A block keeps its type. Remove it and add another.");
        }
        changes.push((key.to_string(), prop_value(value)));
    }
    change_page(ctx, page, |entry| {
        let Some(path) = locate(entry, id) else { return missing(page, id, entry) };
        let Some((list, index)) = list_at(entry, &path) else { return missing(page, id, entry) };
        let Some(block) = list[index].as_object_mut() else { return missing(page, id, entry) };
        let had_id = block.contains_key("id");
        for (key, value) in &changes {
            if value.is_null() {
                block.shift_remove(key);
            } else {
                block.insert(key.clone(), value.clone());
            }
        }
        // A block named by the id it was given keeps it.
        if !had_id && !block.contains_key("id") {
            block.shift_insert(1.min(block.len()), "id".into(), json!(id));
        }
        let names: Vec<&str> = changes.iter().map(|(k, _)| k.as_str()).collect();
        Ok(format!("{} of block {id} on {page}", names.join(", ")))
    })
}

/// Take a block out of a page, with the blocks inside it.
pub fn remove_block(ctx: &Ctx, page: &str, id: &str) -> Result<Edit, Failure> {
    change_page(ctx, page, |entry| {
        let Some(path) = locate(entry, id) else { return missing(page, id, entry) };
        let Some((list, index)) = list_at(entry, &path) else { return missing(page, id, entry) };
        let gone = list.remove(index);
        let inside = gone.get("blocks").and_then(Value::as_array).map_or(0, Vec::len)
            + gone.get("tabs").and_then(Value::as_array).into_iter().flatten().filter_map(|t| t["blocks"].as_array()).map(Vec::len).sum::<usize>();
        let with = match inside {
            0 => String::new(),
            1 => ", with the block inside it".to_string(),
            n => format!(", with the {n} blocks inside it"),
        };
        Ok(format!("block {id} from {page}{with}"))
    })
}

/// Move a block before another, or into a grid, section or tab.
pub fn move_block(ctx: &Ctx, page: &str, id: &str, place: &Place) -> Result<Edit, Failure> {
    if place.before.is_none() && place.into.is_none() && !place.last {
        return usage("Say where it goes: --before <id>, --into <id>, or --last.");
    }
    if place.before == Some(id) || place.into == Some(id) {
        return usage("A block cannot go before or into itself.");
    }
    // Taken out, then put back in its new place under the same id.
    let taken = change_page(ctx, page, |entry| {
        let Some(path) = locate(entry, id) else { return missing(page, id, entry) };
        let Some((list, index)) = list_at(entry, &path) else { return missing(page, id, entry) };
        let mut gone = list.remove(index);
        if let Value::Object(map) = &mut gone {
            map.shift_insert(1.min(map.len()), "id".into(), json!(id));
        }
        entry.insert("_moving".into(), gone);
        Ok(String::new())
    })?;
    let (path, content) = taken.files.into_iter().next().ok_or_else(|| Failure::Usage("nothing to move".into()))?;
    let mut value: Value = serde_json::from_str(&content).map_err(|e| Failure::Usage(e.to_string()))?;
    let which = named(ctx, page)?;
    let entry = match &mut value {
        Value::Array(items) => items.iter_mut().find(|e| is_page(e, &which)),
        single => Some(single),
    };
    let Some(Value::Object(entry)) = entry else { return usage("The page went missing.") };
    let moving = entry.shift_remove("_moving").unwrap_or(Value::Null);
    if place.into.is_some_and(|into| locate_in(&moving, into).is_some()) || place.before.is_some_and(|before| locate_in(&moving, before).is_some()) {
        return usage(format!("{id} cannot go inside itself."));
    }
    let mut files = ctx.files.clone();
    files.insert(path.clone(), pretty(&value));
    let source_files = files;
    let moved_ctx = Ctx { project: ctx.project, files: &source_files, source: ctx.source };
    let mut edit = add_block(&moved_ctx, page, moving, place)?;
    edit.summary = format!("block {id} on {page}, {}", edit.summary.rsplit(", ").next().unwrap_or_default());
    Ok(edit)
}

/// Whether a block holds one with this id.
fn locate_in(block: &Value, id: &str) -> Option<()> {
    let mut entry = Entry::new();
    entry.insert("blocks".into(), json!([block]));
    let path = locate(&entry, id)?;
    (path.len() > 1).then_some(())
}
