//! The screens and the design tokens they are drawn with.
//!
//! An app's own pages are generated on top of a shadcn Laravel starter kit
//! (github.com/shadcn/laravel-starter-kits): its layout, its components and
//! its sign-in stay as the kit has them, and Highlevel adds a page for every
//! table and form its API serves.
//!
//! The look is a layer of design tokens over the kit's own. They are kept in
//! the shape shadcn's registry gives a theme (`cssVars`: `theme`, `light`,
//! `dark`), so a theme made for shadcn can be brought in as it is, and the
//! app's own can be taken to any other shadcn project.

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

/// The kits pages can be generated for.
pub const KITS: [&str; 1] = ["react"];
/// Kits the starter kits repository has that Highlevel does not draw for yet.
pub const PLANNED_KITS: [&str; 2] = ["vue", "svelte"];
/// Where a token applies: `theme` in both modes and to Tailwind's `@theme`,
/// `light` in both unless `dark` says otherwise, `dark` in dark mode only.
pub const MODES: [&str; 3] = ["theme", "light", "dark"];

/// How the app is navigated, as the kit lays it out: a sidebar down the side
/// (vertical), or a bar across the top (horizontal).
pub const LAYOUTS: [&str; 2] = ["sidebar", "header"];
/// How the sidebar sits beside the page, as shadcn's `Sidebar` names it.
pub const VARIANTS: [&str; 3] = ["inset", "sidebar", "floating"];
/// What the sidebar does when it is closed, as shadcn's `Sidebar` names it:
/// shrinks to its icons, slides away, or stays open.
pub const COLLAPSIBLE: [&str; 3] = ["icon", "offcanvas", "none"];
/// What a visitor sees before choosing: their system's choice, light or dark.
pub const APPEARANCES: [&str; 3] = ["system", "light", "dark"];

fn sidebar() -> String {
    "sidebar".into()
}
fn inset() -> String {
    "inset".into()
}
fn icon() -> String {
    "icon".into()
}
fn system() -> String {
    "system".into()
}
fn yes() -> bool {
    true
}

/// The app's navigation: where it is, and how the pages are gathered in it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Nav {
    /// `sidebar` (vertical) or `header` (horizontal).
    #[serde(default = "sidebar")]
    pub layout: String,
    /// `inset`, `sidebar` or `floating`.
    #[serde(default = "inset")]
    pub variant: String,
    /// `icon`, `offcanvas` or `none`.
    #[serde(default = "icon")]
    pub collapsible: String,
    /// A heading for each domain in the sidebar and a menu for each in the
    /// header; without them, every page is a link of its own.
    #[serde(default = "yes")]
    pub groups: bool,
    /// What sits at the foot of the sidebar rather than at its top, in this
    /// order: a domain's pages (`domain:Analytics`), a model's (`Order`) or a
    /// page of the app's own (`Overview`). In the header they come last.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bottom: Vec<String>,
}

impl Default for Nav {
    fn default() -> Self {
        Nav { layout: sidebar(), variant: inset(), collapsible: icon(), groups: true, bottom: Vec::new() }
    }
}

impl Nav {
    pub fn is_default(&self) -> bool {
        *self == Nav::default()
    }

    /// The keys that differ from the kit's own, as the entry keeps them.
    pub fn written(&self) -> Map<String, Value> {
        let d = Nav::default();
        let mut out = Map::new();
        if self.layout != d.layout {
            out.insert("layout".into(), json!(self.layout));
        }
        if self.variant != d.variant {
            out.insert("variant".into(), json!(self.variant));
        }
        if self.collapsible != d.collapsible {
            out.insert("collapsible".into(), json!(self.collapsible));
        }
        if self.groups != d.groups {
            out.insert("groups".into(), json!(self.groups));
        }
        if !self.bottom.is_empty() {
            out.insert("bottom".into(), json!(self.bottom));
        }
        out
    }
}

/// What the navigation lists, as `nav.bottom` names it: each model whose
/// list is there and each page of the app's own there, with its domain.
#[derive(Debug, Default)]
pub struct NavNames {
    pub models: Vec<(String, Option<String>)>,
    pub pages: Vec<(String, Option<String>)>,
}

impl NavNames {
    /// What the app's entries put in the navigation.
    pub fn of(source: &crate::source::Source) -> NavNames {
        let Some(ui) = &source.ui else { return NavNames::default() };
        let api = ui.decl.api.clone().or_else(|| source.app.as_ref().and_then(|a| a.apis.first().map(|api| api.version.clone())));
        let models = source
            .controllers
            .iter()
            .map(|c| &c.decl)
            .filter(|c| Some(&c.api) == api.as_ref() && c.operations.iter().any(|o| o == "list"))
            .map(|c| (c.entity.clone(), c.domain.clone()))
            .collect();
        let pages = source
            .pages
            .iter()
            .filter(|p| p.decl.resource.is_none() && p.decl.nav != Some(false))
            .filter_map(|p| Some((p.decl.name.clone()?, p.decl.domain.clone())))
            .collect();
        NavNames { models, pages }
    }

    /// The same, from the entries as JSON, while an edit is changing them.
    pub fn of_entries(entries: &[Map<String, Value>]) -> NavNames {
        let text = |e: &Map<String, Value>, key: &str| e.get(key).and_then(Value::as_str).map(String::from);
        let kind = |e: &Map<String, Value>| text(e, "kind").unwrap_or_default();
        let Some(ui) = entries.iter().find(|e| kind(e) == "ui") else { return NavNames::default() };
        let api = text(ui, "api").or_else(|| {
            let app = entries.iter().find(|e| kind(e) == "app")?;
            app.get("apis")?.as_array()?.first()?.get("version")?.as_str().map(String::from)
        });
        let lists = |e: &Map<String, Value>| e.get("operations").and_then(Value::as_array).is_some_and(|ops| ops.iter().any(|o| o == "list"));
        let models = entries
            .iter()
            .filter(|e| kind(e) == "controller" && text(e, "api") == api && lists(e))
            .filter_map(|e| Some((text(e, "model")?, text(e, "domain"))))
            .collect();
        let pages = entries
            .iter()
            .filter(|e| kind(e) == "page" && e.get("resource").is_none_or(Value::is_null) && e.get("nav") != Some(&Value::Bool(false)))
            .filter_map(|e| Some((text(e, "name")?, text(e, "domain"))))
            .collect();
        NavNames { models, pages }
    }

    fn all(&self) -> impl Iterator<Item = &(String, Option<String>)> {
        self.models.iter().chain(&self.pages)
    }

    /// The domains whose pages are in the navigation.
    pub fn domains(&self) -> Vec<String> {
        let mut out: Vec<String> = self.all().filter_map(|(_, d)| d.clone()).collect();
        out.sort();
        out.dedup();
        out
    }

    /// The domain of the model or page a key names.
    pub fn domain_of(&self, key: &str) -> Option<String> {
        self.all().find(|(n, _)| n == key).and_then(|(_, d)| d.clone())
    }

    /// Whether a key of `nav.bottom` names something in the navigation; if
    /// not, what it would be, the name, and the names there are.
    pub fn check(&self, key: &str) -> Result<(), (&'static str, String, Vec<String>)> {
        if let Some(domain) = key.strip_prefix("domain:") {
            let domains = self.domains();
            let keys = domains.iter().map(|d| format!("domain:{d}")).collect();
            return if domains.iter().any(|d| d == domain) { Ok(()) } else { Err(("domain in the navigation", key.into(), keys)) };
        }
        if self.all().any(|(n, _)| n == key) {
            return Ok(());
        }
        let names = self.all().map(|(n, _)| n.clone()).chain(self.domains().iter().map(|d| format!("domain:{d}"))).collect();
        Err(("link in the navigation", key.into(), names))
    }
}

/// Light and dark: whether the app has a dark mode, whether the navigation
/// carries a switch between them, and what a first visit gets.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Appearance {
    /// `system`, `light` or `dark`.
    #[serde(default = "system")]
    pub default: String,
    /// The app has a dark mode. Without it the app is light, whatever the
    /// visitor's system prefers, and Settings has no Appearance page.
    #[serde(default = "yes")]
    pub dark: bool,
    /// A light/dark button in the top bar, beside the light, dark and
    /// system choice in Settings.
    #[serde(default = "yes")]
    pub toggle: bool,
}

impl Default for Appearance {
    fn default() -> Self {
        Appearance { default: system(), dark: true, toggle: true }
    }
}

impl Appearance {
    pub fn is_default(&self) -> bool {
        *self == Appearance::default()
    }

    /// The modes a visitor may be in.
    pub fn modes(&self) -> Vec<&'static str> {
        if self.dark {
            vec!["light", "dark", "system"]
        } else {
            vec!["light"]
        }
    }

    /// What a visitor who has not chosen gets.
    pub fn start(&self) -> &str {
        if self.dark {
            &self.default
        } else {
            "light"
        }
    }

    /// Whether the top bar has the light/dark button: there must be two modes.
    pub fn shows_toggle(&self) -> bool {
        self.toggle && self.dark
    }

    pub fn written(&self) -> Map<String, Value> {
        let d = Appearance::default();
        let mut out = Map::new();
        if self.default != d.default {
            out.insert("default".into(), json!(self.default));
        }
        if self.dark != d.dark {
            out.insert("dark".into(), json!(self.dark));
        }
        if self.toggle != d.toggle {
            out.insert("toggle".into(), json!(self.toggle));
        }
        out
    }
}

/// The app's brand where the kit draws its own: the mark in the sidebar, the
/// header and the sign-in pages, the name beside it, and the browser's icon.
/// The mark is letters, a lucide icon or an image; with none, the kit's own.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Brand {
    /// The name beside the mark. Left out, the app's name (`APP_NAME`); empty,
    /// the mark alone, as for a logo that holds the name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// One or two letters, drawn in the app's type: `S`, `Hl`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub letters: Option<String>,
    /// A lucide icon, by its lucide-react name: `ShoppingBag`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// An image in `highlevel/brand/`, kept as SVG: `mark.svg`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// The image for dark mode, when the light one would not show on it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_dark: Option<String>,
    /// The mark on a square of the brand colour (`sidebar-primary`), as the
    /// kit draws its own; without it, the mark alone.
    #[serde(default = "yes")]
    pub tile: bool,
    /// The browser's icon drawn from the mark.
    #[serde(default = "yes")]
    pub favicon: bool,
}

impl Default for Brand {
    fn default() -> Self {
        Brand { name: None, letters: None, icon: None, image: None, image_dark: None, tile: true, favicon: true }
    }
}

/// What the mark is drawn from.
#[derive(Debug, Clone, PartialEq)]
pub enum Mark {
    /// The kit's own logo.
    Kit,
    Letters(String),
    Icon(String),
    Image { light: String, dark: Option<String> },
}

impl Brand {
    pub fn is_default(&self) -> bool {
        *self == Brand::default()
    }

    pub fn mark(&self) -> Mark {
        if let Some(l) = &self.letters {
            return Mark::Letters(l.clone());
        }
        if let Some(i) = &self.icon {
            return Mark::Icon(i.clone());
        }
        if let Some(i) = &self.image {
            return Mark::Image { light: i.clone(), dark: self.image_dark.clone() };
        }
        Mark::Kit
    }

    /// Whether the kit's logo is replaced, wherever it is drawn.
    pub fn replaces_logo(&self) -> bool {
        self.mark() != Mark::Kit || self.name.is_some() || !self.tile
    }

    /// Whether the browser's icon is drawn from the mark.
    pub fn draws_favicon(&self) -> bool {
        self.favicon && self.mark() != Mark::Kit
    }

    pub fn written(&self) -> Map<String, Value> {
        let mut out = Map::new();
        let mut put = |k: &str, v: &Option<String>| {
            if let Some(v) = v {
                out.insert(k.into(), json!(v));
            }
        };
        put("name", &self.name);
        put("letters", &self.letters);
        put("icon", &self.icon);
        put("image", &self.image);
        put("image_dark", &self.image_dark);
        if !self.tile {
            out.insert("tile".into(), json!(false));
        }
        if !self.favicon {
            out.insert("favicon".into(), json!(false));
        }
        out
    }
}

/// The kit's own tokens as it ships them (`resources/css/app.css`), in `:root`,
/// and after them Highlevel's own: the colours charts draw series in.
pub const LIGHT: &[(&str, &str)] = &[
    ("background", "oklch(1 0 0)"),
    ("foreground", "oklch(0.145 0 0)"),
    ("card", "oklch(1 0 0)"),
    ("card-foreground", "oklch(0.145 0 0)"),
    ("popover", "oklch(1 0 0)"),
    ("popover-foreground", "oklch(0.145 0 0)"),
    ("primary", "oklch(0.205 0 0)"),
    ("primary-foreground", "oklch(0.985 0 0)"),
    ("secondary", "oklch(0.97 0 0)"),
    ("secondary-foreground", "oklch(0.205 0 0)"),
    ("muted", "oklch(0.97 0 0)"),
    ("muted-foreground", "oklch(0.556 0 0)"),
    ("accent", "oklch(0.97 0 0)"),
    ("accent-foreground", "oklch(0.205 0 0)"),
    ("destructive", "oklch(0.577 0.245 27.325)"),
    ("destructive-foreground", "oklch(0.577 0.245 27.325)"),
    ("border", "oklch(0.922 0 0)"),
    ("input", "oklch(0.922 0 0)"),
    ("ring", "oklch(0.87 0 0)"),
    ("chart-1", "oklch(0.646 0.222 41.116)"),
    ("chart-2", "oklch(0.6 0.118 184.704)"),
    ("chart-3", "oklch(0.398 0.07 227.392)"),
    ("chart-4", "oklch(0.828 0.189 84.429)"),
    ("chart-5", "oklch(0.769 0.188 70.08)"),
    ("radius", "0.625rem"),
    // Tailwind's shadows, which the kit's components use: `shadow-xs` on
    // buttons and inputs, `shadow-sm` on cards, `shadow-md` on menus,
    // `shadow-lg` on dialogs and sheets.
    ("shadow-2xs", "0 1px rgb(0 0 0 / 0.05)"),
    ("shadow-xs", "0 1px 2px 0 rgb(0 0 0 / 0.05)"),
    ("shadow-sm", "0 1px 3px 0 rgb(0 0 0 / 0.1), 0 1px 2px -1px rgb(0 0 0 / 0.1)"),
    ("shadow-md", "0 4px 6px -1px rgb(0 0 0 / 0.1), 0 2px 4px -2px rgb(0 0 0 / 0.1)"),
    ("shadow-lg", "0 10px 15px -3px rgb(0 0 0 / 0.1), 0 4px 6px -4px rgb(0 0 0 / 0.1)"),
    ("shadow-xl", "0 20px 25px -5px rgb(0 0 0 / 0.1), 0 8px 10px -6px rgb(0 0 0 / 0.1)"),
    ("shadow-2xl", "0 25px 50px -12px rgb(0 0 0 / 0.25)"),
    ("sidebar", "oklch(0.985 0 0)"),
    ("sidebar-foreground", "oklch(0.145 0 0)"),
    ("sidebar-primary", "oklch(0.205 0 0)"),
    ("sidebar-primary-foreground", "oklch(0.985 0 0)"),
    ("sidebar-accent", "oklch(0.97 0 0)"),
    ("sidebar-accent-foreground", "oklch(0.205 0 0)"),
    ("sidebar-border", "oklch(0.922 0 0)"),
    ("sidebar-ring", "oklch(0.87 0 0)"),
    // In this order every two neighbours stay apart for colour-blind readers
    // too. The kit's chart-4 and chart-5 are two yellows, too close to tell apart.
    ("series-1", "#257de0"),
    ("series-2", "#f47230"),
    ("series-3", "#00b894"),
    ("series-4", "#f2a600"),
    ("series-5", "#ee7fac"),
    ("series-6", "#008a17"),
];

/// The kit's own tokens in dark mode (`.dark`).
pub const DARK: &[(&str, &str)] = &[
    ("background", "oklch(0.145 0 0)"),
    ("foreground", "oklch(0.985 0 0)"),
    ("card", "oklch(0.145 0 0)"),
    ("card-foreground", "oklch(0.985 0 0)"),
    ("popover", "oklch(0.145 0 0)"),
    ("popover-foreground", "oklch(0.985 0 0)"),
    ("primary", "oklch(0.985 0 0)"),
    ("primary-foreground", "oklch(0.205 0 0)"),
    ("secondary", "oklch(0.269 0 0)"),
    ("secondary-foreground", "oklch(0.985 0 0)"),
    ("muted", "oklch(0.269 0 0)"),
    ("muted-foreground", "oklch(0.708 0 0)"),
    ("accent", "oklch(0.269 0 0)"),
    ("accent-foreground", "oklch(0.985 0 0)"),
    ("destructive", "oklch(0.396 0.141 25.723)"),
    ("destructive-foreground", "oklch(0.637 0.237 25.331)"),
    ("border", "oklch(0.269 0 0)"),
    ("input", "oklch(0.269 0 0)"),
    ("ring", "oklch(0.439 0 0)"),
    ("chart-1", "oklch(0.488 0.243 264.376)"),
    ("chart-2", "oklch(0.696 0.17 162.48)"),
    ("chart-3", "oklch(0.769 0.188 70.08)"),
    ("chart-4", "oklch(0.627 0.265 303.9)"),
    ("chart-5", "oklch(0.645 0.246 16.439)"),
    ("sidebar", "oklch(0.205 0 0)"),
    ("sidebar-foreground", "oklch(0.985 0 0)"),
    ("sidebar-primary", "oklch(0.985 0 0)"),
    ("sidebar-primary-foreground", "oklch(0.985 0 0)"),
    ("sidebar-accent", "oklch(0.269 0 0)"),
    ("sidebar-accent-foreground", "oklch(0.985 0 0)"),
    ("sidebar-border", "oklch(0.269 0 0)"),
    ("sidebar-ring", "oklch(0.439 0 0)"),
    // The same hues, stepped for the dark surface.
    ("series-1", "#338ced"),
    ("series-2", "#e76624"),
    ("series-3", "#00a888"),
    ("series-4", "#d28e05"),
    ("series-5", "#e24d8b"),
    ("series-6", "#0aac23"),
];

/// Whether a token is Highlevel's own, which the kit's stylesheet does not
/// have, so the layer always writes it.
fn own(name: &str) -> bool {
    name.starts_with("series-")
}

/// The kit's own `@theme` values that a token can change.
pub const THEME: &[(&str, &str)] = &[
    (
        "font-sans",
        "'Instrument Sans', ui-sans-serif, system-ui, sans-serif, 'Apple Color Emoji', 'Segoe UI Emoji', 'Segoe UI Symbol', 'Noto Color Emoji'",
    ),
    ("font-serif", "ui-serif, Georgia, Cambria, 'Times New Roman', Times, serif"),
    ("font-mono", "ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, 'Liberation Mono', 'Courier New', monospace"),
    // Tailwind's step of spacing: `p-4` is four of it, and so are `h-4`
    // and `gap-4`. Smaller, everything sits closer; larger, it breathes.
    ("spacing", "0.25rem"),
];

/// The steps of Tailwind's shadows, smallest first.
pub const SHADOWS: [&str; 7] = ["2xs", "xs", "sm", "md", "lg", "xl", "2xl"];

/// Whether a token is one of Tailwind's shadows, which it writes into each
/// utility as it builds: the stylesheet points them at the token instead.
pub fn is_shadow(name: &str) -> bool {
    name.strip_prefix("shadow-").is_some_and(|step| SHADOWS.contains(&step))
}

/// Shadows as a whole, by name: each step in light, and in dark where a
/// shadow has to be darker to be seen at all.
pub struct ShadowPreset {
    pub name: &'static str,
    pub about: &'static str,
    pub light: [&'static str; 7],
    pub dark: Option<[&'static str; 7]>,
}

const NO_SHADOW: &str = "0 0 #0000";

pub const SHADOW_PRESETS: [ShadowPreset; 3] = [
    ShadowPreset {
        name: "flat",
        about: "buttons, fields and cards lie flat on the page, set apart by their borders; menus and dialogs keep a shadow",
        light: [
            NO_SHADOW,
            NO_SHADOW,
            NO_SHADOW,
            "0 4px 6px -1px rgb(0 0 0 / 0.1), 0 2px 4px -2px rgb(0 0 0 / 0.1)",
            "0 10px 15px -3px rgb(0 0 0 / 0.1), 0 4px 6px -4px rgb(0 0 0 / 0.1)",
            "0 20px 25px -5px rgb(0 0 0 / 0.1), 0 8px 10px -6px rgb(0 0 0 / 0.1)",
            "0 25px 50px -12px rgb(0 0 0 / 0.25)",
        ],
        dark: None,
    },
    ShadowPreset { name: "kit", about: "Tailwind's own, as the kit has them", light: ["", "", "", "", "", "", ""], dark: None },
    ShadowPreset {
        name: "raised",
        about: "softer and wider, so cards and menus stand off the page",
        light: [
            "0 1px 2px 0 rgb(0 0 0 / 0.06)",
            "0 1px 2px 0 rgb(0 0 0 / 0.06), 0 1px 3px 0 rgb(0 0 0 / 0.08)",
            "0 1px 3px 0 rgb(0 0 0 / 0.08), 0 4px 12px -2px rgb(0 0 0 / 0.08)",
            "0 4px 8px -2px rgb(0 0 0 / 0.1), 0 10px 24px -4px rgb(0 0 0 / 0.1)",
            "0 8px 16px -4px rgb(0 0 0 / 0.1), 0 20px 40px -8px rgb(0 0 0 / 0.14)",
            "0 12px 24px -6px rgb(0 0 0 / 0.12), 0 28px 56px -12px rgb(0 0 0 / 0.18)",
            "0 32px 64px -16px rgb(0 0 0 / 0.3)",
        ],
        dark: Some([
            "0 1px 2px 0 rgb(0 0 0 / 0.3)",
            "0 1px 2px 0 rgb(0 0 0 / 0.3), 0 1px 3px 0 rgb(0 0 0 / 0.3)",
            "0 1px 3px 0 rgb(0 0 0 / 0.35), 0 4px 12px -2px rgb(0 0 0 / 0.35)",
            "0 4px 8px -2px rgb(0 0 0 / 0.4), 0 10px 24px -4px rgb(0 0 0 / 0.4)",
            "0 8px 16px -4px rgb(0 0 0 / 0.45), 0 20px 40px -8px rgb(0 0 0 / 0.5)",
            "0 12px 24px -6px rgb(0 0 0 / 0.5), 0 28px 56px -12px rgb(0 0 0 / 0.55)",
            "0 32px 64px -16px rgb(0 0 0 / 0.6)",
        ]),
    },
];

/// The preset the shadows are, if they are one.
pub fn shadow_preset(tokens: &Tokens) -> Option<&'static str> {
    let is = |p: &ShadowPreset| {
        SHADOWS.iter().enumerate().all(|(i, step)| {
            let name = format!("shadow-{step}");
            let light = token(tokens, "light", &name).unwrap_or_default();
            let want = if p.light[i].is_empty() { default_of("light", &name).unwrap_or_default() } else { p.light[i] };
            let dark_fits = match (tokens.dark.get(&name), p.dark) {
                (None, None) => true,
                (Some(d), Some(want)) => same(d, want[i]),
                _ => false,
            };
            same(&light, want) && dark_fits
        })
    };
    SHADOW_PRESETS.iter().find(|p| is(p)).map(|p| p.name)
}

/// Spacing as a share of the kit's: 0.9 for `0.225rem`. None for a value
/// that is not in rem.
pub fn density(tokens: &Tokens) -> Option<f64> {
    let value = token(tokens, "theme", "spacing")?;
    let rem: f64 = value.trim().strip_suffix("rem")?.trim().parse().ok()?;
    Some((rem / 0.25 * 1000.0).round() / 1000.0)
}

/// The design tokens an app sets over the kit's, in shadcn's `cssVars` shape.
/// Only what differs from the kit is kept.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Tokens {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub theme: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub light: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub dark: BTreeMap<String, String>,
}

impl Tokens {
    pub fn is_empty(&self) -> bool {
        self.theme.is_empty() && self.light.is_empty() && self.dark.is_empty()
    }

    pub fn mode(&self, mode: &str) -> Option<&BTreeMap<String, String>> {
        match mode {
            "theme" => Some(&self.theme),
            "light" => Some(&self.light),
            "dark" => Some(&self.dark),
            _ => None,
        }
    }

    pub fn mode_mut(&mut self, mode: &str) -> Option<&mut BTreeMap<String, String>> {
        match mode {
            "theme" => Some(&mut self.theme),
            "light" => Some(&mut self.light),
            "dark" => Some(&mut self.dark),
            _ => None,
        }
    }

    /// Drop what says the same as the kit, so only the app's own choices are kept.
    pub fn trimmed(mut self) -> Tokens {
        for mode in MODES {
            let defaults = defaults(mode);
            if let Some(set) = self.mode_mut(mode) {
                set.retain(|name, value| defaults.iter().find(|(n, _)| n == name).is_none_or(|(_, d)| !same(d, value)));
            }
        }
        self
    }
}

fn same(a: &str, b: &str) -> bool {
    let squash = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    squash(a) == squash(b)
}

/// The kit's own tokens for a mode.
pub fn defaults(mode: &str) -> &'static [(&'static str, &'static str)] {
    match mode {
        "theme" => THEME,
        "light" => LIGHT,
        "dark" => DARK,
        _ => &[],
    }
}

/// The value the kit gives a token in a mode, if it has one.
pub fn default_of(mode: &str, name: &str) -> Option<&'static str> {
    defaults(mode).iter().find(|(n, _)| *n == name).map(|(_, v)| *v)
}

/// A token's value as the app has it in a mode: the app's, else the kit's;
/// in dark mode, what light mode has when dark says nothing.
pub fn token(tokens: &Tokens, mode: &str, name: &str) -> Option<String> {
    let own = |m: &str| tokens.mode(m).and_then(|set| set.get(name)).cloned();
    let kit = |m: &str| default_of(m, name).map(str::to_string);
    match mode {
        "dark" => own("dark").or_else(|| kit("dark")).or_else(|| own("light")).or_else(|| kit("light")),
        "theme" => own("theme").or_else(|| kit("theme")),
        _ => own("light").or_else(|| kit("light")),
    }
    .map(|v| css_value(&v))
}

/// Whether a name can be a token: what follows `--` in CSS.
pub fn name_ok(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && name.len() <= 60
}

/// What is wrong with a token's value, if anything. A value is written into
/// CSS as it is, so it may not end the declaration it is in.
pub fn value_problem(value: &str) -> Option<&'static str> {
    if value.trim().is_empty() {
        return Some("a token needs a value");
    }
    if value.len() > 300 {
        return Some("the value is longer than 300 characters");
    }
    if value.chars().any(|c| matches!(c, ';' | '{' | '}' | '<' | '>' | '\\') || c.is_control()) {
        return Some("the value may not hold ; { } < > \\ or a line break");
    }
    if value.matches('(').count() != value.matches(')').count() {
        return Some("the brackets in the value do not match");
    }
    if value.matches('\'').count() % 2 == 1 || value.matches('"').count() % 2 == 1 {
        return Some("a quote in the value is not closed");
    }
    None
}

/// The value as CSS takes it. Older shadcn themes give colours as bare HSL
/// channels (`222.2 84% 4.9%`); those are wrapped in `hsl()`.
pub fn css_value(value: &str) -> String {
    let parts: Vec<&str> = value.split_whitespace().collect();
    let number = |s: &str| s.parse::<f64>().is_ok();
    let percent = |s: &str| s.strip_suffix('%').is_some_and(number);
    if parts.len() == 3 && number(parts[0]) && percent(parts[1]) && percent(parts[2]) {
        return format!("hsl({value})");
    }
    value.trim().to_string()
}

const CSS_HEADER: &str = "/*\n * Generated by Highlevel. Do not edit this file.\n * The design tokens are in highlevel/ui.json: change them there, or in the\n * console's Design view, and run `highlevel apply`.\n *\n * They are laid over the starter kit's own tokens in resources/css/app.css.\n * The selectors here weigh a little more than the kit's (`html:root` over\n * `:root`, `html.dark` over `.dark`), so whichever order the files load in,\n * a token set here wins and every other token keeps the kit's value.\n * The series colours are Highlevel's own, for the charts.\n */\n";

/// The stylesheet that lays the tokens over the kit's.
pub fn css(tokens: &Tokens) -> String {
    let mut out = String::from(CSS_HEADER);
    let line = |name: &str, value: &str| format!("    --{name}: {};\n", css_value(value));
    // A name Tailwind does not know yet is declared to it, so that it makes
    // utilities for it (`font-heading` gives `font-heading`).
    let new_theme: String = tokens
        .theme
        .iter()
        .filter(|(name, _)| default_of("theme", name).is_none() && !is_shadow(name))
        .map(|(name, value)| line(name, value))
        .collect();
    if !new_theme.is_empty() {
        out.push_str(&format!("\n@theme {{\n{new_theme}}}\n"));
    }
    // Tailwind writes a shadow's value into its utility as it builds, so a
    // shadow set here is given to it as the token, which follows the mode.
    let shadows: std::collections::BTreeSet<&String> = MODES.iter().filter_map(|m| tokens.mode(m)).flat_map(|set| set.keys()).filter(|n| is_shadow(n)).collect();
    if !shadows.is_empty() {
        let lines: String = SHADOWS.iter().map(|s| format!("shadow-{s}")).filter(|n| shadows.contains(n)).map(|n| format!("    --{n}: var(--{n});\n")).collect();
        out.push_str(&format!("\n@theme inline {{\n{lines}}}\n"));
    }
    // Highlevel's own tokens are written whether they are set or not.
    let with_own = |mode: &str, set: &BTreeMap<String, String>| -> BTreeMap<String, String> {
        let mut all: BTreeMap<String, String> = defaults(mode).iter().filter(|(n, _)| own(n)).map(|(n, v)| (n.to_string(), v.to_string())).collect();
        all.extend(set.iter().map(|(n, v)| (n.clone(), v.clone())));
        all
    };
    let mut light = with_own("light", &tokens.light);
    // A shadow set for dark alone still needs its light value, or the token
    // would point at itself there.
    for name in tokens.dark.keys().filter(|n| is_shadow(n) && !tokens.light.contains_key(*n) && !tokens.theme.contains_key(*n)) {
        light.insert(name.clone(), default_of("light", name).unwrap_or("0 0 #0000").to_string());
    }
    let both: String = tokens.theme.iter().chain(light.iter()).map(|(n, v)| line(n, v)).collect();
    if !both.is_empty() {
        out.push_str(&format!("\nhtml:root {{\n{both}}}\n"));
    }
    // A light token outweighs the kit's dark one, so a token set for light
    // alone is given the kit's dark value again here.
    let mut dark: BTreeMap<String, String> = BTreeMap::new();
    for name in tokens.light.keys() {
        if let Some(kit) = default_of("dark", name) {
            dark.insert(name.clone(), kit.to_string());
        }
    }
    dark.extend(with_own("dark", &tokens.dark));
    if !dark.is_empty() {
        let lines: String = dark.iter().map(|(n, v)| line(n, v)).collect();
        out.push_str(&format!("\nhtml.dark {{\n{lines}}}\n"));
    }
    out
}

/// Every token as the screens have it: the kit's, then the app's over them.
pub fn effective(tokens: &Tokens) -> Value {
    let mut out = Map::new();
    for mode in MODES {
        let mut set: BTreeMap<String, Value> = BTreeMap::new();
        for (name, value) in defaults(mode) {
            set.insert(name.to_string(), json!({ "value": value, "kit": value, "set": false }));
        }
        for (name, value) in tokens.mode(mode).into_iter().flatten() {
            let kit = default_of(mode, name);
            set.insert(name.clone(), json!({ "value": value, "kit": kit, "set": true }));
        }
        out.insert(mode.to_string(), json!(set));
    }
    Value::Object(out)
}

/// The tokens as a shadcn registry item of type `registry:theme`, with every
/// token the screens use, so it says the same in a project with other defaults.
/// `npx shadcn add` takes it as it is.
pub fn registry_item(name: &str, tokens: &Tokens) -> Value {
    let mut vars = Map::new();
    for mode in MODES {
        let mut set: BTreeMap<String, String> = defaults(mode).iter().map(|(n, v)| (n.to_string(), v.to_string())).collect();
        if mode == "theme" {
            set.clear();
        }
        for (n, v) in tokens.mode(mode).into_iter().flatten() {
            set.insert(n.clone(), css_value(v));
        }
        if !set.is_empty() {
            vars.insert(mode.to_string(), json!(set));
        }
    }
    json!({
        "$schema": "https://ui.shadcn.com/schema/registry-item.json",
        "name": name,
        "type": "registry:theme",
        "title": format!("{name}"),
        "description": "Design tokens of a Highlevel app.",
        "cssVars": vars,
    })
}

/// Read a theme: a shadcn registry item (anything with `cssVars`), or the
/// `cssVars` object itself. What says the same as the kit is left out.
pub fn read_theme(value: &Value) -> Result<Tokens, String> {
    let vars = value.get("cssVars").unwrap_or(value);
    let Some(object) = vars.as_object() else {
        return Err("a theme is a shadcn registry item with `cssVars`, or the `cssVars` object itself".into());
    };
    let mut tokens = Tokens::default();
    for (mode, set) in object {
        let Some(target) = tokens.mode_mut(mode) else {
            return Err(format!("`cssVars.{mode}` is not something a theme has; it has theme, light and dark"));
        };
        let Some(set) = set.as_object() else {
            return Err(format!("`cssVars.{mode}` is an object of token names and values"));
        };
        for (name, v) in set {
            let name = name.trim_start_matches("--");
            let text = match v {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                _ => return Err(format!("`cssVars.{mode}.{name}` is not a text value")),
            };
            if !name_ok(name) {
                return Err(format!("`{name}` cannot be a token name: lowercase letters, digits and dashes"));
            }
            if let Some(problem) = value_problem(&text) {
                return Err(format!("`cssVars.{mode}.{name}`: {problem}"));
            }
            target.insert(name.to_string(), css_value(&text));
        }
    }
    Ok(tokens.trimmed())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_cannot_leave_their_declaration() {
        assert!(value_problem("oklch(0.5 0.2 250)").is_none());
        assert!(value_problem("'Inter', sans-serif").is_none());
        assert!(value_problem("red; } body { display: none").is_some());
        assert!(value_problem("oklch(0.5").is_some());
        assert!(value_problem("'Inter").is_some());
        assert!(value_problem(" ").is_some());
        assert!(name_ok("chart-1") && name_ok("font-heading"));
        assert!(!name_ok("--primary") && !name_ok("Primary") && !name_ok("1x"));
    }

    #[test]
    fn shadows_follow_their_tokens_and_spacing_scales() {
        let mut t = Tokens::default();
        assert_eq!(shadow_preset(&t), Some("kit"));
        assert_eq!(density(&t), Some(1.0));
        t.theme.insert("spacing".into(), "0.225rem".into());
        t.dark.insert("shadow-md".into(), "0 4px 8px rgb(0 0 0 / 0.5)".into());
        assert_eq!(density(&t), Some(0.9));
        assert_eq!(shadow_preset(&t), None);
        let css = css(&t);
        // Tailwind is told to read the shadow from its token, which light
        // mode holds too, so that it never points at itself.
        assert!(css.contains("@theme inline {\n    --shadow-md: var(--shadow-md);\n}"), "{css}");
        assert!(css.contains("--shadow-md: 0 4px 6px -1px rgb(0 0 0 / 0.1), 0 2px 4px -2px rgb(0 0 0 / 0.1);"), "{css}");
        assert!(css.contains("html.dark {\n    --series-1: #338ced;") && css.contains("--shadow-md: 0 4px 8px rgb(0 0 0 / 0.5);"), "{css}");
        assert!(css.contains("--spacing: 0.225rem;") && !css.contains("@theme {"), "{css}");
        let raised = &SHADOW_PRESETS[2];
        let mut t = Tokens::default();
        for (i, step) in SHADOWS.iter().enumerate() {
            t.light.insert(format!("shadow-{step}"), raised.light[i].into());
            t.dark.insert(format!("shadow-{step}"), raised.dark.unwrap()[i].into());
        }
        assert_eq!(shadow_preset(&t), Some("raised"));
        t.dark.clear();
        assert_eq!(shadow_preset(&t), None);
    }

    #[test]
    fn a_light_token_keeps_the_kits_dark_one() {
        let mut t = Tokens::default();
        t.light.insert("primary".into(), "oklch(0.55 0.22 263)".into());
        t.light.insert("radius".into(), "0.3rem".into());
        t.theme.insert("font-heading".into(), "Georgia, serif".into());
        let css = css(&t);
        assert!(css.contains("@theme {\n    --font-heading: Georgia, serif;\n}"));
        assert!(css.contains("html:root {\n    --font-heading: Georgia, serif;\n    --primary: oklch(0.55 0.22 263);\n    --radius: 0.3rem;\n    --series-1: #257de0;"));
        // The kit's dark primary comes back; the radius is the same in both modes.
        assert!(css.contains("html.dark {\n    --primary: oklch(0.985 0 0);\n    --series-1: #338ced;"));
        assert!(!css.contains("html.dark {\n    --primary: oklch(0.985 0 0);\n    --radius"));
        assert!(!css.contains("@theme {\n    --font-sans"));
    }

    #[test]
    fn themes_come_in_and_go_out_in_shadcns_shape() {
        let item = json!({
            "name": "ocean", "type": "registry:theme",
            "cssVars": {
                "theme": {"font-sans": "Inter, sans-serif"},
                "light": {"primary": "221.2 83.2% 53.3%", "background": "oklch(1 0 0)", "--ring": "oklch(0.6 0.2 250)"},
                "dark": {"primary": "oklch(0.7 0.15 250)"}
            }
        });
        let t = read_theme(&item).unwrap();
        assert_eq!(t.light.get("primary").unwrap(), "hsl(221.2 83.2% 53.3%)");
        // The same as the kit, so not kept.
        assert!(!t.light.contains_key("background"));
        assert_eq!(t.light.get("ring").unwrap(), "oklch(0.6 0.2 250)");
        let out = registry_item("shop", &t);
        assert_eq!(out["type"], "registry:theme");
        assert_eq!(out["cssVars"]["light"]["primary"], "hsl(221.2 83.2% 53.3%)");
        assert_eq!(out["cssVars"]["light"]["background"], "oklch(1 0 0)");
        assert_eq!(out["cssVars"]["dark"]["primary"], "oklch(0.7 0.15 250)");
        assert_eq!(read_theme(&out).unwrap(), t);
        assert!(read_theme(&json!({"cssVars": {"light": {"primary": "red; x"}}})).is_err());
        assert!(read_theme(&json!({"cssVars": {"night": {}}})).is_err());
    }
}
