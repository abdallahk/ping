//! `highlevel doctor`: what the app needs around its generated code, per
//! language, and whether each is in place.
//!
//! The entries say what the app needs (token auth needs Laravel Sanctum, a
//! search needs Scout, a named connection needs its setting); the folder says
//! what is there. Each thing still missing comes with the exact command to run
//! or line to write. Nothing here changes a file: the person does each step,
//! or chooses not to.
//!
//! `apply` asks the same questions, without starting any process, and says
//! each step that is still to do once, when it first is.

use crate::app::AppManifest;
use crate::project::Project;
use std::path::Path;
use std::process::{Command, Stdio};

/// The app found in a folder: its language, and the kit it was made from.
#[derive(Debug, Clone, PartialEq)]
pub struct Kit {
    pub lang: &'static str,
    /// How it is named to a person: `the php-react kit`, `a Laravel app`.
    pub name: String,
    /// Whether the UI SDK's components, which the pages are drawn with, are in it.
    pub components: bool,
}

/// The app in a folder, if there is one: a Laravel app (PHP), a Laravel for
/// Go app, or a Laravel for Rust app.
pub fn detect(root: &Path) -> Option<Kit> {
    let read = |path: &str| std::fs::read_to_string(root.join(path)).unwrap_or_default();
    let package = read("package.json");
    let components = package.contains("\"@ui-sdk/react\"");
    let react = root.join("resources/js/app.tsx").is_file();
    let name = |kit: &str, plain: &str| {
        if components && react {
            format!("the {kit} kit")
        } else {
            plain.to_string()
        }
    };
    if root.join("artisan").is_file() {
        let name = if components && root.join("resources/js/components/app-sidebar.tsx").is_file() {
            "the php-react kit".to_string()
        } else if react {
            "Laravel's React starter kit, without the UI SDK".to_string()
        } else {
            "a Laravel app".to_string()
        };
        let components = components && react;
        return Some(Kit { lang: "php", name, components });
    }
    if read("go.mod").contains("go.laravel.com") {
        return Some(Kit { lang: "go", name: name("go-react", "a Laravel for Go app"), components: components && react });
    }
    if read("Cargo.toml").contains("laravel-rust") {
        return Some(Kit { lang: "rust", name: name("rust-react", "a Laravel for Rust app"), components: components && react });
    }
    None
}

/// Whether the folder holds an app of this language for the generated code to live in.
pub fn has_app(root: &Path, lang: &str) -> bool {
    detect(root).is_some_and(|kit| kit.lang == lang)
}

/// The kit each language's pages are drawn on, and how it is made.
pub fn kit_name(lang: &str) -> &'static str {
    match lang {
        "go" => "go-react",
        "rust" => "rust-react",
        _ => "php-react",
    }
}

/// The command that adds the UI SDK kit's files to an app made by Laravel.
pub fn shadcn_add(lang: &str) -> String {
    format!("npx shadcn add shadcn/laravel-starter-kits/{}", kit_name(lang))
}

/// How to run a command of the app in each language.
pub fn app_command(lang: &str, command: &str) -> String {
    match lang {
        "go" => format!("go run . {command}"),
        "rust" => format!("cargo run -- {command}"),
        _ => format!("php artisan {command}"),
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum State {
    Done,
    Todo,
    /// It could not be checked from here; why is in `fix`.
    Unknown,
}

/// One thing the app needs.
#[derive(Debug, Clone)]
pub struct Item {
    /// Stable, for machines: `php.sanctum`.
    pub key: String,
    /// What is needed, in a few words.
    pub what: String,
    pub state: State,
    /// What to run or write, exactly, as a sentence; or why it could not be checked.
    pub fix: String,
    /// Whether `apply` says it too: a step that stands until it is done,
    /// rather than one that follows each change (a build, a migration).
    pub standing: bool,
}

impl Item {
    fn new(key: impl Into<String>, what: impl Into<String>, done: bool, fix: impl Into<String>) -> Item {
        Item { key: key.into(), what: what.into(), state: if done { State::Done } else { State::Todo }, fix: fix.into(), standing: true }
    }

    /// A step that follows changes, which `apply` says as it makes them.
    fn after_changes(mut self) -> Item {
        self.standing = false;
        self
    }

    fn unknown(key: impl Into<String>, what: impl Into<String>, why: impl Into<String>) -> Item {
        Item { key: key.into(), what: what.into(), state: State::Unknown, fix: why.into(), standing: false }
    }
}

/// What one language's app needs. `run` lets the checks start processes
/// (PHP to ask the migrator, the toolchains for their versions); without it
/// only files are read, as `apply` does.
pub fn items(project: &Project, app: &AppManifest, lang: &str, run: bool) -> Vec<Item> {
    let root = &project.root;
    let found = detect(root);
    let mut out = Vec::new();
    let here = found.as_ref().is_some_and(|kit| kit.lang == lang);
    out.push(app_item(root, lang, found.as_ref()));
    if run {
        out.extend(toolchain(project, lang));
    }
    // The rest is about the app's own files, once there is an app.
    if !here {
        return out;
    }
    let env = project.read(".env");
    let pages = app.ui.is_some();
    if pages && !found.as_ref().is_some_and(|kit| kit.components) {
        out.push(Item::new(format!("{lang}.kit"), format!("The {} kit's components, which the pages are drawn with", kit_name(lang)), false, kit_fix(root, lang)));
    }
    match lang {
        "php" => php(project, app, env.as_deref(), &mut out),
        "go" => go(project, app, env.as_deref(), &mut out),
        _ => rust(project, app, env.as_deref(), &mut out),
    }
    out.extend(secrets_item(lang, app, env.as_deref()));
    if root.join("package.json").is_file() {
        out.push(Item::new("node.packages", "Node's packages (node_modules/)", root.join("node_modules").is_dir(), "Run `npm install`."));
        if pages && root.join("node_modules").is_dir() {
            out.push(built(root, lang));
        }
    }
    if run {
        let item = migrated(project, app, lang, env.as_deref(), &out);
        out.push(item);
    }
    out
}

fn kit_fix(root: &Path, lang: &str) -> String {
    if root.join("resources/js/app.tsx").is_file() {
        format!("Run `{}` to add them: it puts the UI SDK and its components in the app.", shadcn_add(lang))
    } else {
        format!(
            "The pages need an app made from Laravel's React starter kit, which this one is not. {} Or take the pages out with `highlevel remove ui`.",
            crate::create::make_from_copy(root, lang)
        )
    }
}

/// What the pages still need from the folder before they can be drawn, if anything:
/// said when they are turned on, as `doctor` says it.
pub fn pages_wait(root: &Path, lang: &str) -> Option<String> {
    let found = detect(root).filter(|kit| kit.lang == lang);
    let react = root.join(crate::kit::START).is_file();
    match &found {
        Some(kit) if kit.components => None,
        Some(_) if react => Some(format!(
            "The pages are drawn with the {} kit's components, which this app does not have yet. {} `highlevel doctor` checks it again.",
            kit_name(lang),
            kit_fix(root, lang)
        )),
        _ => Some(format!(
            "There is no starter kit here{}, and the pages are drawn into one: `apply` would write pages nothing shows. {} `highlevel doctor` checks it again.",
            if react { String::new() } else { format!(" ({} is missing)", crate::kit::START) },
            make_app(root, lang)
        )),
    }
}

/// How to make the app the code runs in, from the language's kit: around the
/// entries when the folder holds nothing else, or else in a folder of its own.
pub fn make_app(root: &Path, lang: &str) -> String {
    match crate::create::make_around(root, lang) {
        Some(command) => format!("Run `{command}`: it makes the app from the {} kit around these entries, in this folder.", kit_name(lang)),
        None => crate::create::make_from_copy(root, lang),
    }
}

fn app_item(root: &Path, lang: &str, found: Option<&Kit>) -> Item {
    let what = match lang {
        "go" => "A Laravel for Go app in this folder",
        "rust" => "A Laravel for Rust app in this folder",
        _ => "A Laravel app in this folder",
    };
    match found {
        Some(kit) if kit.lang == lang => Item::new(format!("{lang}.app"), format!("{what}: {}", kit.name), true, ""),
        Some(kit) => Item::new(
            format!("{lang}.app"),
            what,
            false,
            format!(
                "This folder holds {} ({}), not the {lang} app the {lang} code is generated into, which goes in a folder of its own. {}",
                kit.name,
                kit.lang,
                crate::create::make_from_copy(root, lang)
            ),
        ),
        None => Item::new(
            format!("{lang}.app"),
            what,
            false,
            format!("This folder holds no app for the generated code to run in. {}", make_app(root, lang)),
        ),
    }
}

/// The env file's value for a key, if it sets one.
fn env_value<'a>(env: Option<&'a str>, key: &str) -> Option<&'a str> {
    env?.lines().find_map(|line| line.trim().strip_prefix(key)?.strip_prefix('=')).map(|v| v.trim().trim_matches('"'))
}

/// Whether the env file gives the key a value that is not empty.
pub(crate) fn env_sets(env: Option<&str>, key: &str) -> bool {
    env_value(env, key).is_some_and(|v| !v.is_empty())
}

fn has_package(project: &Project, package: &str) -> bool {
    project.read("composer.json").is_some_and(|t| t.contains(&format!("\"{package}\"")))
}

fn env_item(lang: &str, env: Option<&str>, root: &Path) -> Option<Item> {
    if env.is_some() || !root.join(".env.example").is_file() {
        return None;
    }
    Some(Item::new(
        format!("{lang}.env"),
        "The app's settings file, .env",
        false,
        format!("Run `cp .env.example .env`, then `{}` to give it its key.", app_command(lang, "key:generate")),
    ))
}

/// The secrets the steps read with `secret.get`, each given a value in
/// `.env`. Without a `.env` there is nothing to look in: `env_item` says so.
fn secrets_item(lang: &str, app: &AppManifest, env: Option<&str>) -> Option<Item> {
    let names = app.secrets();
    if names.is_empty() || env.is_none() {
        return None;
    }
    let empty: Vec<String> = names.iter().filter(|name| !env_sets(env, name)).map(|name| format!("`{name}`")).collect();
    let fix = format!(
        "Give {} a value in .env: the steps read {} with `secret.get`.",
        crate::ops::and_list(&empty),
        if empty.len() == 1 { "it" } else { "them" },
    );
    Some(Item::new(format!("{lang}.secrets"), "The secrets the steps read, in .env", empty.is_empty(), fix))
}

fn php(project: &Project, app: &AppManifest, env: Option<&str>, out: &mut Vec<Item>) {
    let root = &project.root;
    if root.join("composer.json").is_file() {
        out.push(Item::new("php.packages", "Composer's packages (vendor/)", root.join("vendor/autoload.php").is_file(), "Run `composer install`.").after_changes());
    }
    out.extend(env_item("php", env, root));
    if app.apis.iter().any(|a| a.auth == "token") {
        out.push(Item::new(
            "php.sanctum",
            "Laravel Sanctum, which issues the API's tokens",
            has_package(project, "laravel/sanctum"),
            "Run `php artisan install:api` to add Laravel Sanctum: the API uses token auth.",
        ));
        let user = project.read("app/Models/User.php");
        if let Some(text) = user.filter(|t| !t.contains("HasApiTokens")) {
            out.push(Item::new("php.tokens", "The HasApiTokens trait on App\\Models\\User", false, tokens_fix(&text)));
        }
    }
    if app.entities.iter().any(|e| !e.searchable.is_empty()) {
        let engine = app.search_engine().unwrap_or("database");
        out.push(Item::new("php.scout", "Laravel Scout, which searches the models", has_package(project, "laravel/scout"), "Run `composer require laravel/scout`: models are searchable."));
        if engine == "meilisearch" {
            out.push(Item::new(
                "php.meilisearch",
                "Meilisearch's PHP client",
                has_package(project, "meilisearch/meilisearch-php"),
                "Run `composer require meilisearch/meilisearch-php`: search uses Meilisearch.",
            ));
        }
        let mut lines = vec![format!("SCOUT_DRIVER={engine}")];
        if engine == "meilisearch" {
            lines.extend(["MEILISEARCH_HOST=http://127.0.0.1:7700".to_string(), "MEILISEARCH_KEY=".to_string()]);
        }
        let set = env_value(env, "SCOUT_DRIVER") == Some(engine) && (engine != "meilisearch" || env_sets(env, "MEILISEARCH_HOST"));
        out.push(Item::new("php.scout_env", "Scout's settings in .env", set, format!("Add to .env: {}.", quoted(&lines))));
    }
    for (name, driver) in app.named_connections() {
        let var = format!("DB_{}", name.to_uppercase());
        let item = if driver == "sqlite" {
            let set = env_sets(env, &format!("{var}_URL")) || env_sets(env, &format!("{var}_DATABASE")) || root.join(format!("database/{name}.sqlite")).is_file();
            Item::new(
                format!("php.db.{name}"),
                format!("The `{name}` connection's database"),
                set,
                format!("Run `touch database/{name}.sqlite` for the `{name}` connection, or set {var}_DATABASE in .env to another file."),
            )
        } else {
            let set = env.is_some_and(|e| e.lines().any(|l| l.trim_start().starts_with(&format!("{var}_"))));
            Item::new(
                format!("php.db.{name}"),
                format!("The `{name}` connection's settings"),
                set,
                format!("Set {var}_URL in .env for the `{name}` connection ({driver}), or {var}_HOST, {var}_DATABASE, {var}_USERNAME and {var}_PASSWORD."),
            )
        };
        out.push(item);
    }
}

/// A line of traits in a class: `    use HasFactory, Notifiable;`.
fn is_traits(line: &str) -> bool {
    let t = line.trim_start();
    t.starts_with("use ") && !t.contains('\\') && t.ends_with(';') && line.starts_with("    ")
}

/// The import of the trait that gives a user tokens.
const TOKENS_IMPORT: &str = "use Laravel\\Sanctum\\HasApiTokens;";

/// App\Models\User with the HasApiTokens trait, as `tokens_fix` says it:
/// the import among the others, in their order, as Pint orders them, and
/// the trait first in the class's line of traits, as the kit writes its
/// own. `None` where the file has it already, or is not as the kit has it:
/// the class `User` after one block of imports, and one line of traits in
/// it. Nothing is guessed: `doctor` then says the lines to change.
pub fn with_tokens(user: &str) -> Option<String> {
    if user.contains("HasApiTokens") {
        return None;
    }
    let lines: Vec<&str> = user.lines().collect();
    let class = lines.iter().position(|l| {
        let words: Vec<&str> = l.split_whitespace().collect();
        !l.starts_with(' ') && words.windows(2).any(|w| w == ["class", "User"])
    })?;
    let traits: Vec<usize> = (class..lines.len()).filter(|&i| is_traits(lines[i])).collect();
    let [at] = traits[..] else { return None };
    let imports: Vec<usize> = (0..class)
        .filter(|&i| {
            let l = lines[i];
            l.starts_with("use ") && l.ends_with(';') && l.contains('\\') && !l.starts_with("use function ") && !l.starts_with("use const ")
        })
        .collect();
    let (&first, &last) = (imports.first()?, imports.last()?);
    if last - first + 1 != imports.len() {
        return None;
    }
    // Ordered as Pint orders them: by name, a namespace's separator as a space, letters in either case alike.
    let key = |line: &str| line.trim_start_matches("use ").trim_end_matches(';').replace('\\', " ").to_lowercase();
    let place = imports.iter().copied().find(|&i| key(lines[i]) > key(TOKENS_IMPORT)).unwrap_or(last + 1);
    let names = lines[at].trim().strip_prefix("use ")?.strip_suffix(';')?;
    let indent = &lines[at][..lines[at].len() - lines[at].trim_start().len()];
    let used = format!("{indent}use HasApiTokens, {names};");
    let mut out: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    out[at] = used;
    out.insert(place, TOKENS_IMPORT.to_string());
    let mut text = out.join("\n");
    if user.ends_with('\n') {
        text.push('\n');
    }
    Some(text)
}

/// The exact lines that give App\Models\User its tokens.
fn tokens_fix(user: &str) -> String {
    let traits = user.lines().find(|l| is_traits(l));
    match traits {
        Some(line) => {
            let names = line.trim().trim_start_matches("use ").trim_end_matches(';');
            format!(
                "In app/Models/User.php, add `use Laravel\\Sanctum\\HasApiTokens;` with the other imports, and make the class's `{}` read `use HasApiTokens, {names};`.",
                line.trim()
            )
        }
        None => "In app/Models/User.php, add `use Laravel\\Sanctum\\HasApiTokens;` with the other imports, and `use HasApiTokens;` inside the class.".to_string(),
    }
}

fn quoted(lines: &[String]) -> String {
    lines.iter().map(|l| format!("`{l}`")).collect::<Vec<_>>().join(", ")
}

/// The URL scheme `DATABASE_URL` has for a driver.
fn scheme(driver: &str) -> &'static str {
    match driver {
        "sqlite" => "sqlite:",
        "mysql" | "mariadb" => "mysql://",
        _ => "postgres://",
    }
}

/// The lines `.env` takes in Go and Rust for the app's default connection,
/// where they can be known: SQLite's database is a file in the app. A
/// server's address is the person's to give.
pub fn database_lines(lang: &str, default: &str) -> &'static [(&'static str, &'static str)] {
    match (lang, default) {
        ("go", "sqlite") => &[("DATABASE_URL", "sqlite:database/database.sqlite")],
        ("rust", "sqlite") => &[("DB_CONNECTION", "sqlite"), ("DATABASE_URL", "sqlite://database/database.sqlite?mode=rwc")],
        _ => &[],
    }
}

/// Whether `.env`'s `DATABASE_URL` is a database of the default connection's driver.
pub fn database_set(env: Option<&str>, default: &str) -> bool {
    env_value(env, "DATABASE_URL").is_some_and(|url| url.starts_with(scheme(default)))
}

fn database_url(lang: &str, app: &AppManifest, env: Option<&str>, root: &Path, out: &mut Vec<Item>) {
    let default = app.connections.get("default").map(String::as_str).unwrap_or("sqlite");
    let set = database_set(env, default);
    let lines: Vec<String> = database_lines(lang, default).iter().map(|(key, value)| format!("`{key}={value}`")).collect();
    let fix = if lines.is_empty() {
        format!("Set DATABASE_URL in .env to a {default} database (`{}…`): the app's default connection is {default}.", scheme(default))
    } else {
        format!("Set {} in .env: the app's default connection is SQLite.", lines.join(" and "))
    };
    out.push(Item::new(format!("{lang}.database"), format!("DATABASE_URL in .env, for {default}"), set, fix));
    for (name, driver) in app.named_connections() {
        let var = format!("DB_{}_URL", name.to_uppercase());
        let (set, fix) = if driver == "sqlite" {
            // Rust makes the file of a named SQLite connection; Go needs it there.
            let file = format!("database/{name}.sqlite");
            let ready = env_sets(env, &var) || lang == "rust" || root.join(&file).is_file();
            (ready, format!("Run `touch {file}` for the `{name}` connection, or set {var} in .env."))
        } else {
            (env_sets(env, &var), format!("Set {var} in .env for the `{name}` connection ({driver})."))
        };
        out.push(Item::new(format!("{lang}.db.{name}"), format!("The `{name}` connection's database"), set, fix));
    }
}

fn go(project: &Project, app: &AppManifest, env: Option<&str>, out: &mut Vec<Item>) {
    let root = &project.root;
    out.extend(env_item("go", env, root));
    database_url("go", app, env, root, out);
    // The generated code imports the drivers of the app's connections, which
    // go.mod lists only once `go mod tidy` has run.
    let generated = project.manifest().is_ok_and(|m| m.files.keys().any(|f| f.ends_with(".go")));
    if generated {
        let module = project.read("go.mod").unwrap_or_default();
        let drivers: Vec<&str> = app.connections.values().map(String::as_str).collect();
        let needs = |driver: &str, module_path: &str| drivers.contains(&driver) && !module.contains(module_path);
        let missing = needs("sqlite", "modernc.org/sqlite") || needs("mysql", "go-sql-driver/mysql") || needs("mariadb", "go-sql-driver/mysql");
        out.push(Item::new("go.modules", "go.mod lists what the generated code imports", !missing, "Run `go mod tidy`: the generated code imports a database driver go.mod does not list yet."));
    }
}

fn rust(project: &Project, app: &AppManifest, env: Option<&str>, out: &mut Vec<Item>) {
    out.extend(env_item("rust", env, &project.root));
    database_url("rust", app, env, &project.root, out);
}

/// The pages, built by Vite: a build newer than every page, or Vite's dev
/// server running. A step that stands until it is done, so `apply` says it
/// once when the pages change, not at every apply after.
fn built(root: &Path, lang: &str) -> Item {
    let fix = if lang == "php" {
        "Run `npm run build`, or keep `npm run dev` running: Wayfinder writes the routes the pages use, and Vite builds them."
    } else {
        "Run `npm run build`, or keep `npm run dev` running, to build the pages."
    };
    let what = "The pages, built";
    if root.join("public/hot").is_file() {
        return Item::new("pages.built", what, true, fix);
    }
    let modified = |path: &Path| std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let Some(build) = modified(&root.join("public/build/manifest.json")) else {
        return Item::new("pages.built", what, false, fix);
    };
    let newest = ["resources/js", "resources/css"].iter().filter_map(|dir| newest(&root.join(dir))).max();
    Item::new("pages.built", what, newest.is_none_or(|n| n <= build), fix)
}

fn newest(dir: &Path) -> Option<std::time::SystemTime> {
    let mut out = None;
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        let at = if meta.is_dir() { newest(&entry.path()) } else { meta.modified().ok() };
        out = out.max(at);
    }
    out
}

/// Whether the database has every migration, as the app's own
/// `migrate:status` says. Go's and Rust's build the app before they answer,
/// which takes minutes the first time: one that has not answered in the time
/// given is stopped, and the item is not checked.
fn migrated(project: &Project, app: &AppManifest, lang: &str, env: Option<&str>, before: &[Item]) -> Item {
    let root = &project.root;
    let key = format!("{lang}.migrate");
    let command = app_command(lang, "migrate");
    let status = app_command(lang, "migrate:status");
    let fix = format!("Run `{command}`.");
    let what = "The database, migrated";
    let default = app.connections.get("default").map(String::as_str).unwrap_or("sqlite");
    let (program, args, waited): (&str, &[&str], u64) = match lang {
        "go" => ("go", &["run", ".", "migrate:status"], 60),
        "rust" => ("cargo", &["run", "--quiet", "--", "migrate:status"], 60),
        _ => ("php", &["artisan", "migrate:status", "--no-ansi", "--no-interaction"], 20),
    };
    if lang == "php" {
        if !root.join("vendor/autoload.php").is_file() {
            return Item::unknown(key, what, "Not checked until Composer's packages are installed.");
        }
    } else {
        let file = env_value(env, "DATABASE_URL")
            .and_then(|url| url.strip_prefix("sqlite:"))
            .map(|path| path.trim_start_matches("//").split('?').next().unwrap_or_default().to_string());
        if default == "sqlite" {
            if let Some(file) = file.filter(|f| !f.is_empty()) {
                if !root.join(&file).is_file() {
                    return Item::new(key, what, false, fix).after_changes();
                }
            }
        }
        // The app is asked once it can run: its toolchain, its settings and its modules.
        let needed = |item: &Item| {
            let own = item.key.strip_prefix(lang).and_then(|k| k.strip_prefix('.')).unwrap_or_default();
            matches!(own, "toolchain" | "env" | "database" | "modules") || own.starts_with("db.")
        };
        if before.iter().any(|item| item.state == State::Todo && needed(item)) {
            return Item::unknown(key, what, "Not checked until the steps above are done.");
        }
    }
    let mut asked = crate::setup::command(program);
    asked.args(args).current_dir(root).env("NO_COLOR", "1");
    match within(asked, std::time::Duration::from_secs(waited)) {
        Ran::Ended(out) if out.status.success() => {
            let text = String::from_utf8_lossy(&out.stdout);
            // PHP's migrator says `Pending`; Go's and Rust's say `pending`, or `pending, out of order`.
            let pending = text.lines().map(str::trim_end).filter(|l| l.ends_with("Pending") || l.ends_with("pending") || l.ends_with("pending, out of order")).count();
            let fix = if pending > 0 { format!("Run `{command}`: {} not run yet.", count(pending, "migration is", "migrations are")) } else { fix };
            Item::new(key, what, pending == 0, fix).after_changes()
        }
        Ran::Ended(out) => {
            let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
            // No table of migrations yet, or no database, which `migrate` makes.
            if ["table not found", "does not exist", "doesn't exist", "Migration table not found"].iter().any(|s| said.contains(s)) {
                return Item::new(key, what, false, fix).after_changes();
            }
            // Go names the package before a build error: the error is on the line after.
            let first = said.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with("# ")).unwrap_or("it failed").to_string();
            Item::unknown(key, what, format!("Not checked: `{status}` said: {first}"))
        }
        Ran::Late => {
            let build = if lang == "php" { "" } else { ", as it builds the app first, which takes minutes the first time" };
            Item::unknown(key, what, format!("Not checked: `{status}` had not answered after {waited} seconds{build}. Run it yourself: it lists what has run, and `{command}` runs the rest."))
        }
        Ran::Unstarted(e) => Item::unknown(key, what, format!("Not checked: {program} could not be started ({e}).")),
    }
}

/// How a command given a time to end in ended.
enum Ran {
    Ended(std::process::Output),
    /// It had not ended in the time, and was stopped, with what it started.
    Late,
    Unstarted(std::io::Error),
}

/// Run a command, and stop it, with the processes it started, if it has not
/// ended in the time given.
fn within(mut command: Command, time: std::time::Duration) -> Ran {
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(e) => return Ran::Unstarted(e),
    };
    // Both are read as they are written, so that a full pipe does not hold the command up.
    let stdout = drain(child.stdout.take());
    let stderr = drain(child.stderr.take());
    let until = std::time::Instant::now() + time;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let stdout = stdout.join().unwrap_or_default();
                let stderr = stderr.join().unwrap_or_default();
                return Ran::Ended(std::process::Output { status, stdout, stderr });
            }
            Ok(None) if std::time::Instant::now() < until => std::thread::sleep(std::time::Duration::from_millis(50)),
            _ => {
                #[cfg(unix)]
                crate::dev::signal(&child, true);
                let _ = child.kill();
                let _ = child.wait();
                return Ran::Late;
            }
        }
    }
}

/// What a pipe gives until it closes, read on a thread of its own.
fn drain<R: std::io::Read + Send + 'static>(pipe: Option<R>) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut read = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut read);
        }
        read
    })
}

fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The first line a command prints, if it can be started and succeeds.
fn output(program: &str, args: &[&str], dir: &Path, env: &[(&str, &str)]) -> Option<String> {
    // As Setup finds it: a tool it installed is found here too, with no new terminal.
    let mut command = crate::setup::command(program);
    command.args(args).current_dir(dir);
    for (key, value) in env {
        command.env(key, value);
    }
    let out = crate::setup::finished(command, crate::setup::ASKED).filter(|o| o.status.success())?;
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// A version's numbers: `8.3.6` is [8, 3, 6].
fn numbers(version: &str) -> Vec<u32> {
    version.trim().trim_start_matches(['v', 'g', 'o']).split(['.', '-', ' ']).map_while(|p| p.parse().ok()).collect()
}

fn at_least(have: &str, need: &str) -> bool {
    let (have, need) = (numbers(have), numbers(need));
    !have.is_empty() && have >= need
}

/// A tool, found at a version or not.
fn tool(key: &str, what: String, have: Option<String>, need: &str, fix: String) -> Item {
    let item = match have {
        Some(have) if at_least(&have, need) => Item::new(key, format!("{what}: {have}"), true, ""),
        Some(have) => Item::new(key, format!("{what}: {have} is installed"), false, fix),
        None => Item::new(key, what, false, fix),
    };
    item.after_changes()
}

/// A setting's value on a line of a TOML file: `channel = "1.99"` is 1.99.
fn toml_value(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let value = l.trim().strip_prefix(key)?.trim_start();
        Some(value.strip_prefix('=')?.trim().trim_matches('"').to_string())
    })
}

/// The tools each language needs, at the versions its kit asks for.
fn toolchain(project: &Project, lang: &str) -> Vec<Item> {
    let root = &project.root;
    let mut out = Vec::new();
    match lang {
        "php" => {
            let need = project.read("composer.json").and_then(|t| php_constraint(&t)).unwrap_or_else(|| "8.3".into());
            let have = output("php", &["-r", "echo PHP_VERSION;"], root, &[]);
            out.push(tool("php.toolchain", format!("PHP {need} or later"), have, &need, format!("Install PHP {need} or later.")));
            let composer = output("composer", &["--version", "--no-ansi"], root, &[])
                .and_then(|t| t.lines().find_map(|l| l.strip_prefix("Composer version ").and_then(|v| v.split_whitespace().next()).map(String::from)));
            out.push(tool("php.composer", "Composer".into(), composer, "2", "Install Composer: https://getcomposer.org/download/".into()));
        }
        "go" => {
            // With no app yet, any Go from 1.21 on will do: it fetches the Go the app's go.mod asks for.
            let need = project.read("go.mod").and_then(|t| t.lines().find_map(|l| l.strip_prefix("go ").map(|v| v.trim().to_string()))).unwrap_or_else(|| "1.21".into());
            // Without fetching a newer Go, which `go` does by itself when it may.
            // Asked outside the app, so that its go.mod does not make go switch.
            let away = std::env::temp_dir();
            let local = output("go", &["env", "GOVERSION"], &away, &[("GOTOOLCHAIN", "local")]);
            let fetches = output("go", &["env", "GOTOOLCHAIN"], &away, &[]).is_some_and(|t| t.starts_with("auto") || t.contains("+auto"));
            match local {
                Some(have) if !at_least(&have, &need) && fetches => out.push(
                    Item::new("go.toolchain", format!("Go {need} or later: {have} is installed, and go fetches {need} by itself (GOTOOLCHAIN=auto)"), true, "").after_changes(),
                ),
                have => out.push(tool("go.toolchain", format!("Go {need} or later"), have, &need, format!("Install Go {need} or later: https://go.dev/dl/"))),
            }
        }
        _ => {
            let pinned = project.read("rust-toolchain.toml").and_then(|t| toml_value(&t, "channel"));
            let wanted = project.read("Cargo.toml").and_then(|t| toml_value(&t, "rust-version"));
            let need = pinned.or(wanted).unwrap_or_else(|| "1.99".into());
            let installed = output("rustup", &["toolchain", "list"], root, &[]).unwrap_or_default();
            let listed = installed.lines().any(|l| l.starts_with(&format!("{need}-")) || l.starts_with(&format!("{need}.")));
            let have = if listed { Some(need.clone()) } else { output("rustc", &["--version"], root, &[]).and_then(|t| t.split_whitespace().nth(1).map(String::from)) };
            out.push(tool("rust.toolchain", format!("Rust {need}"), have, &need, format!("Run `rustup toolchain install {need}`.")));
        }
    }
    if root.join("package.json").is_file() {
        let node = output("node", &["--version"], root, &[]);
        out.push(tool("node.toolchain", "Node.js".into(), node, "18", "Install Node.js (the LTS release): https://nodejs.org/en/download".into()));
    }
    // Rust links each app with the system's C compiler.
    if lang == "rust" {
        out.push(needed_by_new("rust.cc", "A C compiler, which links the app", "cc", lang));
    }
    // With no app yet: what `highlevel new` needs to make it, checked as `new` checks it.
    if !has_app(root, lang) {
        match lang {
            // Laravel's React starter kit has pnpm's files, so the UI SDK's `shadcn add` installs its packages with pnpm.
            "php" => out.push(needed_by_new("php.pnpm", "pnpm, which `highlevel new` needs for the kit's `shadcn add`", "pnpm", lang)),
            _ => out.push(needed_by_new(&format!("{lang}.laravel"), "The Laravel CLI, which `highlevel new` makes the app with", "laravel", lang)),
        }
        if !root.join("package.json").is_file() {
            out.push(needed_by_new("node.toolchain", "Node.js, which builds the pages", "node", lang));
        }
    }
    out
}

/// A tool as `highlevel new` checks it before making the app: done, or why
/// not with the command that installs it.
fn needed_by_new(key: &str, what: &str, tool: &str, lang: &str) -> Item {
    match crate::create::lacking(tool, lang) {
        None => Item::new(key, what, true, "").after_changes(),
        Some(why) => Item::new(key, what, false, why).after_changes(),
    }
}

/// The least PHP version a composer.json asks for: `"php": "^8.3"` is 8.3.
fn php_constraint(composer: &str) -> Option<String> {
    let json: serde_json::Value = serde_json::from_str(composer).ok()?;
    let constraint = json["require"]["php"].as_str()?;
    let version: String = constraint.split('|').next()?.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    (!version.is_empty()).then_some(version)
}

/// Each language's items, as `doctor --json` gives them.
pub fn json(lang: &str, kit: Option<&Kit>, items: &[Item]) -> serde_json::Value {
    let items: Vec<serde_json::Value> = items
        .iter()
        .map(|i| {
            serde_json::json!({
                "key": i.key,
                "what": i.what,
                "state": match i.state { State::Done => "done", State::Todo => "todo", State::Unknown => "unknown" },
                "fix": if i.state == State::Done { serde_json::Value::Null } else { serde_json::json!(i.fix) },
            })
        })
        .collect();
    serde_json::json!({
        "lang": lang,
        "kit": kit.map(|k| serde_json::json!({ "lang": k.lang, "name": k.name, "components": k.components })),
        "ok": !items.iter().any(|i| i["state"] == "todo"),
        "items": items,
    })
}

/// The items as a person reads them.
pub fn render(items: &[Item]) -> String {
    let mut out = String::new();
    for item in items {
        let mark = match item.state {
            State::Done => '✓',
            State::Todo => '✗',
            State::Unknown => '?',
        };
        out.push_str(&format!("  {mark} {}\n", item.what));
        if item.state != State::Done && !item.fix.is_empty() {
            out.push_str(&format!("      {}\n", item.fix));
        }
    }
    out
}

/// What `apply` has said is still to do, so that it is said once.
const SAID: &str = "highlevel/.cache/next.json";

/// What `apply` has told once and need never tell again.
const TOLD: &str = "highlevel/.cache/told.json";

/// Of the tips given, those never told in this project; they are
/// remembered as told.
pub fn untold(project: &Project, tips: &[String]) -> Vec<String> {
    let mut told: Vec<String> = project.read(TOLD).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let fresh: Vec<String> = tips.iter().filter(|s| !told.contains(s)).cloned().collect();
    if !fresh.is_empty() {
        told.extend(fresh.iter().cloned());
        let _ = project.write(TOLD, &serde_json::to_string_pretty(&told).unwrap_or_default());
    }
    fresh
}

/// Of the steps still to do, those `apply` has not said before. What it has
/// said is remembered, and a step done is forgotten, to be said again if it
/// is ever needed again.
pub fn unsaid(project: &Project, steps: &[String]) -> Vec<String> {
    let said: Vec<String> = project.read(SAID).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let fresh: Vec<String> = steps.iter().filter(|s| !said.contains(s)).cloned().collect();
    if said != steps {
        let _ = project.write(SAID, &serde_json::to_string_pretty(steps).unwrap_or_default());
    }
    fresh
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("highlevel-doctor-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (path, text) in files {
            let path = dir.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_kit_in_a_folder_is_found() {
        let none = folder("none", &[]);
        assert_eq!(detect(&none), None);
        let php = folder("php", &[("artisan", ""), ("resources/js/app.tsx", ""), ("resources/js/components/app-sidebar.tsx", ""), ("package.json", "{\"dependencies\": {\"@ui-sdk/react\": \"1\"}}")]);
        assert_eq!(detect(&php).unwrap().name, "the php-react kit");
        let plain = folder("plain", &[("artisan", "")]);
        assert_eq!(detect(&plain).unwrap(), Kit { lang: "php", name: "a Laravel app".into(), components: false });
        let go = folder("go", &[("go.mod", "module app\n\nrequire go.laravel.com v0.2.0\n"), ("resources/js/app.tsx", ""), ("package.json", "\"@ui-sdk/react\"")]);
        assert_eq!(detect(&go).unwrap().name, "the go-react kit");
        let rust = folder("rust", &[("Cargo.toml", "[dependencies]\nlaravel-rust = \"0.2\"\n")]);
        assert_eq!(detect(&rust).unwrap(), Kit { lang: "rust", name: "a Laravel for Rust app".into(), components: false });
        for dir in [none, php, plain, go, rust] {
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn the_trait_is_added_to_the_line_the_class_has() {
        let user = "class User extends Authenticatable\n{\n    /** @use HasFactory<UserFactory> */\n    use HasFactory, Notifiable;\n";
        assert!(tokens_fix(user).contains("make the class's `use HasFactory, Notifiable;` read `use HasApiTokens, HasFactory, Notifiable;`"), "{}", tokens_fix(user));
    }

    /// app/Models/User.php as the php-react kit has it.
    const KIT_USER: &str = r#"<?php

namespace App\Models;

use Database\Factories\UserFactory;
use Illuminate\Contracts\Auth\MustVerifyEmail;
use Illuminate\Database\Eloquent\Attributes\Fillable;
use Illuminate\Database\Eloquent\Attributes\Hidden;
use Illuminate\Database\Eloquent\Factories\HasFactory;
use Illuminate\Foundation\Auth\User as Authenticatable;
use Illuminate\Notifications\Notifiable;
use Illuminate\Support\Carbon;
use Laravel\Fortify\Contracts\PasskeyUser;
use Laravel\Fortify\PasskeyAuthenticatable;
use Laravel\Fortify\TwoFactorAuthenticatable;

/**
 * @property int $id
 * @property string $name
 */
#[Fillable(['name', 'email', 'password'])]
#[Hidden(['password', 'two_factor_secret', 'two_factor_recovery_codes', 'remember_token'])]
class User extends Authenticatable implements MustVerifyEmail, PasskeyUser
{
    /** @use HasFactory<UserFactory> */
    use HasFactory, Notifiable, PasskeyAuthenticatable, TwoFactorAuthenticatable;

    protected function casts(): array
    {
        return ['password' => 'hashed'];
    }
}
"#;

    #[test]
    fn the_kits_user_is_given_tokens_as_doctor_says_and_no_other_is_guessed_at() {
        // The kit's file: the import last among the others, in their order, and the trait first on its line.
        let edited = with_tokens(KIT_USER).unwrap();
        let expected = KIT_USER
            .replace("use Laravel\\Fortify\\TwoFactorAuthenticatable;\n", "use Laravel\\Fortify\\TwoFactorAuthenticatable;\nuse Laravel\\Sanctum\\HasApiTokens;\n")
            .replace("    use HasFactory, Notifiable,", "    use HasApiTokens, HasFactory, Notifiable,");
        assert_eq!(edited, expected);
        // As doctor says it, and done once it is.
        assert!(tokens_fix(KIT_USER).ends_with("read `use HasApiTokens, HasFactory, Notifiable, PasskeyAuthenticatable, TwoFactorAuthenticatable;`."));
        let project = Project { root: folder("tokens", &[("app/Models/User.php", &edited)]) };
        let mut app = AppManifest::default();
        app.apis.push(crate::app::ApiInfo { version: "v1".into(), auth: "token".into(), register: false });
        let mut out = Vec::new();
        php(&project, &app, Some("APP_KEY=x"), &mut out);
        assert!(!out.iter().any(|i| i.key == "php.tokens"), "{out:?}");
        std::fs::remove_dir_all(&project.root).unwrap();

        // Already edited: nothing to do.
        assert_eq!(with_tokens(&edited), None);
        // Among imports that sort after it, it goes before them.
        let before = "<?php\n\nuse App\\A;\nuse Zeta\\Z;\n\nclass User extends Authenticatable\n{\n    use HasFactory;\n}";
        assert_eq!(with_tokens(before).unwrap(), "<?php\n\nuse App\\A;\nuse Laravel\\Sanctum\\HasApiTokens;\nuse Zeta\\Z;\n\nclass User extends Authenticatable\n{\n    use HasApiTokens, HasFactory;\n}");

        // Not as the kit has it: left to the person, with doctor's lines.
        let two_lines = KIT_USER.replace("    use HasFactory, Notifiable, PasskeyAuthenticatable, TwoFactorAuthenticatable;", "    use HasFactory;\n    use Notifiable;");
        let no_traits = KIT_USER.replace("    use HasFactory, Notifiable, PasskeyAuthenticatable, TwoFactorAuthenticatable;\n", "");
        let no_imports = "<?php\n\nnamespace App\\Models;\n\nclass User\n{\n    use HasFactory;\n}\n";
        let split_imports = KIT_USER.replace("use Illuminate\\Support\\Carbon;\n", "\n// ours\nuse Illuminate\\Support\\Carbon;\n");
        let other_class = KIT_USER.replace("class User extends", "class Member extends");
        let conflicts = KIT_USER.replace("TwoFactorAuthenticatable;\n\n    protected", "TwoFactorAuthenticatable {\n        HasFactory::factory insteadof Notifiable;\n    }\n\n    protected");
        for (what, text) in [("two lines of traits", two_lines.as_str()), ("none", &no_traits), ("no imports", no_imports), ("imports apart", &split_imports), ("no User", &other_class), ("a block", &conflicts)] {
            assert_eq!(with_tokens(text), None, "{what}");
        }
    }

    #[test]
    fn versions_are_compared_by_their_numbers() {
        assert!(at_least("8.3.6", "8.3"));
        assert!(!at_least("8.2.27", "8.3"));
        assert!(at_least("go1.27.0", "1.27"));
        assert!(!at_least("go1.24.7", "1.27"));
        assert!(at_least("1.99", "1.99"));
        assert!(!at_least("1.97.0", "1.99"));
        assert!(at_least("v22.23.5", "18"));
        assert_eq!(php_constraint("{\"require\": {\"php\": \"^8.3\"}}").as_deref(), Some("8.3"));
        assert_eq!(php_constraint("{\"require\": {\"php\": \">=8.2 <9\"}}").as_deref(), Some("8.2"));
    }

    #[cfg(unix)]
    #[test]
    fn a_command_that_does_not_end_in_time_is_stopped_with_what_it_started() {
        let started = std::time::Instant::now();
        let mut slow = Command::new("sh");
        slow.args(["-c", "sleep 30 & sleep 30"]);
        assert!(matches!(within(slow, std::time::Duration::from_millis(200)), Ran::Late));
        assert!(started.elapsed() < std::time::Duration::from_secs(10));
        let mut quick = Command::new("sh");
        quick.args(["-c", "echo said; echo told >&2; exit 3"]);
        let Ran::Ended(out) = within(quick, std::time::Duration::from_secs(10)) else { panic!("it did not end") };
        assert_eq!((out.status.code(), out.stdout.as_slice(), out.stderr.as_slice()), (Some(3), &b"said\n"[..], &b"told\n"[..]));
    }

    #[test]
    fn env_values_are_read_by_key() {
        let env = "APP_KEY=\nDATABASE_URL=\"sqlite:database/database.sqlite\"\nDB_LOGS_URL=x";
        assert_eq!(env_value(Some(env), "DATABASE_URL"), Some("sqlite:database/database.sqlite"));
        assert!(!env_sets(Some(env), "APP_KEY"));
        assert!(env_sets(Some(env), "DB_LOGS_URL"));
        assert!(!env_sets(Some(env), "DB_LOGS"));
    }
}
