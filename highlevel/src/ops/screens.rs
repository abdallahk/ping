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
    entry_file(ctx)?;
    // The pages go with what they are drawn on.
    let mut docs = super::Docs::load(ctx)?;
    docs.remove(|e| matches!(e.get("kind").and_then(Value::as_str), Some("ui" | "page")));
    let pages = docs.removed.iter().filter(|r| r.starts_with("page ")).count();
    let summary = match pages {
        0 => "the pages, and their design tokens".to_string(),
        n => format!("the pages, their design tokens, and {n} page {}", if n == 1 { "entry" } else { "entries" }),
    };
    Ok(docs.finish(ctx, summary))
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

/// Put a group of settings back in the entry, after `prefix`, or leave it out
/// when every setting is the default.
fn put_settings(entry: &mut Map<String, Value>, key: &str, written: Map<String, Value>) {
    if written.is_empty() {
        entry.shift_remove(key);
        return;
    }
    let value = Value::Object(written);
    if let Some(at) = entry.keys().position(|k| k == key) {
        entry.shift_remove(key);
        entry.shift_insert(at, key.into(), value);
    } else {
        // Before the tokens and the icons, which are longer.
        let at = entry.keys().position(|k| k == "tokens" || k == "icons").unwrap_or(entry.len());
        entry.shift_insert(at, key.into(), value);
    }
}

fn settings_of<T: serde::de::DeserializeOwned + Default>(entry: &Map<String, Value>, key: &str) -> T {
    entry.get(key).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default()
}

fn one_of(what: &str, value: Option<&str>, options: &[&str]) -> Result<(), Failure> {
    match value {
        Some(v) if !options.contains(&v) => usage(format!("`{v}` is not a {what}: {}.", options.join(", "))),
        _ => Ok(()),
    }
}

/// What changes in the navigation; what is left out stays as it is.
#[derive(Default)]
pub struct NavArgs<'a> {
    pub layout: Option<&'a str>,
    pub variant: Option<&'a str>,
    pub collapsible: Option<&'a str>,
    pub groups: Option<bool>,
}

/// The navigation in words: `a header across the top, a menu for each domain`.
pub fn nav_words(nav: &ui::Nav) -> String {
    if nav.layout == "header" {
        let groups = if nav.groups { "a menu for each domain" } else { "a link for each page" };
        return format!("a header across the top, {groups}");
    }
    let look = match nav.variant.as_str() {
        "floating" => "floating",
        "sidebar" => "edge to edge",
        _ => "inset",
    };
    let closed = match nav.collapsible.as_str() {
        "offcanvas" => "slides away when closed",
        "none" => "always open",
        _ => "closes to its icons",
    };
    let groups = if nav.groups { "a heading for each domain" } else { "the pages in one list" };
    format!("a sidebar, {look}, that {closed}, {groups}")
}

/// Light and dark in words.
pub fn appearance_words(look: &ui::Appearance) -> String {
    if !look.dark {
        return "light only".into();
    }
    let start = match look.default.as_str() {
        "light" => "light",
        "dark" => "dark",
        _ => "as the visitor's system is",
    };
    let switch = if look.toggle { "with a switch in the navigation" } else { "chosen in Settings" };
    format!("light and dark, starting {start}, {switch}")
}

/// How the app is navigated: a sidebar or a header, and how it sits.
pub fn set_nav(ctx: &Ctx, args: &NavArgs) -> Result<Edit, Failure> {
    one_of("layout", args.layout, &ui::LAYOUTS)?;
    one_of("sidebar variant", args.variant, &ui::VARIANTS)?;
    one_of("collapsible", args.collapsible, &ui::COLLAPSIBLE)?;
    let path = entry_file(ctx)?;
    let mut said = String::new();
    let file = rewrite(ctx, &path, "ui", None, |entry| {
        let mut nav: ui::Nav = settings_of(entry, "nav");
        if let Some(v) = args.layout {
            nav.layout = v.into();
        }
        if let Some(v) = args.variant {
            nav.variant = v.into();
        }
        if let Some(v) = args.collapsible {
            nav.collapsible = v.into();
        }
        if let Some(v) = args.groups {
            nav.groups = v;
        }
        said = format!("the navigation: {}", nav_words(&nav));
        // The sidebar's look holds for when it is drawn again.
        if nav.layout == "header" && (args.variant.is_some() || args.collapsible.is_some()) {
            let sidebar = ui::Nav { layout: "sidebar".into(), ..nav.clone() };
            let words = nav_words(&sidebar);
            let words = words.split(", ").skip(1).take(2).collect::<Vec<_>>().join(", ");
            said.push_str(&format!("; in the sidebar layout, a sidebar {words}"));
        }
        put_settings(entry, "nav", nav.written());
    })?;
    Ok(Edit { files: vec![file], summary: said, ..Edit::default() })
}

/// What changes in light and dark; what is left out stays as it is.
#[derive(Default)]
pub struct AppearanceArgs<'a> {
    pub default: Option<&'a str>,
    pub dark: Option<bool>,
    pub toggle: Option<bool>,
}

/// Light and dark: whether the app has a dark mode, the switch, and what a
/// first visit gets.
pub fn set_appearance(ctx: &Ctx, args: &AppearanceArgs) -> Result<Edit, Failure> {
    one_of("mode to start in", args.default, &ui::APPEARANCES)?;
    let path = entry_file(ctx)?;
    let current: ui::Appearance = ctx.source.ui.as_ref().map(|u| u.appearance.clone()).unwrap_or_default();
    let dark = args.dark.unwrap_or(current.dark);
    if !dark && args.default == Some("dark") {
        let how = if args.dark == Some(false) { "leave out --no-dark" } else { "turn it on with --dark" };
        return usage(format!("The app cannot start dark without a dark mode: {how}, or start it light."));
    }
    let mut said = String::new();
    let file = rewrite(ctx, &path, "ui", None, |entry| {
        let mut look: ui::Appearance = settings_of(entry, "appearance");
        if let Some(v) = args.default {
            look.default = v.into();
        }
        if let Some(v) = args.toggle {
            look.toggle = v;
        }
        look.dark = dark;
        // Without a dark mode the app is light: a dark start goes with it.
        if !look.dark && look.default == "dark" {
            look.default = "system".into();
        }
        said = format!("light and dark: {}", appearance_words(&look));
        put_settings(entry, "appearance", look.written());
    })?;
    Ok(Edit { files: vec![file], summary: said, ..Edit::default() })
}
