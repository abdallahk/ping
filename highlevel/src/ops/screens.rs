//! Operations on the screens: turning them on and off, and their design tokens.

use super::{create, rewrite, usage, Ctx, Edit, Failure};
use crate::project::DIR;
use crate::ui::{self, Tokens, MODES};
use serde_json::{json, Map, Value};

fn file() -> String {
    format!("{DIR}/ui.json")
}

/// The ui entry, where it is written; or a refusal that says how to start one.
fn entry_file(ctx: &Ctx) -> Result<String, Failure> {
    match &ctx.source.ui {
        Some(ui) => Ok(ui.file.clone()),
        None => usage("The app has no pages yet. Turn them on with `highlevel add ui`."),
    }
}

pub struct UiArgs<'a> {
    pub kit: Option<&'a str>,
    pub api: Option<&'a str>,
    pub prefix: Option<&'a str>,
}

/// Turn the pages on, or change which kit, API or prefix they have.
pub fn add_ui(ctx: &Ctx, args: &UiArgs) -> Result<Edit, Failure> {
    let set = |entry: &mut Map<String, Value>| {
        if let Some(kit) = args.kit {
            entry.insert("kit".into(), json!(kit));
        }
        if let Some(api) = args.api {
            entry.insert("api".into(), json!(api));
        }
        match args.prefix {
            Some("" | "/") => drop(entry.shift_remove("prefix")),
            Some(prefix) => drop(entry.insert("prefix".into(), json!(prefix.trim_matches('/')))),
            None => {}
        }
    };
    let file = match &ctx.source.ui {
        Some(ui) => rewrite(ctx, &ui.file.clone(), "ui", None, set)?,
        None => {
            let mut entry = Map::new();
            entry.insert("kind".into(), json!("ui"));
            entry.insert("kit".into(), json!("react"));
            set(&mut entry);
            create(ctx, file(), Value::Object(entry))?
        }
    };
    Ok(Edit { files: vec![file], summary: "the pages".into(), ..Edit::default() })
}

/// Turn the pages off. The generated pages go at the next `apply`.
pub fn remove_ui(ctx: &Ctx) -> Result<Edit, Failure> {
    let path = entry_file(ctx)?;
    let text = ctx.files.get(&path).cloned().unwrap_or_default();
    let value: Value = serde_json::from_str(&text).map_err(|e| Failure::Usage(format!("{path}: {e}")))?;
    let mut edit = Edit { summary: "the pages, and their design tokens".into(), ..Edit::default() };
    match value {
        Value::Array(mut items) => {
            items.retain(|v| v.get("kind").and_then(Value::as_str) != Some("ui"));
            if items.is_empty() {
                edit.delete.push(path);
            } else {
                edit.files.push((path, super::pretty(&Value::Array(items))));
            }
        }
        _ => edit.delete.push(path),
    }
    Ok(edit)
}

/// Write the tokens back into the entry, leaving out what is empty.
fn put_tokens(entry: &mut Map<String, Value>, tokens: &Tokens) {
    let value = serde_json::to_value(tokens).unwrap_or(Value::Null);
    if tokens.is_empty() {
        entry.shift_remove("tokens");
    } else if let Some(at) = entry.keys().position(|k| k == "tokens") {
        entry.shift_remove("tokens");
        entry.shift_insert(at, "tokens".into(), value);
    } else {
        // Before the icons, where a reader expects it.
        let at = entry.keys().position(|k| k == "icons").unwrap_or(entry.len());
        entry.shift_insert(at, "tokens".into(), value);
    }
}

fn tokens_of(entry: &Map<String, Value>) -> Tokens {
    entry.get("tokens").and_then(|t| serde_json::from_value(t.clone()).ok()).unwrap_or_default()
}

/// Set one design token, or give it back to the kit (`value` none).
pub fn set_token(ctx: &Ctx, mode: &str, name: &str, value: Option<&str>) -> Result<Edit, Failure> {
    if !MODES.contains(&mode) {
        return usage(format!("`{mode}` is not a mode; tokens are set for theme, light or dark."));
    }
    let name = name.trim_start_matches("--");
    if !ui::name_ok(name) {
        return usage(format!("`{name}` cannot be a token name: lowercase letters, digits and dashes, such as `primary` or `chart-1`."));
    }
    if let Some(problem) = value.and_then(ui::value_problem) {
        return usage(format!("{name}: {problem}."));
    }
    let path = entry_file(ctx)?;
    let mut said = String::new();
    let file = rewrite(ctx, &path, "ui", None, |entry| {
        let mut tokens = tokens_of(entry);
        if let Some(set) = tokens.mode_mut(mode) {
            match value {
                Some(v) => {
                    set.insert(name.to_string(), v.trim().to_string());
                }
                None => {
                    set.remove(name);
                }
            }
        }
        let tokens = tokens.trimmed();
        said = match (value, tokens.mode(mode).and_then(|m| m.get(name))) {
            (Some(_), None) => format!("{mode} token {name}, which is now the kit's own"),
            (Some(v), Some(_)) => format!("{mode} token {name}: {v}"),
            (None, _) => format!("{mode} token {name}, back to the kit's"),
        };
        put_tokens(entry, &tokens);
    })?;
    Ok(Edit { files: vec![file], summary: said, ..Edit::default() })
}

/// Bring in a theme made for shadcn: a registry item, or its `cssVars`.
/// It takes the place of the tokens there are, unless `merge`.
pub fn import_theme(ctx: &Ctx, theme: &Value, merge: bool) -> Result<Edit, Failure> {
    let incoming = ui::read_theme(theme).map_err(Failure::Usage)?;
    let path = entry_file(ctx)?;
    let count: usize = MODES.iter().filter_map(|m| incoming.mode(m)).map(|m| m.len()).sum();
    let file = rewrite(ctx, &path, "ui", None, |entry| {
        let mut tokens = if merge { tokens_of(entry) } else { Tokens::default() };
        for mode in MODES {
            if let (Some(to), Some(from)) = (tokens.mode_mut(mode), incoming.mode(mode)) {
                to.extend(from.iter().map(|(k, v)| (k.clone(), v.clone())));
            }
        }
        put_tokens(entry, &tokens.trimmed());
    })?;
    let name = theme.get("name").and_then(Value::as_str).map(|n| format!(" `{n}`")).unwrap_or_default();
    Ok(Edit {
        files: vec![file],
        summary: format!("the theme{name}: {count} {} from the kit", if count == 1 { "token that differs" } else { "tokens that differ" }),
        ..Edit::default()
    })
}

/// The icon a model has in the sidebar, or the default one (`icon` none).
pub fn set_icon(ctx: &Ctx, model: &str, icon: Option<&str>) -> Result<Edit, Failure> {
    if ctx.source.model(model).is_none() {
        return usage(format!("There is no model `{model}`."));
    }
    let path = entry_file(ctx)?;
    let file = rewrite(ctx, &path, "ui", None, |entry| {
        let icons = entry.entry("icons").or_insert_with(|| json!({}));
        if let Value::Object(icons) = icons {
            match icon {
                Some(icon) => drop(icons.insert(model.to_string(), json!(icon))),
                None => drop(icons.shift_remove(model)),
            }
            if icons.is_empty() {
                entry.shift_remove("icons");
            }
        }
    })?;
    let summary = match icon {
        Some(icon) => format!("the icon of {model}: {icon}"),
        None => format!("the icon of {model}, back to the default"),
    };
    Ok(Edit { files: vec![file], summary, ..Edit::default() })
}
