//! Wiring the pages into the shadcn Laravel starter kit's own files.
//!
//! The kit keeps its layout, its sidebar, its header and its settings; the
//! pages reach into them at a few lines, each found as the kit writes it:
//!
//! - its stylesheet imports the design tokens;
//! - its sidebar and its header list the app's pages;
//! - the bar above a page in the sidebar layout stays at the top as the page
//!   scrolls, with a line between its button and the breadcrumbs, and at its
//!   right the bell, the light/dark button and the account menu, which leaves
//!   the sidebar's foot; the header has the bell and the button beside its
//!   own account menu;
//! - its app layout is the sidebar's or the header's, as `nav.layout` says,
//!   and its sidebar has the `variant` and `collapsible` `nav` gives it;
//! - its start keeps a visitor in a mode the app has, and its Appearance
//!   settings offer only those modes;
//! - where it draws its logo (the sidebar, the header, the sign-in pages),
//!   the brand's mark is drawn instead, and its page head links the
//!   brand's icon in place of the kit's;
//! - its sidebar and its header lose the links to the kit's own repository
//!   and documentation, which the kit leaves for an app to replace;
//! - with pages or without, its sign-up and profile take an email address as
//!   the app takes one in every language, with Highlevel's `Email` rule.
//!
//! A line is added once and taken out again when the pages go. The layout
//! and the sidebar's look are set at every `apply`, so they follow the entry.
//! A file that does not look as the kit has it is left alone and said so.

use crate::app::UiInfo;

pub const CSS: &str = "resources/css/app.css";
pub const SIDEBAR: &str = "resources/js/components/app-sidebar.tsx";
pub const HEADER: &str = "resources/js/components/app-header.tsx";
/// The bar above a page in the sidebar layout.
pub const SIDEBAR_HEADER: &str = "resources/js/components/app-sidebar-header.tsx";
pub const LAYOUT: &str = "resources/js/layouts/app-layout.tsx";
pub const START: &str = "resources/js/app.tsx";
pub const TABS: &str = "resources/js/components/appearance-tabs.tsx";
pub const SETTINGS: &str = "resources/js/layouts/settings/layout.tsx";
pub const AUTH: [&str; 3] = [
    "resources/js/layouts/auth/auth-card-layout.tsx",
    "resources/js/layouts/auth/auth-simple-layout.tsx",
    "resources/js/layouts/auth/auth-split-layout.tsx",
];
pub const BLADE: &str = "resources/views/app.blade.php";
/// Where the kit checks the email address of a user signing up or changing
/// their profile, with Laravel's `email` rule.
pub const PROFILE_RULES: &str = "app/Concerns/ProfileValidationRules.php";

const NAV: &str = "@/components/highlevel/nav";
const HEADER_NAV: &str = "@/components/highlevel/header-nav";
const SWITCH: &str = "@/components/highlevel/appearance";
const BELL: &str = "@/components/highlevel/notifications";
const ACCOUNT: &str = "@/components/highlevel/account";
const SEPARATOR: &str = "@/components/ui/separator";
/// The kit's account menu at the foot of its sidebar.
const KIT_USER: &str = "@/components/nav-user";

/// The bar above a page, as the kit draws it and as the app does: it stays
/// at the top as the page scrolls under it, at one height whether the
/// sidebar is open or closed to its icons.
const KIT_BAR: &str = "flex h-16 shrink-0 items-center gap-2 border-b border-sidebar-border/50 px-6 transition-[width,height] ease-linear group-has-data-[collapsible=icon]/sidebar-wrapper:h-12 md:px-4";
const BAR: &str = "sticky top-0 z-10 flex h-14 shrink-0 items-center gap-2 border-b border-sidebar-border/50 bg-background px-4 md:group-has-data-[variant=inset]/sidebar-wrapper:rounded-t-xl";
/// Its button and breadcrumbs: on one line, the last crumb shortened to fit.
const KIT_TRAIL: &str = "flex items-center gap-2";
const TRAIL: &str = "flex min-w-0 flex-1 items-center gap-2 *:data-[slot=breadcrumb]:min-w-0 **:data-[slot=breadcrumb-list]:flex-nowrap **:data-[slot=breadcrumb-item]:last:min-w-0 **:data-[slot=breadcrumb-page]:truncate";
/// The line between the bar's button and its breadcrumbs.
const RULE: &str = "<Separator orientation=\"vertical\" className=\"mr-1 data-[orientation=vertical]:h-4\" />";
/// The same, as the kit's formatter writes it at its width of 80: what
/// `apply` writes, and either is taken out again.
const RULE_LINES: [&str; 4] = ["<Separator", "    orientation=\"vertical\"", "    className=\"mr-1 data-[orientation=vertical]:h-4\"", "/>"];
/// The buttons at the bar's right, in their group.
const BUTTONS: &str = "<div className=\"ml-auto flex shrink-0 items-center gap-1\">";
const BAR_BUTTONS: [&str; 3] = ["<NotificationBell />", "<AppearanceToggle />", "<AccountMenu />"];
const MODES: &str = "@/components/highlevel/modes";
const KIT_LOGO: &str = "@/components/app-logo";
const KIT_MARK: &str = "@/components/app-logo-icon";
const LOGO: &str = "@/components/highlevel/brand";
const MARK: &str = "@/components/highlevel/brand-mark";
/// The kit's links to its own icons, in its page head.
const KIT_ICONS: [&str; 3] = [
    "<link rel=\"icon\" href=\"/favicon.ico\" sizes=\"any\">",
    "<link rel=\"icon\" href=\"/favicon.svg\" type=\"image/svg+xml\">",
    "<link rel=\"apple-touch-icon\" href=\"/apple-touch-icon.png\">",
];
const ICONS: &str = "@include('highlevel.icons')";

/// The kit formats its code at 80 columns.
const WIDTH: usize = 80;

/// What became of the kit's files: what was changed, and what to do by hand.
#[derive(Debug, Default)]
pub struct Wired {
    pub done: Vec<Done>,
    pub notes: Vec<String>,
}

/// One change to one of the app's own files: which file, and what it did.
#[derive(Debug, Clone, PartialEq)]
pub struct Done {
    pub path: String,
    pub said: String,
}

impl Done {
    pub fn new(path: &str, said: &str) -> Done {
        Done { path: path.to_string(), said: said.to_string() }
    }
}

/// As `apply` says it: `Imported the design tokens (resources/css/app.css).`
impl std::fmt::Display for Done {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({}).", self.said, self.path)
    }
}

/// Reads and writes the app's files.
pub trait Files {
    fn read(&self, path: &str) -> Option<String>;
    fn write(&self, path: &str, text: &str) -> Result<(), String>;
}

impl Files for crate::project::Project {
    fn read(&self, path: &str) -> Option<String> {
        crate::project::Project::read(self, path)
    }
    fn write(&self, path: &str, text: &str) -> Result<(), String> {
        crate::project::Project::write(self, path, text)
    }
}

/// A change to one file: the text it should have, none when it has it
/// already, or what to do by hand when the file is not as the kit has it.
type Change = Result<Option<String>, String>;

fn change(files: &dyn Files, out: &mut Wired, path: &str, done: &str, f: impl Fn(&str) -> Change) -> Result<(), String> {
    let Some(text) = files.read(path) else { return Ok(()) };
    match f(&text) {
        Ok(Some(new)) if new != text => {
            files.write(path, &new)?;
            // Two changes to one file are said once.
            let said = Done::new(path, done);
            if !out.done.contains(&said) {
                out.done.push(said);
            }
        }
        Ok(_) => {}
        Err(note) => out.notes.push(note),
    }
    Ok(())
}

/// Wire the pages into the kit, as the entry says.
pub fn wire(files: &dyn Files, ui: &UiInfo) -> Result<Wired, String> {
    // Without the kit's files there is nothing to wire: `doctor` says how to add them.
    let mut out = Wired::default();
    addresses(files, &mut out)?;
    match files.read(CSS) {
        Some(_) => change(files, &mut out, CSS, "Imported the design tokens", css)?,
        None => out.notes.push(format!(
            "Import resources/css/highlevel.css from your stylesheet (`@import './highlevel.css';` in {CSS}) for the design tokens."
        )),
    }
    change(files, &mut out, SIDEBAR, "Added the app's pages to the sidebar", sidebar_nav)?;
    let (variant, collapsible) = (ui.nav.variant.as_str(), ui.nav.collapsible.as_str());
    let said = format!("Set the sidebar to `variant=\"{variant}\" collapsible=\"{collapsible}\"`");
    change(files, &mut out, SIDEBAR, &said, |t| sidebar_look(t, variant, collapsible))?;
    change(files, &mut out, SIDEBAR, "Took the account menu out of the sidebar's foot", |t| Ok(sidebar_user_off(t)))?;
    change(files, &mut out, HEADER, "Added the app's pages to the header", header)?;
    change(files, &mut out, HEADER, "Added the notification bell and the light/dark button beside the header's account menu", header_buttons)?;
    change(files, &mut out, SIDEBAR_HEADER, "Drew the bar above each page at the top as the page scrolls, with the bell, the light/dark button and the account menu", top_bar)?;
    for (path, name, folder) in KIT_LINKS {
        let said = "Took out the kit's links to its own repository and documentation";
        change(files, &mut out, path, said, |t| Ok(links_off(t, name, folder)))?;
    }
    let said = format!("Drew the app in the kit's {} layout", ui.nav.layout);
    change(files, &mut out, LAYOUT, &said, |t| layout(t, &ui.nav.layout))?;
    change(files, &mut out, START, "Kept visitors in the modes the app has", start)?;
    change(files, &mut out, TABS, "Offered only the app's modes in Settings", tabs)?;
    change(files, &mut out, SETTINGS, "Listed Appearance in Settings only when there is a mode to choose", settings)?;
    brand(files, &mut out, ui.brand.replaces_logo(), ui.brand.replaces_logo() && ui.brand.mark() != crate::ui::Mark::Kit, crate::gen::brand::favicon_ready(ui))?;
    if ui.brand.draws_favicon() && !crate::gen::brand::favicon_ready(ui) {
        out.notes.push(format!(
            "The browser's icon is drawn from lucide-react's {}, which is not in node_modules: run `npm install`, then `highlevel apply`.",
            ui.brand.icon.as_deref().unwrap_or_default()
        ));
    }
    Ok(out)
}

/// go-react's root view, in place of php-react's Blade one.
pub const GO_ROOT: &str = "resources/views/app.html";
/// go-react's link to its icon, in its root view's head.
const GO_KIT_ICON: &str = "<link rel=\"icon\" href=\"/favicon.ico\">";
const GO_ICONS: &str = "{{template \"highlevel.icons\" .}}";

/// Wire the pages into a Go app (go-react), whose shell Highlevel writes
/// from php-react's: its start becomes php-react's, its root view opens a
/// page in the mode the app keeps and links the brand's icon, and then the
/// shell is wired as `wire` wires php-react's.
pub fn wire_go(files: &dyn Files, ui: &UiInfo) -> Result<Wired, String> {
    let mut out = Wired::default();
    change(files, &mut out, START, "Drew the pages in the kit's shell, as php-react draws them", go_start)?;
    change(files, &mut out, GO_ROOT, "Opened each page in the mode the app keeps", go_root)?;
    if crate::gen::brand::favicon_ready(ui) {
        change(files, &mut out, GO_ROOT, "Linked the app's icon in the page head", |t| Ok(go_icons(t, GO_KIT_ICON, GO_ICONS)))?;
    } else {
        change(files, &mut out, GO_ROOT, "Linked the kit's icon in the page head again", |t| Ok(go_icons(t, GO_ICONS, GO_KIT_ICON)))?;
    }
    let shell = wire(files, ui)?;
    out.done.extend(shell.done);
    out.notes.extend(shell.notes);
    Ok(out)
}

/// go-react's start, which draws a page alone, as php-react's, which draws
/// it in the shell's layouts with the toasts.
fn go_start(text: &str) -> Change {
    if text.contains("layout:") {
        return Ok(None);
    }
    if !text.contains("createInertiaApp(") {
        return Err(format!("Draw the pages in the kit's shell: give `createInertiaApp` in {START} php-react's layouts, title and `<Toaster />`."));
    }
    Ok(Some(crate::gen::go_front::start()))
}

/// The root view's `<html>` dark when the page opens dark, and the script
/// and colours php-react's Blade view has for a visitor's own mode.
fn go_root(text: &str) -> Change {
    if text.contains(".Data.appearance") {
        return Ok(None);
    }
    let hand = || format!("Open each page in its mode: give the `<html>` of {GO_ROOT} `{{{{if eq (print .Data.appearance) \"dark\"}}}} class=\"dark\"{{{{end}}}}`.");
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let Some(html) = lines.iter().position(|l| l.trim_start().starts_with("<html") && l.trim_end().ends_with('>')) else { return Err(hand()) };
    let line = lines[html].trim_end().trim_end_matches('>').to_string();
    lines[html] = format!("{line}{{{{if eq (print .Data.appearance) \"dark\"}}}} class=\"dark\"{{{{end}}}}>");
    let Some(meta) = lines.iter().position(|l| l.trim_start().starts_with("<meta name=\"viewport\"")) else { return Err(hand()) };
    let indent = indent_of(&lines[meta]).to_string();
    let head: Vec<String> = GO_HEAD.lines().map(|l| if l.is_empty() { String::new() } else { format!("{indent}{l}") }).collect();
    lines.splice(meta + 1..meta + 1, std::iter::once(String::new()).chain(head));
    Ok(Some(joined(text, &lines)))
}

/// What php-react's Blade view has in its head for light and dark.
const GO_HEAD: &str = "<script>
    (function () {
        const appearance = {{or .Data.appearance \"system\"}};

        if (appearance === 'system') {
            const prefersDark = window.matchMedia('(prefers-color-scheme: dark)').matches;

            if (prefersDark) {
                document.documentElement.classList.add('dark');
            }
        }
    })();
</script>

<style>
    html {
        background-color: oklch(1 0 0);
    }

    html.dark {
        background-color: oklch(0.145 0 0);
    }
</style>
";

/// rust-react's root view, a MiniJinja template, in place of php-react's Blade one.
pub const RUST_ROOT: &str = "resources/views/app.html";
/// Where rust-react shares props with every page: its Inertia middleware.
pub const RUST_SHARE: &str = "src/http/middleware/handle_inertia_requests.rs";
/// rust-react's web routes.
pub const RUST_WEB: &str = "src/routes/web.rs";
/// Where rust-react sets up the app, its middleware among the rest.
pub const RUST_APP: &str = "src/app.rs";
/// rust-react's crate root, which declares its modules.
pub const RUST_LIB: &str = "src/lib.rs";
const RUST_ICONS: &str = "{% include \"highlevel.icons\" %}";
/// The kit's link to its icon, where a kit has one (go-react's).
const RUST_KIT_ICON: &str = "<link rel=\"icon\" href=\"/favicon.ico\">";
const RUST_MODULE: &str = "pub mod highlevel;";
const RUST_ROUTES: &str = "crate::highlevel::shell::routes(route);";
/// The app's pages, beside the shell (`rust_pages`).
const RUST_PAGES: &str = "crate::routes::highlevel_web::routes(route);";
const RUST_SHARED: &str = "crate::highlevel::shell::share(request, shared).await";
/// The cookies the browser writes and the server reads as they are, as
/// php-react has them: light and dark, and whether the sidebar is open.
const RUST_COOKIES: &str = "middleware.replace(laravel::cookie::EncryptCookies::except([\"appearance\", \"sidebar_state\"]));";

/// Wire the pages into a Rust app (rust-react), whose shell Highlevel writes
/// from php-react's as for Go: its start becomes php-react's, its root view
/// opens a page in the mode the app keeps and links the brand's icon; its
/// Inertia middleware shares what the shell reads, its web routes serve the
/// shell's handlers (`rust_front`), and the cookies the browser writes are
/// read unencrypted. Then the shell is wired as `wire` wires php-react's.
/// `unwire` takes out again what names the shell's handlers, once they are gone.
// Called by `apply --lang rust` once it serves Rust.
pub fn wire_rust(files: &dyn Files, ui: &UiInfo) -> Result<Wired, String> {
    let mut out = Wired::default();
    change(files, &mut out, START, "Drew the pages in the kit's shell, as php-react draws them", rust_start)?;
    change(files, &mut out, RUST_ROOT, "Opened each page in the mode the app keeps", rust_root)?;
    if crate::gen::brand::favicon_ready(ui) {
        change(files, &mut out, RUST_ROOT, "Linked the app's icon in the page head", rust_icons)?;
    } else {
        change(files, &mut out, RUST_ROOT, "Took the app's icon out of the page head", |t| Ok(rust_icons_off(t)))?;
    }
    if rust_module(files) {
        change(files, &mut out, RUST_LIB, "Declared the module Highlevel writes the app's Rust in", rust_lib)?;
    }
    change(files, &mut out, RUST_APP, "Let the server read the browser's light and dark and the sidebar's state, as php-react does", rust_cookies)?;
    change(files, &mut out, RUST_SHARE, "Shared the user signed in and the sidebar's state with every page", rust_share)?;
    change(files, &mut out, RUST_WEB, "Served the kit's shell: signing in and out, the dashboard and the settings", rust_routes)?;
    change(files, &mut out, RUST_WEB, "Served the app's pages", rust_pages)?;
    let shell = wire(files, ui)?;
    out.done.extend(shell.done);
    out.notes.extend(shell.notes);
    Ok(out)
}

/// Whether the app has the module Highlevel writes its Rust in.
fn rust_module(files: &dyn Files) -> bool {
    files.read(crate::gen::rust_front::MODULE).is_some() || files.read("src/highlevel.rs").is_some()
}

/// rust-react's start, which draws a page alone, as php-react's, keeping
/// the kit's reload on a restart of the server.
fn rust_start(text: &str) -> Change {
    if text.contains("layout:") {
        return Ok(None);
    }
    if !text.contains("createInertiaApp(") {
        return Err(format!("Draw the pages in the kit's shell: give `createInertiaApp` in {START} php-react's layouts, title and `<Toaster />`."));
    }
    Ok(Some(crate::gen::rust_front::start(text)))
}

/// The root view's `<html>` dark when the page opens dark, and the script
/// and colours php-react's Blade view has for a visitor's own mode, in
/// MiniJinja.
fn rust_root(text: &str) -> Change {
    if text.contains("appearance") {
        return Ok(None);
    }
    const DARK: &str = "{% if appearance is defined and appearance == \"dark\" %} class=\"dark\"{% endif %}";
    let hand = || format!("Open each page in its mode: give the `<html>` of {RUST_ROOT} `{DARK}`.");
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let Some(html) = lines.iter().position(|l| l.trim_start().starts_with("<html") && l.trim_end().ends_with('>')) else { return Err(hand()) };
    let line = lines[html].trim_end().trim_end_matches('>').to_string();
    lines[html] = format!("{line}{DARK}>");
    let Some(meta) = lines.iter().position(|l| l.trim_start().starts_with("<meta name=\"viewport\"")) else { return Err(hand()) };
    let indent = indent_of(&lines[meta]).to_string();
    let head = GO_HEAD.replace("{{or .Data.appearance \"system\"}}", "'{{ appearance|default(\"system\") }}'");
    let head: Vec<String> = head.lines().map(|l| if l.is_empty() { String::new() } else { format!("{indent}{l}") }).collect();
    lines.splice(meta + 1..meta + 1, std::iter::once(String::new()).chain(head));
    Ok(Some(joined(text, &lines)))
}

/// The brand's icon in the page head: in place of the kit's link to its
/// own, or before the fonts when the kit links none.
fn rust_icons(text: &str) -> Change {
    if text.lines().any(|l| l.trim() == RUST_ICONS) {
        return Ok(None);
    }
    if let Some(new) = go_icons(text, RUST_KIT_ICON, RUST_ICONS) {
        return Ok(Some(new));
    }
    before_line(text, |l| l.trim_start().starts_with("<link rel=\"preconnect\""), 0, RUST_ICONS)
        .map(Some)
        .ok_or_else(|| format!("Link the app's icon in the page head: put `{RUST_ICONS}` in the `<head>` of {RUST_ROOT}."))
}

/// The page head without the brand's icon, which is no longer written.
fn rust_icons_off(text: &str) -> Option<String> {
    text.lines().any(|l| l.trim() == RUST_ICONS).then(|| without_lines(text, |l| l.trim() == RUST_ICONS))
}

/// The crate root declaring `highlevel`, among its modules as rustfmt sorts them.
fn rust_lib(text: &str) -> Change {
    if text.lines().any(|l| l.trim() == RUST_MODULE || l.trim() == "mod highlevel;") {
        return Ok(None);
    }
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let name = |l: &str| l.trim().strip_prefix("pub ").unwrap_or(l.trim()).strip_prefix("mod ").and_then(|n| n.strip_suffix(';')).map(String::from);
    let mods: Vec<usize> = (0..lines.len()).filter(|&i| name(&lines[i]).is_some()).collect();
    let Some(&last) = mods.last() else {
        return Err(format!("Declare the module Highlevel writes the app's Rust in: put `{RUST_MODULE}` in {RUST_LIB}."));
    };
    let mut at = mods.iter().copied().find(|&i| name(&lines[i]).is_some_and(|n| n.as_str() > "highlevel")).unwrap_or(last + 1);
    // A module's attributes stay with it.
    while at > 0 && at <= last && lines[at - 1].trim_start().starts_with("#[") {
        at -= 1;
    }
    lines.insert(at, RUST_MODULE.to_string());
    Ok(Some(joined(text, &lines)))
}

/// The web group reading `appearance` and `sidebar_state` as the browser
/// writes them.
fn rust_cookies(text: &str) -> Change {
    if text.contains("EncryptCookies::except(") {
        return Ok(None);
    }
    after_line(text, |l| l.trim() == ".with_middleware(|middleware, _| {", 4, RUST_COOKIES).map(Some).ok_or_else(|| {
        format!("Let the server read light and dark and the sidebar's state as the browser writes them: call `{RUST_COOKIES}` in `with_middleware` in {RUST_APP}.")
    })
}

/// The kit's shared props passed through the shell's: `Ok(props! { … })`
/// made `let shared = props! { … };` and given to `shell::share`.
fn rust_share(text: &str) -> Change {
    if text.contains(RUST_SHARED) {
        return Ok(None);
    }
    let hand = || format!("Share what the shell reads with every page: in `share` in {RUST_SHARE}, return `{RUST_SHARED}` with the kit's props as `shared`.");
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let Some(at) = lines.iter().position(|l| l.trim_start().starts_with("async fn share(&self, request: &Request)")) else { return Err(hand()) };
    let open = at + 1;
    if lines.get(open).map(|l| l.trim()) != Some("Ok(props! {") {
        return Err(hand());
    }
    let indent = indent_of(&lines[open]).to_string();
    let Some(close) = (open + 1..lines.len()).find(|&i| lines[i] == format!("{indent}}})")) else { return Err(hand()) };
    lines[open] = format!("{indent}let shared = props! {{");
    lines[close] = format!("{indent}}};");
    lines.insert(close + 1, format!("{indent}{RUST_SHARED}"));
    Ok(Some(joined(text, &lines)))
}

/// The kit's shared props as the kit wrote them, without the shell's.
fn rust_share_off(text: &str) -> Option<String> {
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let call = lines.iter().position(|l| l.trim() == RUST_SHARED)?;
    let indent = indent_of(&lines[call]).to_string();
    let open = (0..call).rev().find(|&i| lines[i] == format!("{indent}let shared = props! {{"))?;
    if call == 0 || lines[call - 1] != format!("{indent}}};") {
        return None;
    }
    lines[open] = format!("{indent}Ok(props! {{");
    lines[call - 1] = format!("{indent}}})");
    lines.remove(call);
    Some(joined(text, &lines))
}

/// The shell's routes among the kit's web routes.
fn rust_routes(text: &str) -> Change {
    if text.contains(RUST_ROUTES) {
        return Ok(None);
    }
    after_line(text, |l| l.trim_start().starts_with("pub fn routes(route: &mut Router)") && l.trim_end().ends_with('{'), 4, RUST_ROUTES)
        .map(Some)
        .ok_or_else(|| format!("Serve the kit's shell: call `{RUST_ROUTES}` in `routes` in {RUST_WEB}."))
}

/// The pages' routes among the kit's web routes, after the shell's.
fn rust_pages(text: &str) -> Change {
    if text.contains(RUST_PAGES) {
        return Ok(None);
    }
    after_line(text, |l| l.trim() == RUST_ROUTES, 0, RUST_PAGES)
        .map(Some)
        .ok_or_else(|| format!("Serve the app's pages: call `{RUST_PAGES}` in `routes` in {RUST_WEB}."))
}

/// Take out of a Rust app what names the shell's handlers, its cookies and
/// its icon, once the pages are gone; and the module Highlevel writes the
/// app's Rust in, once it is gone too.
fn rust_unwire(files: &dyn Files, out: &mut Wired) -> Result<(), String> {
    let said = "Took the kit's shell out of the app's Rust";
    change(files, out, RUST_WEB, said, |t| Ok(Some(without_lines(t, |l| l.trim() == RUST_ROUTES || l.trim() == RUST_PAGES))))?;
    // The pages' modules, once their files are gone.
    if files.read("src/routes/highlevel_web.rs").is_none() {
        change(files, out, "src/routes/mod.rs", said, |t| Ok(Some(without_lines(t, |l| l.trim() == "pub mod highlevel_web;"))))?;
    }
    if files.read("src/http/handlers/web/mod.rs").is_none() {
        change(files, out, "src/http/handlers/mod.rs", said, |t| Ok(Some(without_lines(t, |l| l.trim() == "pub mod web;"))))?;
    }
    change(files, out, RUST_SHARE, said, |t| Ok(rust_share_off(t)))?;
    change(files, out, RUST_APP, said, |t| Ok(Some(without_lines(t, |l| l.trim() == RUST_COOKIES))))?;
    change(files, out, RUST_ROOT, "Took the app's icon out of the page head", |t| Ok(rust_icons_off(t)))?;
    if !rust_module(files) {
        change(files, out, RUST_LIB, said, |t| Ok(Some(without_lines(t, |l| l.trim() == RUST_MODULE))))?;
    }
    Ok(())
}

/// One icon link in the root view's head made another.
fn go_icons(text: &str, from: &str, to: &str) -> Option<String> {
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let at = lines.iter().position(|l| l.trim() == from)?;
    lines[at] = format!("{}{to}", indent_of(&lines[at]));
    Some(joined(text, &lines))
}

/// The brand where the kit draws its logo, or the kit's logo again.
fn brand(files: &dyn Files, out: &mut Wired, logo: bool, mark: bool, icons: bool) -> Result<(), String> {
    let (said_on, said_off) = ("Drew the app's mark where the kit draws its logo", "Gave the kit back its own logo");
    for path in [SIDEBAR, HEADER] {
        let said = if logo { said_on } else { said_off };
        change(files, out, path, said, |t| Ok(if logo { swap(t, "AppLogo", KIT_LOGO, LOGO) } else { swap(t, "AppLogo", LOGO, KIT_LOGO) }))?;
    }
    for path in [HEADER].iter().chain(AUTH.iter()) {
        let said = if mark { said_on } else { said_off };
        change(files, out, path, said, |t| Ok(if mark { swap(t, "AppLogoIcon", KIT_MARK, MARK) } else { swap(t, "AppLogoIcon", MARK, KIT_MARK) }))?;
    }
    if icons {
        change(files, out, BLADE, "Linked the app's icon in the page head", icons_on)?;
    } else {
        change(files, out, BLADE, "Linked the kit's icons in the page head again", |t| Ok(icons_off(t)))?;
    }
    Ok(())
}

/// The default import of `name` from `from` made one from `to`. None when
/// the file does not import it from `from`.
fn swap(text: &str, name: &str, from: &str, to: &str) -> Option<String> {
    let lines: Vec<String> = text.lines().map(String::from).collect();
    let found = statements(&lines);
    let (start, end, _) = found.iter().find(|(_, _, m)| m == from)?;
    let statement: String = lines[*start..=*end].join(" ");
    if statement.trim() != format!("import {name} from '{from}';") {
        return None;
    }
    let text = without_import(text, from);
    Some(with_statement(&text, &format!("import {name} from '{to}';"), to))
}

/// The kit's three icon links in the page head, as one include of the app's.
fn icons_on(text: &str) -> Change {
    if text.contains(ICONS) {
        return Ok(None);
    }
    let lines: Vec<String> = text.lines().map(String::from).collect();
    let at = lines.iter().position(|l| l.trim() == KIT_ICONS[0]);
    let fits = at.is_some_and(|i| lines.len() > i + 2 && lines[i + 1].trim() == KIT_ICONS[1] && lines[i + 2].trim() == KIT_ICONS[2]);
    let (Some(i), true) = (at, fits) else {
        return Err(format!("Link the app's icon in the page head: put `{ICONS}` in place of the favicon links in {BLADE}."));
    };
    let indent: String = lines[i].chars().take_while(|c| c.is_whitespace()).collect();
    let mut out = lines[..i].to_vec();
    out.push(format!("{indent}{ICONS}"));
    out.extend(lines[i + 3..].iter().cloned());
    Ok(Some(joined(text, &out)))
}

/// The include of the app's icon, as the kit's three links again.
fn icons_off(text: &str) -> Option<String> {
    let lines: Vec<String> = text.lines().map(String::from).collect();
    let i = lines.iter().position(|l| l.trim() == ICONS)?;
    let indent: String = lines[i].chars().take_while(|c| c.is_whitespace()).collect();
    let mut out = lines[..i].to_vec();
    out.extend(KIT_ICONS.iter().map(|l| format!("{indent}{l}")));
    out.extend(lines[i + 1..].iter().cloned());
    Some(joined(text, &out))
}

/// Take the pages out of the kit's files again, once they are gone. The
/// layout and the sidebar's look stay as they are: both are the kit's own.
pub fn unwire(files: &dyn Files) -> Result<Wired, String> {
    let mut out = Wired::default();
    // The account menu goes back to a sidebar Highlevel took it from.
    let wired = files.read(SIDEBAR).is_some_and(|t| t.contains("<HighlevelNav />"));
    let steps: [(&str, &str, fn(&str) -> String); 7] = [
        (CSS, "Took the design tokens out of the stylesheet", |t| without_lines(t, |l| l.contains("highlevel.css"))),
        (SIDEBAR, "Took the app's pages out of the sidebar", |t| {
            without_lines(&without_import(t, NAV), |l| l.trim() == "<HighlevelNav />")
        }),
        (HEADER, "Took the app's pages out of the header", |t| {
            let t = without_import(&without_import(&without_import(t, HEADER_NAV), SWITCH), BELL);
            without_lines(&t, |l| ["<HighlevelMenus />", "<HighlevelSheetNav />", "<AppearanceMenu />", "<AppearanceToggle />"].contains(&l.trim()) || l.trim().starts_with("<NotificationBell"))
        }),
        (SIDEBAR_HEADER, "Gave the bar above each page back as the kit draws it", top_bar_off),
        (START, "Took the app's modes out of the kit's start", |t| {
            without_lines(&without_import(t, MODES), |l| l.trim() == "settleAppearance();")
        }),
        (TABS, "Gave Settings back every mode", |t| without_import(t, MODES).replace("{offered(tabs).map(", "{tabs.map(")),
        (SETTINGS, "Gave Settings back its Appearance page", |t| {
            without_import(t, MODES).replace("{inSettings(sidebarNavItems).map(", "{sidebarNavItems.map(")
        }),
    ];
    for (path, done, f) in steps {
        change(files, &mut out, path, done, |t| Ok(Some(f(t))))?;
    }
    if wired {
        change(files, &mut out, SIDEBAR, "Gave the sidebar's foot back its account menu", |t| Ok(sidebar_user_on(t)))?;
    }
    for (path, name, folder) in KIT_LINKS {
        change(files, &mut out, path, "Gave the kit back its links to its repository and documentation", |t| Ok(links_on(t, name, folder)))?;
    }
    rust_unwire(files, &mut out)?;
    brand(files, &mut out, false, false, false)?;
    addresses(files, &mut out)?;
    Ok(out)
}

/// The kit's sign-up and profile take an email address as the app does in
/// every language, with or without pages: Laravel's `email` rule would take
/// a few the others would not read alike (in quotes, with a comment, or at
/// an address in brackets).
fn addresses(files: &dyn Files, out: &mut Wired) -> Result<(), String> {
    change(files, out, PROFILE_RULES, "Took email addresses at sign-up as the app takes them", profile_email)
}

const KIT_EMAIL_RULE: &str = "            'email',\n";
const EMAIL: &str = "use App\\Highlevel\\Email;\n";

fn profile_email(text: &str) -> Change {
    if text.contains("new Email,") {
        return Ok(None);
    }
    let note = || format!("Take email addresses at sign-up as the app takes them: put `new Email` (`{}`) in place of `'email'` in the email rules of {PROFILE_RULES}.", EMAIL.trim());
    let Some(rules) = text.find("protected function emailRules(") else { return Err(note()) };
    let Some(at) = text[rules..].find(KIT_EMAIL_RULE).map(|i| rules + i) else { return Err(note()) };
    let mut out = format!("{}            new Email,\n{}", &text[..at], &text[at + KIT_EMAIL_RULE.len()..]);
    if !out.contains(EMAIL) {
        let Some(first) = out.find("\nuse ").map(|i| i + 1) else { return Err(note()) };
        // In its place among the imports, as they are sorted.
        let place = out[first..].lines().take_while(|l| l.starts_with("use ") && *l < EMAIL.trim()).map(|l| l.len() + 1).sum::<usize>();
        out.insert_str(first + place, EMAIL);
    }
    Ok(Some(out))
}

/// Where the kit links to its own repository and documentation: the list
/// it keeps them in, and the folder icon it draws the repository with.
const KIT_LINKS: [(&str, &str, &str); 2] = [(SIDEBAR, "footerNavItems", "FolderGit2"), (HEADER, "rightNavItems", "Folder")];

/// The kit's list of its two links, as it writes it.
fn kit_links(name: &str, folder: &str) -> String {
    format!(
        "const {name}: NavItem[] = [\n    {{\n        title: 'Repository',\n        href: 'https://github.com/laravel/react-starter-kit',\n        icon: {folder},\n    }},\n    {{\n        title: 'Documentation',\n        href: 'https://laravel.com/docs/starter-kits#react',\n        icon: BookOpen,\n    }},\n];"
    )
}

/// The kit's two links gone, and their icons from its imports. A list the
/// app has made its own is left as it is.
fn links_off(text: &str, name: &str, folder: &str) -> Option<String> {
    let block = kit_links(name, folder);
    if !text.contains(&block) {
        return None;
    }
    let text = text.replacen(&block, &format!("const {name}: NavItem[] = [];"), 1);
    // An icon the file draws elsewhere stays imported.
    let used = |icon: &str| text.lines().filter(|l| !l.starts_with("import ")).any(|l| words_in(l).any(|w| w == icon));
    let gone: Vec<&str> = [folder, "BookOpen"].into_iter().filter(|i| !used(i)).collect();
    Some(lucide(&text, |names| names.retain(|n| !gone.contains(&n.as_str()))))
}

/// The kit's two links again, with their icons.
fn links_on(text: &str, name: &str, folder: &str) -> Option<String> {
    let empty = format!("const {name}: NavItem[] = [];");
    if !text.contains(&empty) {
        return None;
    }
    let text = text.replacen(&empty, &kit_links(name, folder), 1);
    Some(lucide(&text, |names| {
        for icon in [folder, "BookOpen"] {
            if !names.iter().any(|n| n == icon) {
                names.push(icon.to_string());
            }
        }
        names.sort();
    }))
}

fn words_in(line: &str) -> impl Iterator<Item = &str> {
    line.split(|c: char| !c.is_alphanumeric() && c != '_').filter(|w| !w.is_empty())
}

/// The names imported from lucide-react, changed by `f`.
fn lucide(text: &str, f: impl Fn(&mut Vec<String>)) -> String {
    const FROM: &str = "lucide-react";
    let lines: Vec<String> = text.lines().map(String::from).collect();
    let Some((start, end, _)) = statements(&lines).into_iter().find(|(_, _, m)| m == FROM) else { return text.to_string() };
    let statement = lines[start..=end].join(" ");
    let (Some(open), Some(close)) = (statement.find('{'), statement.rfind('}')) else { return text.to_string() };
    let mut names: Vec<String> = statement[open + 1..close].split(',').map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).collect();
    f(&mut names);
    let mut out = lines[..start].to_vec();
    if !names.is_empty() {
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        out.extend(import_statement(&refs, FROM).lines().map(String::from));
    }
    out.extend(lines[end + 1..].iter().cloned());
    joined(text, &out)
}

// -------------------------------------------------------------- each file

fn css(text: &str) -> Change {
    if text.contains("highlevel.css") {
        return Ok(None);
    }
    let mut lines: Vec<&str> = text.lines().collect();
    let at = lines.iter().rposition(|l| l.trim_start().starts_with("@import")).map(|i| i + 1).unwrap_or(0);
    lines.insert(at, "@import './highlevel.css';");
    Ok(Some(lines.join("\n") + "\n"))
}

fn sidebar_nav(text: &str) -> Change {
    if text.contains("<HighlevelNav />") {
        return Ok(None);
    }
    let Some(new) = after_line(text, |l| l.trim() == "<NavMain items={mainNavItems} />", 0, "<HighlevelNav />") else {
        return Err(format!("Add `<HighlevelNav />` from '{NAV}' to the sidebar ({SIDEBAR}) to list the app's pages."));
    };
    Ok(Some(with_import(&new, &["HighlevelNav"], NAV)))
}

/// The `<Sidebar …>` element's `variant` and `collapsible`, set to the entry's.
fn sidebar_look(text: &str, variant: &str, collapsible: &str) -> Change {
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let at = lines.iter().position(|l| {
        let t = l.trim_start();
        t.starts_with("<Sidebar ") || t == "<Sidebar>"
    });
    let hand = || format!("Give the `<Sidebar>` in {SIDEBAR} `variant=\"{variant}\"` and `collapsible=\"{collapsible}\"`.");
    let Some(at) = at else { return Err(hand()) };
    let line = &lines[at];
    if !line.trim_end().ends_with('>') {
        return Err(hand());
    }
    let mut line = set_attribute(line, "collapsible", collapsible);
    line = set_attribute(&line, "variant", variant);
    if line.len() > WIDTH {
        return Err(hand());
    }
    lines[at] = line;
    Ok(Some(joined(text, &lines)))
}

/// `name="value"` in one JSX line: changed where it is, or added at the end.
fn set_attribute(line: &str, name: &str, value: &str) -> String {
    let key = format!(" {name}=\"");
    if let Some(start) = line.find(&key) {
        let from = start + key.len();
        if let Some(len) = line[from..].find('"') {
            return format!("{}{value}{}", &line[..from], &line[from + len..]);
        }
    }
    let close = if line.trim_end().ends_with("/>") { line.rfind("/>") } else { line.rfind('>') };
    match close {
        Some(at) => {
            let head = line[..at].trim_end();
            format!("{head} {name}=\"{value}\"{}{}", if line[at..].starts_with("/>") { " " } else { "" }, &line[at..])
        }
        None => line.to_string(),
    }
}

fn header(text: &str) -> Change {
    if text.contains("<HighlevelMenus />") {
        return Ok(None);
    }
    let hand = || format!("Add `<HighlevelMenus />` and `<HighlevelSheetNav />` from '{HEADER_NAV}' to the header ({HEADER}) to list the app's pages in it.");
    // The desktop menu: after the kit's own links.
    let Some(text) = before_line(text, |l| l.trim() == "</NavigationMenuList>", 4, "<HighlevelMenus />") else { return Err(hand()) };
    // The narrow screen's menu: after the kit's own links, in their list.
    let Some(text) = in_block_end(&text, |l| l.trim() == "<div className=\"flex flex-col space-y-4\">", "<HighlevelSheetNav />") else {
        return Err(hand());
    };
    Ok(Some(with_import(&text, &["HighlevelMenus", "HighlevelSheetNav"], HEADER_NAV)))
}

/// The bell and the light/dark button, just before the account menu at the
/// right of the header, as they are in the bar of the sidebar layout. An
/// earlier Highlevel put them first among the buttons, and the switch was
/// a menu (`AppearanceMenu`): they are moved, and the menu is the button.
fn header_buttons(text: &str) -> Change {
    let hand = || format!("Add `<NotificationBell />` from '{BELL}' and `<AppearanceToggle />` from '{SWITCH}' before the account menu at the right of the header ({HEADER}).");
    let ours = |l: &str| ["<AppearanceMenu />", "<AppearanceToggle />"].contains(&l.trim()) || l.trim().starts_with("<NotificationBell");
    let mut lines: Vec<String> = text.lines().filter(|l| !ours(l)).map(String::from).collect();
    let Some(right) = lines.iter().position(|l| l.trim() == "<div className=\"ml-auto flex items-center space-x-2\">") else { return Err(hand()) };
    let Some(menu) = lines.iter().skip(right).position(|l| l.trim() == "<DropdownMenu>").map(|i| i + right) else { return Err(hand()) };
    let indent = indent_of(&lines[menu]).to_string();
    lines.splice(menu..menu, ["<NotificationBell />", "<AppearanceToggle />"].map(|l| format!("{indent}{l}")));
    let text = without_import(&joined(text, &lines), SWITCH);
    let text = with_import(&with_import(&text, &["AppearanceToggle"], SWITCH), &["NotificationBell"], BELL);
    Ok(Some(text))
}

/// The bar above a page in the sidebar layout, the app's top bar: at the
/// top as the page scrolls, a line between its button and the breadcrumbs,
/// and at its right the bell, the light/dark button and the account menu.
/// An earlier Highlevel put the bell alone at its end: it joins the others.
fn top_bar(text: &str) -> Change {
    let hand = || {
        format!(
            "Draw the bar above each page ({SIDEBAR_HEADER}) as the app's top bar: give its `<header>` `className=\"{BAR}\"`, put `{RULE}` after the `<SidebarTrigger>`, and end it with `{BUTTONS}` holding {}, from '{BELL}', '{SWITCH}' and '{ACCOUNT}'.",
            BAR_BUTTONS.join(", ")
        )
    };
    let mut lines: Vec<String> = top_bar_bare(text).lines().map(String::from).collect();
    let Some(head) = lines.iter().position(|l| l.trim_start().starts_with("<header ")) else { return Err(hand()) };
    let Some(trail) = lines.iter().skip(head).position(|l| l.trim_start().starts_with("<div ")).map(|i| i + head) else { return Err(hand()) };
    for (at, kit, ours) in [(head, KIT_BAR, BAR), (trail, KIT_TRAIL, TRAIL)] {
        match class_of(&lines[at]) {
            Some(c) if c == kit => lines[at] = lines[at].replacen(&format!("className=\"{kit}\""), &format!("className=\"{ours}\""), 1),
            Some(c) if c == ours => {}
            _ => return Err(hand()),
        }
    }
    let Some(button) = lines.iter().position(|l| l.trim_start().starts_with("<SidebarTrigger")) else { return Err(hand()) };
    let indent = indent_of(&lines[button]).to_string();
    lines.splice(button + 1..button + 1, RULE_LINES.map(|l| format!("{indent}{l}")));
    let mut group = vec![BUTTONS.to_string()];
    group.extend(BAR_BUTTONS.iter().map(|b| format!("    {b}")));
    group.push("</div>".into());
    let Some(text) = in_block_end(&joined(text, &lines), |l| l.trim_start().starts_with("<header "), &group.join("\n")) else { return Err(hand()) };
    let text = with_import(&text, &["NotificationBell"], BELL);
    let text = with_import(&text, &["AppearanceToggle"], SWITCH);
    let text = with_import(&text, &["AccountMenu"], ACCOUNT);
    Ok(Some(with_import(&text, &["Separator"], SEPARATOR)))
}

/// The bar without what `top_bar` puts in it, its classes left as they are.
fn top_bar_bare(text: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    if let Some(open) = lines.iter().position(|l| l.trim() == BUTTONS) {
        let indent = indent_of(&lines[open]).to_string();
        if let Some(close) = lines.iter().skip(open + 1).position(|l| *l == format!("{indent}</div>")).map(|i| i + open + 1) {
            lines.drain(open..=close);
        }
    }
    // The rule, on one line or on four.
    let mut at = 0;
    while at < lines.len() {
        let end = lines[at].trim_start().starts_with("<Separator").then(|| (at..lines.len()).find(|&i| lines[i].trim_end().ends_with("/>"))).flatten();
        match end {
            Some(end) if lines[at..=end].iter().map(|l| l.trim()).collect::<Vec<_>>().join(" ") == RULE => {
                lines.drain(at..=end);
            }
            _ => at += 1,
        }
    }
    without_lines(&joined(text, &lines), |l| l.trim().starts_with("<NotificationBell"))
}

/// The bar above a page as the kit draws it again.
fn top_bar_off(text: &str) -> String {
    let mut text = top_bar_bare(text).replacen(&format!("className=\"{BAR}\""), &format!("className=\"{KIT_BAR}\""), 1);
    text = text.replacen(&format!("className=\"{TRAIL}\""), &format!("className=\"{KIT_TRAIL}\""), 1);
    for module in [BELL, SWITCH, ACCOUNT] {
        text = without_import(&text, module);
    }
    if !text.contains("<Separator") {
        text = without_import(&text, SEPARATOR);
    }
    text
}

/// The `className` of a JSX line, when it is a plain string.
fn class_of(line: &str) -> Option<&str> {
    let from = line.find("className=\"")? + "className=\"".len();
    let len = line[from..].find('"')?;
    Some(&line[from..from + len])
}

/// The sidebar's foot without the kit's account menu, which is in the top bar.
fn sidebar_user_off(text: &str) -> Option<String> {
    if !text.lines().any(|l| l.trim() == "<NavUser />") {
        return None;
    }
    let text = without_lines(text, |l| l.trim() == "<NavUser />");
    Some(if text.contains("<NavUser") { text } else { without_import(&text, KIT_USER) })
}

/// The kit's account menu at the foot of its sidebar again, last there.
fn sidebar_user_on(text: &str) -> Option<String> {
    if text.contains("<NavUser") {
        return None;
    }
    let text = in_block_end(text, |l| l.trim() == "<SidebarFooter>", "<NavUser />")?;
    Some(with_import(&text, &["NavUser"], KIT_USER))
}

fn layout(text: &str, layout: &str) -> Change {
    const LINE: &str = "import AppLayoutTemplate from '@/layouts/app/app-";
    let want = format!("{LINE}{layout}-layout';");
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let Some(at) = lines.iter().position(|l| l.starts_with(LINE)) else {
        return Err(format!("Draw the app in the kit's {layout} layout: import `@/layouts/app/app-{layout}-layout` in {LAYOUT}."));
    };
    if lines[at] == want {
        return Ok(None);
    }
    lines[at] = want;
    Ok(Some(joined(text, &lines)))
}

fn start(text: &str) -> Change {
    if text.contains("settleAppearance();") {
        return Ok(None);
    }
    let Some(new) = before_line(text, |l| l.trim() == "initializeTheme();", 0, "settleAppearance();") else {
        return Err(format!("Call `settleAppearance()` from '{MODES}' before `initializeTheme()` in {START}, to keep visitors in the modes the app has."));
    };
    Ok(Some(with_import(&new, &["settleAppearance"], MODES)))
}

fn tabs(text: &str) -> Change {
    if text.contains("{offered(tabs).map(") {
        return Ok(None);
    }
    if text.matches("{tabs.map(").count() != 1 {
        return Err(format!("Show only `offered(tabs)`, from '{MODES}', in {TABS}, so Settings offers only the app's modes."));
    }
    Ok(Some(with_import(&text.replace("{tabs.map(", "{offered(tabs).map("), &["offered"], MODES)))
}

fn settings(text: &str) -> Change {
    if text.contains("{inSettings(sidebarNavItems).map(") {
        return Ok(None);
    }
    if text.matches("{sidebarNavItems.map(").count() != 1 {
        return Err(format!(
            "List `inSettings(sidebarNavItems)`, from '{MODES}', in {SETTINGS}, so Settings has no Appearance page when the app has one mode."
        ));
    }
    let new = text.replace("{sidebarNavItems.map(", "{inSettings(sidebarNavItems).map(");
    Ok(Some(with_import(&new, &["inSettings"], MODES)))
}

// ------------------------------------------------------------------ lines

/// The lines again, ending as the text did.
fn joined(text: &str, lines: &[String]) -> String {
    let mut out = lines.join("\n");
    if text.ends_with('\n') {
        out.push('\n');
    }
    out
}

fn indent_of(line: &str) -> &str {
    &line[..line.len() - line.trim_start().len()]
}

/// `code` on a line of its own after the first line that matches, indented
/// as it is and `more` spaces further.
fn after_line(text: &str, matches: impl Fn(&str) -> bool, more: usize, code: &str) -> Option<String> {
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let at = lines.iter().position(|l| matches(l))?;
    let line = format!("{}{}{code}", indent_of(&lines[at]), " ".repeat(more));
    lines.insert(at + 1, line);
    Some(joined(text, &lines))
}

/// `code` on a line of its own before the first line that matches, indented
/// as it is and `more` spaces further.
fn before_line(text: &str, matches: impl Fn(&str) -> bool, more: usize, code: &str) -> Option<String> {
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let at = lines.iter().position(|l| matches(l))?;
    let line = format!("{}{}{code}", indent_of(&lines[at]), " ".repeat(more));
    lines.insert(at, line);
    Some(joined(text, &lines))
}

/// `code` last inside the block the first matching line opens: before the
/// line that closes it, one step in from the opening line. Each of its
/// lines keeps its own indentation past that.
fn in_block_end(text: &str, opens: impl Fn(&str) -> bool, code: &str) -> Option<String> {
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let at = lines.iter().position(|l| opens(l))?;
    let indent = indent_of(&lines[at]).to_string();
    let close = lines.iter().skip(at + 1).position(|l| indent_of(l) == indent && !l.trim().is_empty())? + at + 1;
    if !lines[close].trim_start().starts_with("</") {
        return None;
    }
    lines.splice(close..close, code.lines().map(|l| format!("{indent}    {l}")));
    Some(joined(text, &lines))
}

fn without_lines(text: &str, drop: impl Fn(&str) -> bool) -> String {
    let lines: Vec<String> = text.lines().filter(|l| !drop(l)).map(String::from).collect();
    joined(text, &lines)
}

// ---------------------------------------------------------------- imports

/// The module a line ends an import statement with: `} from '@/x';`.
fn module_of(line: &str) -> Option<&str> {
    let t = line.trim_end().strip_suffix(';')?;
    let quote = t.chars().last().filter(|c| *c == '\'' || *c == '"')?;
    let body = &t[..t.len() - 1];
    let at = body.rfind(quote)?;
    let before = &body[..at];
    (before.ends_with(" from ") || before.trim() == "import").then(|| &body[at + 1..])
}

/// The import statements: the first and the last line of each, and its module.
fn statements(lines: &[String]) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    let mut first = None;
    for (i, line) in lines.iter().enumerate() {
        if first.is_none() && line.starts_with("import ") {
            first = Some(i);
        }
        if let Some(start) = first {
            if let Some(module) = module_of(line) {
                out.push((start, i, module.to_string()));
                first = None;
            }
        }
    }
    out
}

/// `import { a, b } from 'x';`, broken over lines when it does not fit.
fn import_statement(names: &[&str], from: &str) -> String {
    let one = format!("import {{ {} }} from '{from}';", names.join(", "));
    if one.len() <= WIDTH {
        return one;
    }
    format!("import {{\n{}}} from '{from}';", names.iter().map(|n| format!("    {n},\n")).collect::<String>())
}

/// The text with an import of `names` from `from`, among the app's own
/// imports where the kit's sorting puts it.
fn with_import(text: &str, names: &[&str], from: &str) -> String {
    with_statement(text, &import_statement(names, from), from)
}

/// The text with an import statement from `from`, where the kit's sorting
/// puts it among the app's own imports.
fn with_statement(text: &str, statement: &str, from: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let found = statements(&lines);
    if found.iter().any(|(_, _, m)| m == from) {
        return text.to_string();
    }
    let at = found
        .iter()
        .find(|(_, _, m)| m.starts_with("@/") && m.as_str() > from)
        .map(|(start, _, _)| *start)
        .or_else(|| found.last().map(|(_, end, _)| end + 1))
        .unwrap_or(0);
    for (i, line) in statement.lines().enumerate() {
        lines.insert(at + i, line.to_string());
    }
    joined(text, &lines)
}

/// The text without its imports from `from`.
fn without_import(text: &str, from: &str) -> String {
    let lines: Vec<String> = text.lines().map(String::from).collect();
    let drop: Vec<(usize, usize)> = statements(&lines).into_iter().filter(|(_, _, m)| m == from).map(|(a, b, _)| (a, b)).collect();
    let kept: Vec<String> = lines
        .into_iter()
        .enumerate()
        .filter(|(i, _)| !drop.iter().any(|(a, b)| (a..=b).contains(&i)))
        .map(|(_, l)| l)
        .collect();
    joined(text, &kept)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    /// A starter kit's own files: under HIGHLEVEL_KITS, a checkout of
    /// shadcn/laravel-starter-kits, or in one beside this repository. A test
    /// that finds none checks what it can without them.
    fn kit_dir(kit: &str) -> String {
        let root = std::env::var("HIGHLEVEL_KITS").unwrap_or_else(|_| "../laravel-starter-kits".to_string());
        format!("{root}/{kit}")
    }

    struct Memory(RefCell<BTreeMap<String, String>>);

    impl Files for Memory {
        fn read(&self, path: &str) -> Option<String> {
            self.0.borrow().get(path).cloned()
        }
        fn write(&self, path: &str, text: &str) -> Result<(), String> {
            self.0.borrow_mut().insert(path.into(), text.into());
            Ok(())
        }
    }

    const SIDEBAR_TEXT: &str = "import { Link } from '@inertiajs/react';\nimport AppLogo from '@/components/app-logo';\nimport { NavMain } from '@/components/nav-main';\nimport type { NavItem } from '@/types';\n\nexport function AppSidebar() {\n    return (\n        <Sidebar collapsible=\"icon\" variant=\"inset\">\n            <SidebarContent>\n                <NavMain items={mainNavItems} />\n            </SidebarContent>\n        </Sidebar>\n    );\n}\n";

    fn ui(layout: &str) -> UiInfo {
        let mut ui: UiInfo = serde_json::from_value(serde_json::json!({ "kit": "react", "api": "v1" })).unwrap();
        ui.nav.layout = layout.into();
        ui
    }

    /// The kit's own files, when its repository is at hand; or the sidebar alone.
    fn kit() -> Memory {
        let mut files = BTreeMap::new();
        for path in [CSS, SIDEBAR, HEADER, SIDEBAR_HEADER, LAYOUT, START, TABS, SETTINGS] {
            if let Ok(text) = std::fs::read_to_string(format!("{}/{path}", kit_dir("php-react"))) {
                files.insert(path.to_string(), text);
            }
        }
        files.entry(SIDEBAR.to_string()).or_insert_with(|| SIDEBAR_TEXT.to_string());
        Memory(RefCell::new(files))
    }

    #[test]
    fn imports_go_where_the_kit_sorts_them() {
        let text = with_import(SIDEBAR_TEXT, &["HighlevelNav"], NAV);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[1], "import AppLogo from '@/components/app-logo';");
        assert_eq!(lines[2], "import { HighlevelNav } from '@/components/highlevel/nav';");
        assert_eq!(lines[3], "import { NavMain } from '@/components/nav-main';");
        assert_eq!(with_import(&text, &["HighlevelNav"], NAV), text, "once");
        assert_eq!(without_import(&text, NAV), SIDEBAR_TEXT);
        let long = import_statement(&["HighlevelMenus", "HighlevelSheetNav"], HEADER_NAV);
        assert!(long.starts_with("import {\n    HighlevelMenus,\n"), "{long}");
    }

    #[test]
    fn the_sidebars_look_follows_the_entry() {
        let text = sidebar_look(SIDEBAR_TEXT, "floating", "offcanvas").unwrap().unwrap();
        assert!(text.contains("        <Sidebar collapsible=\"offcanvas\" variant=\"floating\">\n"), "{text}");
        assert_eq!(set_attribute("<Sidebar>", "variant", "inset"), "<Sidebar variant=\"inset\">");
        assert_eq!(set_attribute("<Sidebar />", "variant", "inset"), "<Sidebar variant=\"inset\" />");
    }

    #[test]
    fn wiring_is_done_once_and_undone() {
        let files = kit();
        let before = files.0.borrow().clone();
        let first = wire(&files, &ui("header")).unwrap();
        // Without the kit's stylesheet at hand, wiring says to import the tokens' own.
        if before.contains_key(CSS) {
            assert!(first.notes.is_empty(), "{:?}", first.notes);
        } else {
            assert!(first.notes.iter().all(|note| note.contains("highlevel.css")), "{:?}", first.notes);
        }
        let wired = files.0.borrow().clone();
        let sidebar = &wired[SIDEBAR];
        assert!(sidebar.contains("<HighlevelNav />") && sidebar.contains("from '@/components/highlevel/nav'"));
        if before[SIDEBAR].contains("react-starter-kit") {
            assert!(!sidebar.contains("react-starter-kit") && !sidebar.contains("FolderGit2"), "{sidebar}");
            assert!(sidebar.contains("const footerNavItems: NavItem[] = [];"));
        }
        if let Some(header) = wired.get(HEADER) {
            for tag in ["<HighlevelMenus />", "<HighlevelSheetNav />", "<AppearanceToggle />", "<NotificationBell />"] {
                assert_eq!(header.matches(tag).count(), 1, "{tag}");
            }
            assert!(!header.contains("AppearanceMenu"), "{header}");
            // The bell, then the light/dark button, then the account menu, as in the top bar.
            assert!(header.contains("<NotificationBell />\n                        <AppearanceToggle />\n                        <DropdownMenu>\n"), "{header}");
            assert!(header.contains("import { AppearanceToggle } from '@/components/highlevel/appearance';"), "{header}");
            // The sidebar's foot has no account menu: it is in the top bar.
            assert!(!sidebar.contains("<NavUser />") && !sidebar.contains(KIT_USER), "{sidebar}");
            assert!(sidebar.contains("            <SidebarFooter>\n                <NavFooter items={footerNavItems} className=\"mt-auto\" />\n            </SidebarFooter>\n"), "{sidebar}");
            let bar = &wired[SIDEBAR_HEADER];
            assert!(bar.contains(&format!("<header className=\"{BAR}\">")) && bar.contains(&format!("<div className=\"{TRAIL}\">")), "{bar}");
            let rule = RULE_LINES.map(|l| format!("                {l}\n")).concat();
            assert!(bar.contains(&format!("<SidebarTrigger className=\"-ml-1\" />\n{rule}                <Breadcrumbs")), "{bar}");
            let buttons = format!(
                "            </div>\n            {BUTTONS}\n                <NotificationBell />\n                <AppearanceToggle />\n                <AccountMenu />\n            </div>\n        </header>"
            );
            assert!(bar.contains(&buttons), "{bar}");
            for (name, module) in [("NotificationBell", BELL), ("AppearanceToggle", SWITCH), ("AccountMenu", ACCOUNT), ("Separator", SEPARATOR)] {
                assert!(bar.contains(&format!("import {{ {name} }} from '{module}';")), "{bar}");
            }
            assert!(wired[LAYOUT].contains("'@/layouts/app/app-header-layout'"));
            assert!(wired[START].contains("    settleAppearance();\n") || wired[START].contains("\nsettleAppearance();\ninitializeTheme();"));
            assert!(wired[TABS].contains("{offered(tabs).map("));
            assert!(wired[SETTINGS].contains("{inSettings(sidebarNavItems).map("));
            // The narrow screen's links come after the kit's own, in their list.
            let sheet = header.find("<HighlevelSheetNav />").unwrap();
            assert!(header[..sheet].contains("{mainNavItems.map(") && header[sheet..].contains("{rightNavItems.map("));
        }
        let again = wire(&files, &ui("header")).unwrap();
        assert!(again.done.is_empty(), "{:?}", again.done);
        assert_eq!(*files.0.borrow(), wired);
        // Back to the sidebar: only the layout changes.
        let back = wire(&files, &ui("sidebar")).unwrap();
        assert!(back.done.len() <= 1, "{:?}", back.done);
        unwire(&files).unwrap();
        assert_eq!(*files.0.borrow(), before, "unwired, the kit's files are as they were");
    }

    /// The kit's header and top bar as an earlier Highlevel wired them: a
    /// light, dark and system menu first among the header's buttons with the
    /// bell after it, and the bell alone at the end of the bar.
    fn wired_before(files: &Memory) {
        let mut all = files.0.borrow_mut();
        if let Some(header) = all.get_mut(HEADER) {
            let menu = after_line(header, |l| l.trim() == "<div className=\"ml-auto flex items-center space-x-2\">", 4, "<AppearanceMenu />").unwrap();
            let bell = after_line(&menu, |l| l.trim() == "<AppearanceMenu />", 0, "<NotificationBell />").unwrap();
            *header = with_import(&with_import(&bell, &["AppearanceMenu"], SWITCH), &["NotificationBell"], BELL);
        }
        if let Some(bar) = all.get_mut(SIDEBAR_HEADER) {
            let bell = in_block_end(bar, |l| l.trim_start().starts_with("<header "), "<NotificationBell className=\"ml-auto\" />").unwrap();
            *bar = with_import(&bell, &["NotificationBell"], BELL);
        }
    }

    #[test]
    fn an_earlier_wiring_is_moved_to_the_top_bar() {
        let fresh = kit();
        if !fresh.0.borrow().contains_key(SIDEBAR_HEADER) {
            return;
        }
        let before = fresh.0.borrow().clone();
        wire(&fresh, &ui("sidebar")).unwrap();
        let files = kit();
        wired_before(&files);
        let moved = wire(&files, &ui("sidebar")).unwrap();
        for path in [HEADER, SIDEBAR_HEADER, SIDEBAR] {
            assert_eq!(files.0.borrow()[path], fresh.0.borrow()[path], "{path} is as a first wiring leaves it");
            assert!(moved.done.iter().any(|d| d.path == path), "{path}: {:?}", moved.done);
        }
        assert!(wire(&files, &ui("sidebar")).unwrap().done.is_empty(), "once");
        // The earlier wiring is undone as well.
        let files = kit();
        wired_before(&files);
        unwire(&files).unwrap();
        for path in [HEADER, SIDEBAR_HEADER, SIDEBAR] {
            assert_eq!(files.0.borrow()[path], before[path], "unwired, {path} is as the kit has it");
        }
    }

    #[test]
    fn the_top_bar_is_drawn_once_and_given_back() {
        let kit_bar = format!(
            "import {{ Breadcrumbs }} from '@/components/breadcrumbs';\nimport {{ SidebarTrigger }} from '@/components/ui/sidebar';\n\nexport function AppSidebarHeader() {{\n    return (\n        <header className=\"{KIT_BAR}\">\n            <div className=\"{KIT_TRAIL}\">\n                <SidebarTrigger className=\"-ml-1\" />\n                <Breadcrumbs breadcrumbs={{breadcrumbs}} />\n            </div>\n        </header>\n    );\n}}\n"
        );
        let bar = top_bar(&kit_bar).unwrap().unwrap();
        assert!(bar.contains("\nimport { AccountMenu } from '@/components/highlevel/account';\nimport { AppearanceToggle } from '@/components/highlevel/appearance';\n"), "{bar}");
        assert_eq!(top_bar(&bar).unwrap().as_deref(), Some(bar.as_str()), "once");
        assert_eq!(top_bar_off(&bar), kit_bar);
        // Put on one line by a formatter at a wider width, the rule is known as the same.
        let wide = bar.replace(&RULE_LINES.map(|l| format!("                {l}\n")).concat(), &format!("                {RULE}\n"));
        assert_ne!(wide, bar);
        assert_eq!(top_bar(&wide).unwrap().as_deref(), Some(bar.as_str()), "the rule once");
        assert_eq!(top_bar_off(&wide), kit_bar);
        // A bar drawn otherwise is left alone, and said how to draw it.
        let own = kit_bar.replace(KIT_BAR, "flex h-20");
        assert!(top_bar(&own).unwrap_err().contains(BAR));
        // The account menu leaves the sidebar's foot, and comes back last there.
        let sidebar = "import { NavFooter } from '@/components/nav-footer';\nimport { NavUser } from '@/components/nav-user';\n\n            <SidebarFooter>\n                <NavFooter items={footerNavItems} className=\"mt-auto\" />\n                <NavUser />\n            </SidebarFooter>\n";
        let without = sidebar_user_off(sidebar).unwrap();
        assert!(!without.contains("NavUser"), "{without}");
        assert_eq!(sidebar_user_off(&without), None);
        assert_eq!(sidebar_user_on(&without).as_deref(), Some(sidebar));
    }

    #[test]
    fn sign_up_takes_an_email_address_as_the_app_does() {
        const RULES: &str = "<?php\n\nnamespace App\\Concerns;\n\nuse App\\Models\\User;\nuse Illuminate\\Contracts\\Validation\\ValidationRule;\nuse Illuminate\\Validation\\Rule;\n\ntrait ProfileValidationRules\n{\n    protected function nameRules(): array\n    {\n        return ['required', 'string', 'max:255'];\n    }\n\n    protected function emailRules(?int $userId = null): array\n    {\n        return [\n            'required',\n            'string',\n            'email',\n            'max:255',\n            Rule::unique(User::class),\n        ];\n    }\n}\n";
        let kit = std::fs::read_to_string(format!("{}/{PROFILE_RULES}", kit_dir("php-react"))).ok();
        for text in [Some(RULES.to_string()), kit].into_iter().flatten() {
            let files = Memory(RefCell::new(BTreeMap::from([(PROFILE_RULES.to_string(), text.clone())])));
            let out = unwire(&files).unwrap();
            assert!(out.notes.is_empty(), "{:?}", out.notes);
            let wired = files.0.borrow()[PROFILE_RULES].clone();
            assert!(wired.contains("use App\\Highlevel\\Email;\nuse App\\Models\\User;\n"), "{wired}");
            assert!(wired.contains("            'string',\n            new Email,\n            'max:255',\n"), "{wired}");
            assert_eq!(wired.matches("'email'").count(), text.matches("'email'").count() - 1, "only the rule: {wired}");
            assert!(wire(&files, &ui("sidebar")).unwrap().done.iter().all(|d| d.path != PROFILE_RULES), "once");
        }
        // A file the app has made its own is left as it is, and said so.
        let files = Memory(RefCell::new(BTreeMap::from([(PROFILE_RULES.to_string(), "<?php\n\ntrait ProfileValidationRules {}\n".to_string())])));
        assert!(unwire(&files).unwrap().notes.iter().any(|n| n.contains("put `new Email`")));
    }

    #[test]
    fn a_file_not_as_the_kit_has_it_is_left_alone() {
        let files = Memory(RefCell::new(BTreeMap::from([(SIDEBAR.to_string(), "export function AppSidebar() {}\n".to_string())])));
        let out = wire(&files, &ui("sidebar")).unwrap();
        assert!(out.done.is_empty());
        assert!(out.notes.iter().any(|n| n.contains("<HighlevelNav />")), "{:?}", out.notes);
    }

    /// rust-react's files `wire_rust` edits, as the kit has them, for when its repository is not at hand.
    const RUST_TEXTS: [(&str, &str); 6] = [
        (START, "import '../css/app.css';\nimport { createInertiaApp, router } from '@inertiajs/react';\n\nvoid createInertiaApp({\n    serverHead: true,\n});\n\nif (import.meta.env.DEV && typeof document !== 'undefined') {\n    document.addEventListener('laravel:restarted', (event) => {\n        event.preventDefault();\n        router.reload();\n    });\n}\n"),
        (RUST_ROOT, "<!DOCTYPE html>\n<html lang=\"en\">\n    <head>\n        <meta charset=\"utf-8\">\n        <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n        <link rel=\"preconnect\" href=\"https://fonts.bunny.net\">\n        {{ inertia_head }}\n    </head>\n    <body class=\"antialiased\">\n        {{ inertia }}\n    </body>\n</html>\n"),
        (RUST_SHARE, "use laravel::inertia::{self, Props, props};\nuse laravel::prelude::*;\n\npub struct HandleInertiaRequests;\n\nimpl inertia::Middleware for HandleInertiaRequests {\n    async fn share(&self, request: &Request) -> laravel::Result<Props> {\n        Ok(props! {\n            name => laravel::config().app.name.clone(),\n        })\n    }\n}\n"),
        (RUST_WEB, "use laravel::prelude::*;\n\nuse crate::http::handlers::welcome;\n\npub fn routes(route: &mut Router) {\n    route.get(\"/\", welcome::show);\n}\n"),
        (RUST_APP, "pub fn configure() -> ApplicationBuilder {\n    Application::configure()\n        .with_middleware(|middleware, _| {\n            middleware.web(|web| {\n                web.append(inertia::middleware(HandleInertiaRequests));\n            });\n        })\n}\n"),
        (RUST_LIB, "mod app;\npub mod config;\npub mod http;\npub mod models;\n#[path = \"../database/seeders/mod.rs\"]\npub mod seeders;\n"),
    ];

    /// php-react's shell over rust-react's files, with the module Highlevel writes the Rust in.
    fn rust_kit() -> Memory {
        let files = kit();
        for (path, text) in RUST_TEXTS {
            let text = std::fs::read_to_string(format!("{}/{path}", kit_dir("rust-react"))).unwrap_or_else(|_| text.to_string());
            files.0.borrow_mut().insert(path.to_string(), text);
        }
        files.0.borrow_mut().insert(crate::gen::rust_front::MODULE.to_string(), "pub mod shell;\n".to_string());
        files
    }

    #[test]
    fn a_rust_app_is_wired_once_and_unwired() {
        let files = rust_kit();
        let before = files.0.borrow().clone();
        let first = wire_rust(&files, &ui("sidebar")).unwrap();
        let rust = [START, RUST_ROOT, RUST_SHARE, RUST_WEB, RUST_APP, RUST_LIB];
        assert!(first.notes.iter().all(|n| !rust.iter().any(|path| n.contains(path))), "{:?}", first.notes);
        let wired = files.0.borrow().clone();
        let start = &wired[START];
        assert!(start.contains("layout:") && start.contains("settleAppearance();"), "{start}");
        assert!(start.contains("document.addEventListener('laravel:restarted', (event) => {"), "the kit's reload stays: {start}");
        let root = &wired[RUST_ROOT];
        assert!(root.contains("<html lang=\"en\"{% if appearance is defined and appearance == \"dark\" %} class=\"dark\"{% endif %}>\n"), "{root}");
        assert!(root.contains("        <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\n        <script>\n"), "{root}");
        assert!(root.contains("            const appearance = '{{ appearance|default(\"system\") }}';\n"), "{root}");
        assert!(!root.contains(RUST_ICONS), "no icon of the app's: {root}");
        let lib = &wired[RUST_LIB];
        assert!(lib.contains("\npub mod highlevel;\npub mod http;\n"), "{lib}");
        let app = &wired[RUST_APP];
        assert!(app.contains(&format!("        .with_middleware(|middleware, _| {{\n            {RUST_COOKIES}\n")), "{app}");
        let share = &wired[RUST_SHARE];
        assert!(share.contains("        let shared = props! {\n            name => laravel::config().app.name.clone(),\n"), "{share}");
        assert!(share.contains(&format!("        }};\n        {RUST_SHARED}\n    }}\n")), "{share}");
        assert!(wired[RUST_WEB].contains(&format!("pub fn routes(route: &mut Router) {{\n    {RUST_ROUTES}\n")), "{}", wired[RUST_WEB]);
        assert!(wired[RUST_WEB].contains(&format!("    {RUST_ROUTES}\n    {RUST_PAGES}\n")), "the pages follow the shell: {}", wired[RUST_WEB]);
        let again = wire_rust(&files, &ui("sidebar")).unwrap();
        assert!(again.done.is_empty(), "{:?}", again.done);
        assert_eq!(*files.0.borrow(), wired);
        // While the module is there, the crate root keeps declaring it.
        unwire(&files).unwrap();
        assert!(files.0.borrow()[RUST_LIB].contains(RUST_MODULE));
        files.0.borrow_mut().remove(crate::gen::rust_front::MODULE);
        unwire(&files).unwrap();
        let unwired = files.0.borrow().clone();
        for path in [RUST_SHARE, RUST_WEB, RUST_APP, RUST_LIB] {
            assert_eq!(unwired[path], before[path], "unwired, {path} is as the kit has it");
        }
    }

    #[test]
    fn a_rust_apps_icon_is_its_own_or_the_kits() {
        let root = RUST_TEXTS[1].1;
        let linked = rust_icons(root).unwrap().unwrap();
        assert!(linked.contains(&format!("        {RUST_ICONS}\n        <link rel=\"preconnect\"")), "{linked}");
        assert_eq!(rust_icons(&linked).unwrap(), None, "once");
        assert_eq!(rust_icons_off(&linked).as_deref(), Some(root));
        // A kit's own icon gives way to the app's.
        let kit = root.replace("<link rel=\"preconnect\"", &format!("{RUST_KIT_ICON}\n        <link rel=\"preconnect\""));
        let mine = rust_icons(&kit).unwrap().unwrap();
        assert!(mine.contains(RUST_ICONS) && !mine.contains(RUST_KIT_ICON), "{mine}");
        assert!(rust_icons("<head></head>\n").is_err());
        // A module that sorts after `highlevel` keeps its attribute above it.
        let lib = rust_lib("mod app;\n#[path = \"../database/seeders/mod.rs\"]\npub mod seeders;\n").unwrap().unwrap();
        assert_eq!(lib, "mod app;\npub mod highlevel;\n#[path = \"../database/seeders/mod.rs\"]\npub mod seeders;\n");
        assert_eq!(rust_lib("mod app;\nmod highlevel;\n").unwrap(), None);
    }

    #[test]
    fn a_rust_file_not_as_the_kit_has_it_is_left_alone() {
        let files = rust_kit();
        let share = "impl inertia::Middleware for HandleInertiaRequests {\n    async fn share(&self, request: &Request) -> laravel::Result<Props> {\n        let props = props! {};\n        Ok(props)\n    }\n}\n";
        files.0.borrow_mut().insert(RUST_SHARE.to_string(), share.to_string());
        files.0.borrow_mut().insert(RUST_WEB.to_string(), "pub fn web(route: &mut Router) {}\n".to_string());
        let out = wire_rust(&files, &ui("sidebar")).unwrap();
        assert_eq!(files.0.borrow()[RUST_SHARE], share);
        assert!(out.notes.iter().any(|n| n.contains(RUST_SHARED) && n.contains(RUST_SHARE)), "{:?}", out.notes);
        assert!(out.notes.iter().any(|n| n.contains(RUST_ROUTES) && n.contains(RUST_WEB)), "{:?}", out.notes);
        assert!(out.done.iter().any(|d| d.path == RUST_APP), "the rest is wired: {:?}", out.done);
    }
}
