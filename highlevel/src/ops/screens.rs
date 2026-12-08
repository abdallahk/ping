//! Operations on the screens: turning them on and off, and their design tokens.

use super::{capitalised, create, rewrite, unknown, usage, Ctx, Edit, Failure};
use crate::icons::{Named, Names, Slot};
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
            // The app's own name beside the kit's mark, as the sidebar heads its
            // pages, in place of `APP_NAME`, which a new app has as `Laravel`.
            if let Some(name) = ctx.source.app.as_ref().map(|app| app.name.trim()).filter(|n| !n.is_empty()) {
                entry.insert("brand".into(), json!({ "name": crate::names::words(name) }));
            }
            create(ctx, file(), Value::Object(entry))?
        }
    };
    // The pages are drawn into a starter kit, with its components: said now, before
    // `apply` writes them, when either is not here, as `doctor` says it.
    let lang = ctx.source.app.as_ref().and_then(|app| app.targets.first()).map_or("php", String::as_str);
    let notes: Vec<String> = crate::doctor::pages_wait(&ctx.project.root, lang).into_iter().collect();
    Ok(Edit { files: vec![file], summary: "the pages".into(), notes, ..Edit::default() })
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

/// The icon of a slot (`Order`, `Order.pay`, `Order.status=paid`,
/// `domain:Sales`, `notification:OrderPaid`), or its default (`icon` none).
pub fn set_icon(ctx: &Ctx, key: &str, icon: Option<&str>) -> Result<Edit, Failure> {
    let path = entry_file(ctx)?;
    let slot = Slot::parse(key).map_err(|why| Failure::Usage(format!("{}. Nothing was changed.", capitalised(&why))))?;
    let named = Named::of(ctx.source);
    if let Err(miss) = named.check(&slot) {
        return usage(format!("{} Nothing was changed.", miss.sentence()));
    }
    let names = Names::of(ctx.source);
    if let Some(refusal) = icon.and_then(|icon| names.refusal(icon)) {
        return usage(refusal);
    }
    let key = slot.key();
    let mut set = ctx.source.ui.as_ref().map(|u| u.icons.clone()).unwrap_or_default();
    match icon {
        Some(icon) => drop(set.insert(key.clone(), icon.to_string())),
        None => drop(set.remove(&key)),
    }
    let file = rewrite(ctx, &path, "ui", None, |entry| {
        let icons = entry.entry("icons").or_insert_with(|| json!({}));
        if let Value::Object(icons) = icons {
            match icon {
                Some(icon) => drop(icons.insert(key.clone(), json!(icon))),
                None => drop(icons.shift_remove(&key)),
            }
            if icons.is_empty() {
                entry.shift_remove("icons");
            }
        }
    })?;
    let resolved = crate::icons::resolve(&named, &set, &names);
    let now = |slot: &Slot| resolved.iter().find(|(s, _)| s == slot).and_then(|(_, icon)| icon.clone());
    let summary = match (icon, now(&slot)) {
        (Some(icon), _) => format!("the icon of {key}: {icon}"),
        (None, Some(default)) => format!("the icon of {key}, back to the default: {}", default.name),
        (None, None) => format!("the icon of {key}, back to none"),
    };
    // The values of an enum have their defaults all together, or none of them.
    let mut notes = Vec::new();
    if let Slot::Value(model, field, _) = &slot {
        // The values that have no icon, set or from their names, hold the others' defaults back.
        let has = |icon: &str| names.lucide(icon);
        let bare: Vec<String> = resolved
            .iter()
            .filter_map(|(s, icon)| match s {
                Slot::Value(m, f, v) if m == model && f == field && icon.is_none() && crate::icons::from_words(v, false, &has).is_none() => Some(format!("`{}`", s.key())),
                _ => None,
            })
            .collect();
        if !bare.is_empty() && set.keys().any(|k| k.starts_with(&format!("{model}.{field}="))) {
            let (it, has_none) = if bare.len() == 1 { ("it", "has no icon") } else { ("each", "have no icons") };
            notes.push(format!(
                "{} {has_none}, set or from {}, so the values of {model}.{field} show only the icons set for them. Give {it} one with `highlevel ui icon <slot> <Icon>`.",
                super::and_list(&bare),
                if bare.len() == 1 { "its name" } else { "their names" }
            ));
        }
    }
    Ok(Edit { files: vec![file], summary, notes, ..Edit::default() })
}

/// One of the app's own icons, brought in from an SVG as
/// `highlevel/icons/<name>.svg`: it takes the place of one of that name.
pub fn add_own_icon(ctx: &Ctx, name: &str, bytes: &[u8]) -> Result<Edit, Failure> {
    entry_file(ctx)?;
    let names = Names::of(ctx.source);
    let app = ctx.source.app.as_ref().map(|a| a.name.clone()).unwrap_or_default();
    if let Some(problem) = crate::icons::own_name_problem(name, &names, &app) {
        return usage(format!("{}. Nothing was changed.", capitalised(&problem)));
    }
    let svg = crate::icons::import_own(name, bytes).map_err(|e| Failure::Usage(format!("The SVG cannot be an icon: {e}. Nothing was changed.")))?;
    let path = crate::icons::own_path(name);
    let again = if names.own(name) { ", in place of the one there was" } else { "" };
    Ok(Edit { other: vec![(path, svg)], summary: format!("the icon {name}{again}"), ..Edit::default() })
}

/// Take one of the app's own icons out, unless something is drawn with it.
pub fn remove_own_icon(ctx: &Ctx, name: &str) -> Result<Edit, Failure> {
    entry_file(ctx)?;
    if !ctx.source.assets.own.contains_key(name) {
        let near = crate::check::suggest(name, ctx.source.assets.own.keys().map(String::as_str)).map(|s| format!(" {}", capitalised(&s))).unwrap_or_default();
        return usage(format!("There is no icon of your own named `{name}` in {}/.{near} Nothing was changed.", crate::icons::DIR));
    }
    let users = own_icon_users(ctx, name);
    if !users.is_empty() {
        return usage(format!(
            "The icon {name} is still drawn: {}. Give them other icons first, then remove it. Nothing was changed.",
            super::and_list(&users)
        ));
    }
    let path = crate::icons::own_path(name);
    Ok(Edit { delete: vec![path], summary: format!("the icon {name}"), ..Edit::default() })
}

/// Where an icon is named: the slots set to it, pages, blocks and the brand.
fn own_icon_users(ctx: &Ctx, name: &str) -> Vec<String> {
    let mut users = Vec::new();
    if let Some(ui) = &ctx.source.ui {
        users.extend(ui.icons.iter().filter(|(_, icon)| *icon == name).map(|(key, _)| format!("`{key}`")));
        if ui.brand.icon.as_deref() == Some(name) {
            users.push("the brand's mark".into());
        }
    }
    for page in &ctx.source.pages {
        let label = page.name.clone().or_else(|| Some(format!("{}.{}", page.resource.clone()?, page.view.clone()?))).unwrap_or_default();
        if page.icon.as_deref() == Some(name) {
            users.push(format!("the page {label}"));
        }
        let mut blocks = 0;
        let mut stack: Vec<&Value> = page.blocks.iter().collect();
        while let Some(b) = stack.pop() {
            if b.get("icon").and_then(Value::as_str) == Some(name) {
                blocks += 1;
            }
            stack.extend(b.get("blocks").and_then(Value::as_array).into_iter().flatten());
            for tab in b.get("tabs").and_then(Value::as_array).into_iter().flatten() {
                stack.extend(tab.get("blocks").and_then(Value::as_array).into_iter().flatten());
            }
        }
        if blocks > 0 {
            users.push(format!("{} on the page {label}", if blocks == 1 { "a block".to_string() } else { format!("{blocks} blocks") }));
        }
    }
    users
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
    /// What moves to the foot of the sidebar: `Order`, `Overview`, `domain:Sales`.
    pub bottom: Vec<&'a str>,
    /// What moves back to its top.
    pub top: Vec<&'a str>,
}

/// The navigation in words: `a header across the top, a menu for each domain`.
pub fn nav_words(nav: &ui::Nav) -> String {
    if nav.layout == "header" {
        let groups = if nav.groups { "a menu for each domain" } else { "a link for each page" };
        return format!("a header across the top, {groups}{}", at_foot(nav));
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
    format!("a sidebar, {look}, that {closed}, {groups}{}", at_foot(nav))
}

/// What sits at the foot of the sidebar, or last in the header, in words.
fn at_foot(nav: &ui::Nav) -> String {
    if nav.bottom.is_empty() {
        return String::new();
    }
    let keys: Vec<String> = nav.bottom.iter().map(|k| format!("`{k}`")).collect();
    let place = if nav.layout == "header" { "last" } else { "at the foot" };
    format!("; {place}: {}", keys.join(", "))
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
    let switch = if look.toggle { "with a light/dark button in the top bar" } else { "chosen in Settings" };
    format!("light and dark, starting {start}, {switch}")
}

/// How the app is navigated: a sidebar or a header, how it sits, and what
/// is at the foot of the sidebar.
pub fn set_nav(ctx: &Ctx, args: &NavArgs) -> Result<Edit, Failure> {
    one_of("layout", args.layout, &ui::LAYOUTS)?;
    one_of("sidebar variant", args.variant, &ui::VARIANTS)?;
    one_of("collapsible", args.collapsible, &ui::COLLAPSIBLE)?;
    let path = entry_file(ctx)?;
    let listed = ui::NavNames::of(&ctx.source);
    for key in args.bottom.iter().chain(&args.top) {
        if let Err((what, name, options)) = listed.check(key) {
            return Err(unknown(format!("`{name}` names no {what}."), &name, options.iter().map(String::as_str)));
        }
    }
    let current: ui::Nav = ctx.source.ui.as_ref().map(|u| u.nav.clone()).unwrap_or_default();
    let mut notes = Vec::new();
    for key in &args.top {
        // A page that went down with its domain comes up with it.
        let domain = listed.domain_of(key).map(|d| format!("domain:{d}"));
        if let Some(domain) = domain.filter(|d| current.bottom.contains(d) && !args.top.contains(&d.as_str())) {
            return usage(format!("`{key}` is at the foot with the rest of its domain: move them all with `--top {domain}`."));
        }
    }
    let mut said = String::new();
    let file = rewrite(ctx, &path, "ui", None, |entry| {
        let mut nav: ui::Nav = settings_of(entry, "nav");
        for key in &args.bottom {
            if let Some(domain) = key.strip_prefix("domain:") {
                // Its pages named one by one go down in it.
                nav.bottom.retain(|k| listed.domain_of(k).as_deref() != Some(domain));
            } else if let Some(d) = listed.domain_of(key).filter(|d| nav.bottom.contains(&format!("domain:{d}"))) {
                notes.push(format!("`{key}` is at the foot already, with the rest of `domain:{d}`."));
                continue;
            }
            if nav.bottom.iter().any(|k| k == key) {
                notes.push(format!("`{key}` is at the foot already."));
            } else {
                nav.bottom.push(key.to_string());
            }
        }
        for key in &args.top {
            let before = nav.bottom.len();
            // A domain comes up with its pages, named one by one or not.
            let domain = key.strip_prefix("domain:");
            nav.bottom.retain(|k| k != key && (domain.is_none() || listed.domain_of(k).as_deref() != domain));
            if nav.bottom.len() == before {
                notes.push(format!("`{key}` is at the top already."));
            }
        }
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
            said.push_str(&format!("; kept for the sidebar layout: {words}"));
        }
        put_settings(entry, "nav", nav.written());
    })?;
    Ok(Edit { files: vec![file], summary: said, notes, ..Edit::default() })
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

/// What changes in the brand; what is left out stays as it is.
#[derive(Default)]
pub struct BrandArgs {
    /// The name beside the mark: a name, `""` for the mark alone, or `None`
    /// inside for the app's own (`APP_NAME`).
    pub name: Option<Option<String>>,
    pub letters: Option<String>,
    pub icon: Option<String>,
    /// An image as its file holds it: SVG, PNG, JPEG, WebP or GIF.
    pub image: Option<Vec<u8>>,
    /// The image for dark mode, or `None` inside to drop it.
    pub image_dark: Option<Option<Vec<u8>>>,
    /// The kit's own mark again.
    pub kit_mark: bool,
    pub tile: Option<bool>,
    pub favicon: Option<bool>,
    /// Everything back to the kit's.
    pub reset: bool,
}

impl BrandArgs {
    pub fn is_empty(&self) -> bool {
        self.name.is_none()
            && self.letters.is_none()
            && self.icon.is_none()
            && self.image.is_none()
            && self.image_dark.is_none()
            && !self.kit_mark
            && self.tile.is_none()
            && self.favicon.is_none()
            && !self.reset
    }
}

/// Where the brand's images are kept, by the mode they are for.
pub const BRAND_IMAGE: &str = "mark.svg";
pub const BRAND_IMAGE_DARK: &str = "mark-dark.svg";

/// The brand in words: `the letters “S” on a tile, beside the app's name; the
/// browser's icon drawn from it`.
pub fn brand_words(brand: &ui::Brand) -> String {
    let mark = brand.mark();
    let mut out = match &mark {
        ui::Mark::Kit => "the kit's mark".to_string(),
        ui::Mark::Letters(l) => format!("the letters “{l}”"),
        ui::Mark::Icon(i) => format!("the icon {i}"),
        ui::Mark::Image { light, dark: None } => format!("the image {light}"),
        ui::Mark::Image { light, dark: Some(dark) } => format!("the image {light} ({dark} in dark mode)"),
    };
    out.push_str(if brand.tile { " on a tile" } else { " without a tile" });
    out.push_str(&match brand.name.as_deref() {
        None => ", beside the app's name".to_string(),
        Some("") => ", without a name".to_string(),
        Some(name) => format!(", beside “{name}”"),
    });
    if mark != ui::Mark::Kit {
        out.push_str(if brand.favicon { "; the browser's icon drawn from it" } else { "; the kit's browser icon" });
    }
    out
}

/// The app's brand: the mark, the name beside it, the tile and the browser's
/// icon. A mark replaces the one there was; an image is brought into
/// `highlevel/brand/` as SVG.
pub fn set_brand(ctx: &Ctx, args: &BrandArgs) -> Result<Edit, Failure> {
    let path = entry_file(ctx)?;
    let marks = [args.letters.is_some(), args.icon.is_some(), args.image.is_some(), args.kit_mark].iter().filter(|m| **m).count();
    if marks > 1 {
        return usage("One mark at a time: letters, an icon, an image, or the kit's own.");
    }
    let current = if args.reset { ui::Brand::default() } else { ctx.source.ui.as_ref().map(|u| u.brand.clone()).unwrap_or_default() };
    let letters = args.letters.as_deref().map(str::trim);
    if let Some(l) = letters {
        if l.is_empty() || l.chars().count() > 2 || l.chars().any(char::is_whitespace) {
            return usage(format!("`{l}` cannot be a mark: one or two letters, without spaces, such as `S` or `Hl`."));
        }
    }
    if let Some(icon) = &args.icon {
        // lucide's, as the app's lucide-react has them once it is installed, or the app's own.
        if let Some(refusal) = crate::icons::Names::of(ctx.source).refusal(icon) {
            return usage(refusal);
        }
    }
    if let Some(name) = args.name.as_ref().and_then(Option::as_deref) {
        if name.chars().count() > 60 || name.chars().any(char::is_control) {
            return usage("The name is longer than 60 characters, or holds a line break.");
        }
    }
    let has_image = args.image.is_some() || (current.image.is_some() && marks == 0);
    if matches!(args.image_dark, Some(Some(_))) && !has_image {
        return usage("A dark image goes with a light one: bring that in with --image as well.");
    }
    let mut other = Vec::new();
    let mut bring = |bytes: &[u8], name: &str, which: &str| -> Result<String, Failure> {
        let svg = crate::brand::import(bytes).map_err(|e| Failure::Usage(format!("The {which}image cannot be the brand's: {e}.")))?;
        other.push((format!("{}/{name}", crate::brand::DIR), svg));
        Ok(name.to_string())
    };
    let image = args.image.as_deref().map(|b| bring(b, BRAND_IMAGE, "")).transpose()?;
    let image_dark = match &args.image_dark {
        Some(Some(b)) => Some(Some(bring(b, BRAND_IMAGE_DARK, "dark ")?)),
        Some(None) => Some(None),
        None => None,
    };
    let mut said = String::new();
    let file = rewrite(ctx, &path, "ui", None, |entry| {
        let mut brand: ui::Brand = if args.reset { ui::Brand::default() } else { settings_of(entry, "brand") };
        let mark = |brand: &mut ui::Brand| {
            brand.letters = None;
            brand.icon = None;
            brand.image = None;
            brand.image_dark = None;
        };
        if let Some(l) = letters {
            mark(&mut brand);
            brand.letters = Some(l.to_string());
        }
        if let Some(i) = &args.icon {
            mark(&mut brand);
            brand.icon = Some(i.clone());
        }
        if let Some(i) = &image {
            mark(&mut brand);
            brand.image = Some(i.clone());
        }
        if args.kit_mark {
            mark(&mut brand);
        }
        if let Some(d) = &image_dark {
            brand.image_dark = d.clone();
        }
        if let Some(n) = &args.name {
            brand.name = n.clone();
        }
        if let Some(t) = args.tile {
            brand.tile = t;
        }
        if let Some(f) = args.favicon {
            brand.favicon = f;
        }
        said = format!("the brand: {}", brand_words(&brand));
        put_settings(entry, "brand", brand.written());
    })?;
    Ok(Edit { files: vec![file], other, summary: said, ..Edit::default() })
}

/// What changes in the shape; what is left out stays as it is.
#[derive(Default)]
pub struct ShapeArgs<'a> {
    /// The corners: a length in rem or px.
    pub radius: Option<&'a str>,
    /// Spacing as a share of the kit's: `compact`, `default`, `comfortable`,
    /// or a number from 0.75 to 1.25.
    pub density: Option<&'a str>,
    /// One of the shadow presets.
    pub shadows: Option<&'a str>,
}

impl ShapeArgs<'_> {
    pub fn is_empty(&self) -> bool {
        self.radius.is_none() && self.density.is_none() && self.shadows.is_none()
    }
}

/// The densities that have names, as shares of the kit's spacing.
pub const DENSITIES: [(&str, f64); 3] = [("compact", 0.9), ("default", 1.0), ("comfortable", 1.1)];

/// A density as a share of the kit's spacing.
fn density_of(text: &str) -> Result<f64, Failure> {
    let ratio = match DENSITIES.iter().find(|(name, _)| *name == text) {
        Some((_, r)) => *r,
        None => text.trim_end_matches('%').parse::<f64>().map(|v| if text.ends_with('%') { v / 100.0 } else { v }).map_err(|_| {
            Failure::Usage(format!("`{text}` is not a density: compact, default, comfortable, or a share of the kit's spacing from 0.75 to 1.25."))
        })?,
    };
    if !(0.75..=1.25).contains(&ratio) {
        return usage(format!("A density of {ratio} is too far from the kit's: from 0.75 to 1.25."));
    }
    Ok(ratio)
}

/// A corner's radius in rem, from rem or px.
fn radius_of(text: &str) -> Result<String, Failure> {
    let text = text.trim();
    let rem = if let Some(v) = text.strip_suffix("rem") {
        v.trim().parse::<f64>().ok()
    } else if let Some(v) = text.strip_suffix("px") {
        v.trim().parse::<f64>().ok().map(|px| px / 16.0)
    } else {
        text.parse::<f64>().ok().filter(|v| *v == 0.0)
    };
    match rem {
        Some(r) if (0.0..=2.0).contains(&r) => Ok(format!("{}rem", trim_number(r))),
        Some(_) => usage("Corners of more than 2rem (32px) are not corners any more."),
        None => usage(format!("`{text}` is not a radius: a length such as 0.5rem or 8px.")),
    }
}

fn trim_number(v: f64) -> String {
    let s = format!("{:.4}", v);
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// The shape in words: `corners of 0.5rem, the kit's spacing, flat shadows`.
pub fn shape_words(tokens: &Tokens) -> String {
    let radius = ui::token(tokens, "light", "radius").unwrap_or_default();
    let kit = ui::default_of("light", "radius").unwrap_or_default();
    let corners = if radius == kit { format!("the kit's corners ({kit})") } else { format!("corners of {radius}") };
    let spacing = match ui::density(tokens) {
        Some(d) if (d - 1.0).abs() < 1e-9 => "the kit's spacing".to_string(),
        Some(d) => match DENSITIES.iter().find(|(_, r)| (r - d).abs() < 1e-9) {
            Some((name, _)) => format!("{name} spacing ({}%)", trim_number(d * 100.0)),
            None => format!("spacing at {}% of the kit's", trim_number(d * 100.0)),
        },
        None => format!("spacing of {}", ui::token(tokens, "theme", "spacing").unwrap_or_default()),
    };
    let shadows = match ui::shadow_preset(tokens) {
        Some("kit") => "the kit's shadows".to_string(),
        Some(name) => format!("{name} shadows"),
        None => "shadows of their own".to_string(),
    };
    format!("{corners}, {spacing}, {shadows}")
}

/// The shape of the pages: how round the corners are, how close things
/// sit, and how the shadows fall. All of it is design tokens.
pub fn set_shape(ctx: &Ctx, args: &ShapeArgs) -> Result<Edit, Failure> {
    let radius = args.radius.map(radius_of).transpose()?;
    let density = args.density.map(density_of).transpose()?;
    let preset = match args.shadows {
        Some(name) => Some(ui::SHADOW_PRESETS.iter().find(|p| p.name == name).ok_or_else(|| {
            let names: Vec<&str> = ui::SHADOW_PRESETS.iter().map(|p| p.name).collect();
            Failure::Usage(format!("`{name}` is not a set of shadows: {}.", names.join(", ")))
        })?),
        None => None,
    };
    let path = entry_file(ctx)?;
    let mut said = String::new();
    let file = rewrite(ctx, &path, "ui", None, |entry| {
        let mut tokens = tokens_of(entry);
        if let Some(r) = &radius {
            tokens.light.insert("radius".into(), r.clone());
            tokens.dark.remove("radius");
        }
        if let Some(d) = density {
            tokens.theme.insert("spacing".into(), format!("{}rem", trim_number(0.25 * d)));
        }
        if let Some(p) = preset {
            for (i, step) in ui::SHADOWS.iter().enumerate() {
                let name = format!("shadow-{step}");
                for mode in MODES {
                    if let Some(set) = tokens.mode_mut(mode) {
                        set.remove(&name);
                    }
                }
                if !p.light[i].is_empty() {
                    tokens.light.insert(name.clone(), p.light[i].into());
                }
                if let Some(dark) = p.dark {
                    tokens.dark.insert(name, dark[i].into());
                }
            }
        }
        let tokens = tokens.trimmed();
        said = format!("the shape: {}", shape_words(&tokens));
        put_tokens(entry, &tokens);
    })?;
    Ok(Edit { files: vec![file], summary: said, ..Edit::default() })
}
