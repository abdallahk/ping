//! `highlevel new`: an app made from its language's starter kit, with its
//! entries, its pages and a first apply, ready to run.
//!
//! Each step is a command a person could type, printed before it runs, with
//! its output as it comes. A step that fails stops the rest: if the app's
//! folder was not made yet, what there is of it is removed; once it is, it is
//! kept, with a note of the steps done, so that running `new` again carries on
//! from the step that failed.
//!
//! A folder that holds Highlevel's entries and nothing else, as `new --bare`
//! and the console's wizard leave it, is made into the app around them: the
//! entries are set aside while the kit is made, then put back in it.
//!
//! Where the entries' policies name roles, the app's first admin is made
//! last, with `highlevel:user` and the email given with `--admin` or asked
//! for at a terminal, and `new` ends with how to sign in as them; without
//! an email, it ends with the command that makes one.

use crate::doctor;
use crate::gen::user_command;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

/// What `new` asks for.
pub struct Options {
    /// The folder the app's folder is made in.
    pub parent: PathBuf,
    pub name: String,
    pub lang: Option<String>,
    /// A copy of a kit to make the app from, in place of downloading one.
    pub from: Option<PathBuf>,
    pub pages: bool,
    /// The email of the first admin, or the first user where no role is named.
    pub admin: Option<String>,
}

/// The note a `new` that did not finish leaves in the app's folder.
const MARK: &str = ".highlevel-new.json";

#[derive(Serialize, Deserialize, Default)]
struct Progress {
    lang: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    from: Option<PathBuf>,
    pages: bool,
    /// The steps done, as they are shown.
    done: Vec<String>,
    /// The first admin's email, given or asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    admin: Option<String>,
}

/// What a step does.
enum Do {
    /// Make the app's folder with a program run in the folder above it.
    Make(Vec<String>),
    /// Make the app's folder as a copy of a kit.
    Copy(PathBuf),
    /// Run a program in the app's folder.
    Run(Vec<String>),
    /// Run a Composer script of the kit's, if it has one: what `create-project` runs.
    Script(&'static str),
    /// `.env` from `.env.example`, as the Laravel CLI makes it.
    Env,
    /// The app's key, unless `.env` has one.
    Key(Vec<String>),
    /// Highlevel itself, on the app.
    Highlevel(Vec<String>),
    /// An API and the pages on it, unless the entries have them.
    Pages,
    /// The app's migrations, once its settings name the app's database.
    Migrate(Vec<String>),
}

struct Step {
    /// As a person would type it.
    shown: String,
    what: Do,
}

fn step(what: Do) -> Step {
    let words = |args: &[String]| args.join(" ");
    let shown = match &what {
        Do::Make(args) | Do::Run(args) | Do::Key(args) | Do::Migrate(args) => words(args),
        Do::Copy(from) => format!("copy {}", from.display()),
        Do::Script(name) => format!("composer run-script {name}"),
        Do::Env => "cp .env.example .env".to_string(),
        Do::Highlevel(args) => format!("highlevel {}", words(args)),
        Do::Pages => "highlevel add api v1 && highlevel add ui".to_string(),
    };
    Step { shown, what }
}

/// Beside the entries in a folder that is no app: the files Highlevel wrote
/// there and left as they are, which `new` writes again into the app it
/// makes around them, as `apply --no-app` leaves the folder. `Err` names
/// the other files, each with why it is in the way. `None` where there are
/// no entries, or the folder is an app already.
pub fn beside_entries(root: &Path) -> Option<Result<Vec<String>, Vec<(String, &'static str)>>> {
    if !root.join("highlevel/app.json").is_file() || doctor::detect(root).is_some() {
        return None;
    }
    let (ours, theirs) = crate::project::Project { root: root.to_path_buf() }.written_here();
    Some(if theirs.is_empty() { Ok(ours) } else { Err(theirs) })
}

/// The files in the way, a few by name, for a refusal.
pub fn in_the_way(theirs: &[(String, &str)]) -> String {
    const SHOWN: usize = 6;
    let mut lines: Vec<String> = theirs.iter().take(SHOWN).map(|(path, why)| format!("  {path}   ({why})")).collect();
    if theirs.len() > SHOWN {
        lines.push(format!("  and {} more", theirs.len() - SHOWN));
    }
    lines.join("\n")
}

/// The language the entries in a folder are generated in first.
fn entries_lang(root: &Path) -> Option<String> {
    let app: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(root.join("highlevel/app.json")).ok()?).ok()?;
    app["targets"][0].as_str().map(String::from)
}

/// The command that makes the app around the entries in a folder that holds
/// nothing else, in their first language, run in the folder above it.
pub fn make_around(root: &Path, lang: &str) -> Option<String> {
    if !beside_entries(root).is_some_and(|beside| beside.is_ok()) || entries_lang(root).as_deref().unwrap_or("php") != lang {
        return None;
    }
    let name = root.canonicalize().ok()?.file_name()?.to_string_lossy().to_string();
    let plain = name.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    let name = if plain { name } else { format!("'{}'", name.replace('\'', "'\\''")) };
    Some(format!("highlevel new {name}"))
}

/// How to make the app when the entries share their folder with other files:
/// a copy of them on their own, which `new` makes the app around.
pub fn make_from_copy(root: &Path, lang: &str) -> String {
    let order = match entries_lang(root) {
        Some(first) if first != lang => format!(", and put `{lang}` first in the copy's targets"),
        _ => String::new(),
    };
    format!(
        "Copy highlevel/ into an empty folder, leaving out its state/ folder{order}, then run `highlevel new <folder>` in the folder above it: that makes the app from the {} kit around the entries.",
        crate::doctor::kit_name(lang)
    )
}

/// How to make the entries in a folder generated in another language first:
/// with one target, swap it; with more, put the language first.
fn retarget(root: &Path, theirs: &str, lang: &str) -> String {
    let app: serde_json::Value = std::fs::read_to_string(root.join("highlevel/app.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let targets = app["targets"].as_array().map_or(1, Vec::len);
    if targets <= 1 {
        format!(
            "make {lang} their target first, with `highlevel target add {lang}` and `highlevel target remove {theirs}` in {}",
            root.display()
        )
    } else {
        format!("put `{lang}` first in their targets")
    }
}

/// What a `new` that did not finish was begun as, in its flags' words.
fn begun(progress: &Progress) -> String {
    let mut out = format!("a {} app", progress.lang);
    if let Some(from) = &progress.from {
        out.push_str(&format!(" from {}", from.display()));
    }
    if !progress.pages {
        out.push_str(" without pages");
    }
    out
}

fn args(words: &[&str]) -> Vec<String> {
    words.iter().map(|w| w.to_string()).collect()
}

/// The steps that make an app of a language, from the kit's own source or a copy of it.
fn steps(lang: &str, name: &str, from: Option<&Path>, pages: bool) -> Vec<Step> {
    let mut out = Vec::new();
    let migrate = |command: &[&str]| step(Do::Migrate(args(command)));
    match (lang, from) {
        ("php", None) => {
            // What `laravel new --react` runs, then the UI SDK's files over the kit's.
            out.push(step(Do::Make(args(&["composer", "create-project", "--no-interaction", "--stability=dev", "laravel/react-starter-kit", name]))));
            out.push(step(Do::Run(args(&["npx", "--yes", "shadcn", "add", "shadcn/laravel-starter-kits/php-react", "--yes", "--overwrite"]))));
        }
        ("php", Some(kit)) => {
            out.push(step(Do::Copy(kit.to_path_buf())));
            out.push(step(Do::Run(args(&["composer", "install", "--no-interaction"]))));
            // What `create-project` would have run: .env, the key, the database.
            out.push(step(Do::Script("post-root-package-install")));
            out.push(step(Do::Script("post-create-project-cmd")));
        }
        (_, None) => {
            out.push(step(Do::Make(args(&["laravel", "new", name, &format!("--{lang}")]))));
            out.push(step(Do::Run(args(&["npx", "--yes", "shadcn", "add", &format!("shadcn/laravel-starter-kits/{}", doctor::kit_name(lang)), "--yes", "--overwrite"]))));
        }
        (_, Some(kit)) => {
            out.push(step(Do::Copy(kit.to_path_buf())));
            out.push(step(Do::Env));
        }
    }
    out.push(step(Do::Run(args(&["npm", "install"]))));
    out.push(step(Do::Highlevel(args(&["init", "--lang", lang]))));
    if pages {
        out.push(step(Do::Pages));
    }
    out.push(step(Do::Highlevel(args(&["apply"]))));
    match lang {
        "go" => {
            // The generated code imports the SQLite driver, which go.mod lists once tidied.
            out.push(step(Do::Run(args(&["go", "mod", "tidy"]))));
            out.push(step(Do::Key(args(&["go", "run", ".", "key:generate"]))));
            out.push(migrate(&["go", "run", ".", "migrate"]));
        }
        "rust" => {
            out.push(step(Do::Key(args(&["cargo", "run", "--", "key:generate"]))));
            out.push(migrate(&["cargo", "run", "--", "migrate"]));
        }
        _ => out.push(migrate(&["php", "artisan", "migrate", "--no-interaction"])),
    }
    out.push(step(Do::Run(args(&["npm", "run", "build"]))));
    out
}

/// Whether a program can be started at all.
fn found(program: &str) -> bool {
    let arg = if program == "go" { "version" } else { "--version" };
    !matches!(
        Command::new(program).arg(arg).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound
    )
}

fn install_hint(program: &str) -> &'static str {
    match program {
        "composer" => "Composer: https://getcomposer.org/download/",
        "php" => "PHP 8.3 or later: https://www.php.net/downloads",
        "npm" | "npx" => "Node.js, with npm: https://nodejs.org/en/download",
        "go" => "Go 1.27 or later: https://go.dev/dl/",
        "cargo" => "Rust, with rustup: https://rustup.rs",
        "laravel" => "the Laravel CLI: `curl -fsSL https://laravel.com/install.sh | sh`",
        _ => "it",
    }
}

/// Whether `laravel` is the Laravel CLI that makes Go and Rust apps, not
/// the older Composer installer of the same name.
fn laravel_cli() -> Result<(), String> {
    let out = Command::new("laravel").arg("--version").stdin(Stdio::null()).output();
    match out {
        Ok(out) if String::from_utf8_lossy(&out.stdout).trim_start().starts_with("Laravel CLI") => Ok(()),
        Ok(out) => Err(format!("`laravel` here is not the Laravel CLI that makes Go and Rust apps (it says: {})", String::from_utf8_lossy(&out.stdout).trim())),
        Err(_) => Err("the Laravel CLI is not installed".to_string()),
    }
}

/// Copy a kit, leaving out what is installed or built from it, its history and its secrets.
fn copy(from: &Path, to: &Path, top: bool) -> std::io::Result<()> {
    const LEFT: [&str; 6] = [".git", "vendor", "node_modules", "target", ".env", MARK];
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        if top && LEFT.iter().any(|left| name == *left) {
            continue;
        }
        let kind = entry.file_type()?;
        if kind.is_dir() {
            copy(&entry.path(), &to.join(&name), false)?;
        } else if kind.is_file() {
            std::fs::copy(entry.path(), to.join(&name))?;
        } else if kind.is_symlink() {
            #[cfg(unix)]
            std::os::unix::fs::symlink(std::fs::read_link(entry.path())?, to.join(&name))?;
        }
    }
    Ok(())
}

/// Move files from one folder to the same places under another, making the
/// folders they go in.
fn move_files(from: &Path, to: &Path, files: &[String]) -> std::io::Result<()> {
    for file in files {
        let target = to.join(file);
        if let Some(dir) = target.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::rename(from.join(file), &target)?;
    }
    Ok(())
}

fn env_value(root: &Path, key: &str) -> Option<String> {
    let env = std::fs::read_to_string(root.join(".env")).ok()?;
    env.lines().find_map(|line| line.trim().strip_prefix(key)?.strip_prefix('=').map(|v| v.trim().trim_matches('"').to_string())).filter(|v| !v.is_empty())
}

/// What became of a step.
enum Outcome {
    Done,
    /// Not needed, and why.
    Skipped(String),
    Failed(String),
}

fn program(words: &[String], dir: &Path) -> Outcome {
    program_with(words, dir, &[])
}

fn program_with(words: &[String], dir: &Path, vars: &[(&str, String)]) -> Outcome {
    match Command::new(&words[0]).args(&words[1..]).current_dir(dir).envs(vars.iter().map(|(k, v)| (k, v))).status() {
        Ok(status) if status.success() => Outcome::Done,
        Ok(status) => Outcome::Failed(format!("`{}` failed ({status}); its output is above.", words.join(" "))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Outcome::Failed(format!("`{}` was not found: install {}.", words[0], install_hint(&words[0]))),
        Err(e) => Outcome::Failed(format!("`{}` could not be started: {e}", words[0])),
    }
}

/// Set for the `apply` that `new` runs: the commands `new` runs after it,
/// one to a line. That apply's `Next:` lines leave them out.
pub const RUNS_NEXT: &str = "HIGHLEVEL_NEW_RUNS_NEXT";

/// Whether a line names, in backticks, a command that is about to run:
/// `php artisan migrate` is, when `php artisan migrate --no-interaction` is.
pub fn runs_next(line: &str, ahead: &[String]) -> bool {
    line.split('`').skip(1).step_by(2).any(|named| {
        let named = named.trim();
        !named.is_empty() && ahead.iter().any(|command| command == named || command.starts_with(&format!("{named} -")))
    })
}

/// Highlevel itself, in the app's folder. `ahead` is what `new` runs after it.
fn highlevel(root: &Path, words: &[String], ahead: &[String]) -> Outcome {
    match std::env::current_exe() {
        Ok(exe) => {
            // Run in the app's folder, which `-C .` names wherever `new` was run.
            let mut all = vec![exe.to_string_lossy().to_string(), "-C".into(), ".".into()];
            all.extend(words.iter().cloned());
            let vars = if ahead.is_empty() { Vec::new() } else { vec![(RUNS_NEXT, ahead.join("\n"))] };
            match program_with(&all, root, &vars) {
                Outcome::Failed(_) => Outcome::Failed(format!("`highlevel {}` failed; what it said is above.", words.join(" "))),
                other => other,
            }
        }
        Err(e) => Outcome::Failed(format!("cannot start highlevel: {e}")),
    }
}

/// Carry out a step. `ahead` is the programs the steps after it run.
fn perform(step: &Step, parent: &Path, root: &Path, lang: &str, ahead: &[String]) -> Outcome {
    match &step.what {
        Do::Make(words) => program(words, parent),
        Do::Copy(from) => match copy(from, root, true) {
            Ok(()) => Outcome::Done,
            Err(e) => Outcome::Failed(format!("could not copy {}: {e}", from.display())),
        },
        Do::Run(words) => program(words, root),
        Do::Script(name) => {
            let composer: serde_json::Value = std::fs::read_to_string(root.join("composer.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
            if composer["scripts"][*name].is_null() {
                return Outcome::Skipped(format!("the kit has no `{name}` script"));
            }
            program(&args(&["composer", "run-script", name, "--no-interaction"]), root)
        }
        Do::Env => {
            if root.join(".env").exists() {
                return Outcome::Skipped(".env is there already".into());
            }
            match std::fs::copy(root.join(".env.example"), root.join(".env")) {
                Ok(_) => Outcome::Done,
                Err(e) => Outcome::Failed(format!("could not copy .env.example to .env: {e}")),
            }
        }
        Do::Key(words) => {
            if env_value(root, "APP_KEY").is_some() {
                return Outcome::Skipped(".env has a key already".into());
            }
            program(words, root)
        }
        Do::Highlevel(words) => {
            if words[0] == "init" && root.join("highlevel/app.json").is_file() {
                return Outcome::Skipped("highlevel/app.json is there already".into());
            }
            highlevel(root, words, ahead)
        }
        Do::Pages => {
            let app = std::fs::read_to_string(root.join("highlevel/app.json")).unwrap_or_default();
            if !app.contains("\"apis\"") {
                if let Outcome::Failed(why) = highlevel(root, &args(&["add", "api", "v1"]), &[]) {
                    return Outcome::Failed(why);
                }
            }
            if root.join("highlevel/ui.json").is_file() {
                return Outcome::Done;
            }
            highlevel(root, &args(&["add", "ui"]), &[])
        }
        Do::Migrate(words) => {
            if lang != "php" {
                let app = std::fs::read_to_string(root.join("highlevel/app.json")).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).unwrap_or_default();
                let default = app["connections"]["default"].as_str().unwrap_or("sqlite").to_string();
                let scheme = match default.as_str() {
                    "sqlite" => "sqlite:",
                    "mysql" | "mariadb" => "mysql://",
                    _ => "postgres://",
                };
                if !env_value(root, "DATABASE_URL").is_some_and(|url| url.starts_with(scheme)) {
                    return Outcome::Skipped(format!("DATABASE_URL in .env is not a {default} database yet, as the app's default connection is"));
                }
            }
            program(words, root)
        }
    }
}

fn elapsed(start: Instant) -> String {
    let secs = start.elapsed().as_secs();
    if secs < 60 {
        format!("{secs}s")
    } else {
        format!("{}m {:02}s", secs / 60, secs % 60)
    }
}

/// Make the app. `todo` gives the steps the app still needs once made, as `doctor` finds them.
pub fn run(opts: &Options, todo: impl Fn(&Path, &str) -> Vec<String>) -> Result<(), String> {
    if let Some(email) = opts.admin.as_deref().filter(|e| !crate::dry::users::is_email(e)) {
        return Err(format!("`{email}` is not an email address: --admin takes the email of the app's first admin. Nothing was made."));
    }
    let root = opts.parent.join(&opts.name);
    let shown = root.display().to_string();
    let mark = root.join(MARK);
    // The entries of a folder that is no app yet, set aside while the kit is
    // made, with the files Highlevel wrote beside them (`apply --no-app`).
    let mut aside: Option<PathBuf> = None;
    let mut written: Vec<String> = Vec::new();
    let mut progress = if root.exists() {
        let carried = std::fs::read_to_string(&mark).ok().and_then(|t| serde_json::from_str::<Progress>(&t).ok());
        let beside = if carried.is_none() { beside_entries(&root) } else { None };
        if let Some(Ok(ours)) = beside {
            let theirs = entries_lang(&root).unwrap_or_else(|| "php".into());
            if let Some(lang) = opts.lang.as_ref().filter(|l| **l != theirs) {
                return Err(format!(
                    "the entries in {shown} are generated in {theirs} first (`targets` in highlevel/app.json), not in {lang}. Leave out --lang to make a {theirs} app around them, or {}. Nothing was made.",
                    retarget(&root, &theirs, lang)
                ));
            }
            aside = Some(opts.parent.join(format!(".highlevel-new-{}", opts.name)));
            written = ours;
            Progress { lang: theirs, from: opts.from.clone(), pages: opts.pages, done: Vec::new(), admin: None }
        } else if let Some(Err(theirs)) = beside {
            return Err(format!(
                "{shown} holds Highlevel's entries and, beside them, files Highlevel did not write or that were changed since it wrote them:\n{}\n`new` makes the app around the entries only where nothing else would be lost. Move these out of {shown}, or delete them, and run `highlevel new {}` again. Nothing was made.",
                in_the_way(&theirs),
                opts.name
            ));
        } else if let Some(progress) = carried {
            // It carries on as it was begun: a flag that would make another app is refused, not dropped.
            let mut differs = Vec::new();
            if let Some(lang) = opts.lang.as_ref().filter(|l| **l != progress.lang) {
                differs.push(format!("--lang {lang}"));
            }
            // The same kit, however its path was written.
            let same = |a: &PathBuf, b: &PathBuf| a == b || a.canonicalize().ok().zip(b.canonicalize().ok()).is_some_and(|(a, b)| a == b);
            if let Some(from) = opts.from.as_ref().filter(|f| !progress.from.as_ref().is_some_and(|p| same(p, f))) {
                differs.push(format!("--from {}", from.display()));
            }
            if !opts.pages && progress.pages {
                differs.push("--no-pages".to_string());
            }
            if !differs.is_empty() {
                return Err(format!(
                    "{shown} was begun as {}, and `highlevel new` carries on as it was begun, so it cannot take {} now. \
                     Run `highlevel new {}` to carry on, or remove {shown} to start again. Nothing was changed.",
                    begun(&progress),
                    differs.join(" or "),
                    opts.name
                ));
            }
            println!("Carrying on with {shown} where `highlevel new` stopped: {} of its steps are done.", progress.done.len());
            progress
        } else {
            let next = if root.join("highlevel/app.json").is_file() {
                format!("It is a Highlevel app already: `cd {shown} && highlevel doctor` says what it still needs.")
            } else if doctor::detect(&root).is_some() {
                format!("It holds an app: `cd {shown} && highlevel init` adds Highlevel's entries to it.")
            } else {
                "Pick another name, or remove it first.".to_string()
            };
            return Err(format!("{shown} already exists. {next}"));
        }
    } else {
        let lang = match (&opts.lang, &opts.from) {
            (Some(lang), _) => lang.clone(),
            (None, Some(from)) => doctor::detect(from).map(|k| k.lang.to_string()).unwrap_or_else(|| "php".into()),
            (None, None) => "php".into(),
        };
        Progress { lang, from: opts.from.clone(), pages: opts.pages, done: Vec::new(), admin: None }
    };
    let lang = progress.lang.clone();
    if !crate::check::LANGUAGES.contains(&lang.as_str()) {
        return Err(format!("`{lang}` is not a language Highlevel knows. Use php, go or rust."));
    }
    if let Some(from) = &progress.from {
        match doctor::detect(from) {
            Some(kit) if kit.lang == lang => {}
            // The language came from the entries, not from --lang: they are what would change.
            Some(kit) if opts.lang.is_none() && aside.is_some() => {
                return Err(format!(
                    "{} holds {}, a {} app, but the entries in {shown} are generated in {lang} first (`targets` in highlevel/app.json). To make a {} app around them, {}; or give a copy of the {} kit. Nothing was made.",
                    from.display(),
                    kit.name,
                    kit.lang,
                    kit.lang,
                    retarget(&root, &lang, kit.lang),
                    doctor::kit_name(&lang)
                ))
            }
            Some(kit) => return Err(format!("{} holds {}, a {} app, not a {lang} one. Leave out --lang, or give a copy of the {} kit.", from.display(), kit.name, kit.lang, doctor::kit_name(&lang))),
            None => return Err(format!("{} holds no Laravel, Go or Rust app to make the new app from. Give a copy of a starter kit, such as {}.", from.display(), doctor::kit_name(&lang))),
        }
    }
    let plan = steps(&lang, &opts.name, progress.from.as_deref(), progress.pages);

    // Every program the steps run is there, before anything is made.
    if progress.done.is_empty() {
        let mut needed: Vec<&str> = Vec::new();
        for s in &plan {
            if let Do::Make(words) | Do::Run(words) | Do::Key(words) | Do::Migrate(words) = &s.what {
                if !needed.contains(&words[0].as_str()) {
                    needed.push(&words[0]);
                }
            }
        }
        if lang == "php" && progress.from.is_some() {
            needed.push("composer");
        }
        let missing: Vec<&str> = needed.iter().copied().filter(|p| *p != "laravel" && !found(p)).collect();
        if !missing.is_empty() {
            let list: Vec<String> = missing.iter().map(|p| format!("  {p}: install {}", install_hint(p))).collect();
            return Err(format!("these programs are needed to make a {lang} app, and are not installed:\n{}\nNothing was made.", list.join("\n")));
        }
        if needed.contains(&"laravel") {
            if let Err(why) = laravel_cli() {
                return Err(format!(
                    "{lang} apps are made by the Laravel CLI (`laravel new {} --{lang}`), and {why}. Install it with `curl -fsSL https://laravel.com/install.sh | sh`, or make the app from a copy of the {} kit: `highlevel new {} --lang {lang} --from <path>`. Nothing was made.",
                    opts.name,
                    doctor::kit_name(&lang),
                    opts.name
                ));
            }
        }
    }

    // The first admin's email, asked for before the steps, which take minutes.
    if let Some(email) = opts.admin.clone() {
        progress.admin = Some(email);
    } else if progress.admin.is_none() {
        progress.admin = ask_admin(&root);
    }

    // The kit's installer wants a folder of its own: the entries wait beside
    // it, and so does the code Highlevel wrote with them, until the kit is made.
    if let Some(aside) = &aside {
        let held = aside.join("highlevel");
        let set_aside = std::fs::create_dir_all(aside).and_then(|()| std::fs::rename(root.join("highlevel"), &held));
        if let Err(e) = set_aside {
            let _ = std::fs::remove_dir(aside);
            return Err(format!("could not set the entries in {shown}/highlevel aside while the kit is made: {e}. Nothing was made."));
        }
        let moved = move_files(&root, &aside.join("written"), &written);
        if let Err(e) = moved.and_then(|()| std::fs::remove_dir_all(&root)) {
            let _ = move_files(&aside.join("written"), &root, &written);
            let _ = std::fs::rename(&held, root.join("highlevel"));
            let _ = std::fs::remove_dir_all(aside.join("written"));
            let _ = std::fs::remove_dir(aside);
            return Err(format!("could not make room for the kit in {shown}: {e}. Nothing was made."));
        }
        println!("Making the app around the entries in {shown}: they wait in {} while the kit is made.", held.display());
        if !written.is_empty() {
            println!("So do the {} files Highlevel wrote beside them with no app: `highlevel apply` writes them again, into the app.", written.len());
        }
    }
    // The entries back in the app's folder, whether the kit was made or not.
    // Once it is made, the code written with no app and the state that
    // describes it are let go of: the app is applied afresh.
    let put_back = |aside: &Path, made: bool| -> Result<(), String> {
        let held = aside.join("highlevel");
        let kept = aside.join("written");
        if made {
            let _ = std::fs::remove_dir_all(held.join("state"));
            let _ = std::fs::remove_dir_all(&kept);
        } else {
            move_files(&kept, &root, &written)
                .map_err(|e| format!("could not put back the files Highlevel wrote ({e}): they are in {}; move them into {shown}.", kept.display()))?;
            let _ = std::fs::remove_dir_all(&kept);
        }
        std::fs::create_dir_all(&root)
            .and_then(|()| std::fs::rename(&held, root.join("highlevel")))
            .map_err(|e| format!("could not put the entries back ({e}): they are in {}; move that folder into {shown}.", held.display()))?;
        let _ = std::fs::remove_dir(aside);
        Ok(())
    };

    // Ctrl-C stops the step that runs; what it leaves is dealt with as for any step that fails.
    let stopped = Arc::new(AtomicBool::new(false));
    {
        let stopped = stopped.clone();
        let _ = ctrlc::set_handler(move || stopped.store(true, Ordering::SeqCst));
    }
    let start = Instant::now();
    let save = |progress: &Progress| {
        if root.is_dir() {
            let _ = std::fs::write(&mark, serde_json::to_string_pretty(progress).unwrap_or_default());
        }
    };
    // A step put off until the user has done theirs: said again at the end, after it.
    let mut later: Vec<String> = Vec::new();
    let mut unmigrated = false;
    for (i, s) in plan.iter().enumerate() {
        if progress.done.contains(&s.shown) {
            continue;
        }
        println!("\n==> {}", s.shown);
        // What runs after this step: its own `Next:` lines need not say it.
        let ahead: Vec<String> = plan[i + 1..].iter().filter(|s| matches!(s.what, Do::Run(_) | Do::Key(_) | Do::Migrate(_))).map(|s| s.shown.clone()).collect();
        let outcome = if stopped.load(Ordering::SeqCst) { Outcome::Failed("stopped.".into()) } else { perform(s, &opts.parent, &root, &lang, &ahead) };
        let outcome = if stopped.load(Ordering::SeqCst) { Outcome::Failed("stopped.".into()) } else { outcome };
        let makes = matches!(s.what, Do::Make(_) | Do::Copy(_));
        match outcome {
            Outcome::Done => {
                if let (true, Some(aside)) = (makes, aside.take()) {
                    put_back(&aside, true)?;
                    println!("    (the entries are back in {shown}/highlevel)");
                }
            }
            Outcome::Skipped(why) => {
                println!("    (skipped: {why})");
                if matches!(s.what, Do::Migrate(_)) {
                    unmigrated = true;
                    later.push(format!("Then run `{}` to make the database's tables.", s.shown));
                }
            }
            Outcome::Failed(why) => {
                if makes {
                    let removed = root.exists() && std::fs::remove_dir_all(&root).is_ok();
                    let mut left = if removed { format!("\nRemoved {shown} again: it held only part of the kit.") } else { String::new() };
                    if let Some(aside) = &aside {
                        match put_back(aside, false) {
                            Ok(()) => left = format!("\nThe entries are back in {shown}/highlevel, as they were."),
                            Err(e) => left.push_str(&format!("\n{e}")),
                        }
                    }
                    return Err(format!("{why}{left}\nOnce the cause is fixed, run `highlevel new {}{}` again.", opts.name, flags(opts)));
                }
                save(&progress);
                return Err(format!(
                    "{why}\n{shown} holds the app as far as it got: {} of {} steps are done, and `{}` is next.\nOnce the cause is fixed, run `highlevel new {}` again to carry on from there, or remove {shown} to start over.",
                    progress.done.len(),
                    plan.len(),
                    s.shown,
                    opts.name,
                ));
            }
        }
        progress.done.push(s.shown.clone());
        save(&progress);
    }
    let _ = std::fs::remove_file(&mark);
    let sign_in = first_admin(&root, &lang, progress.admin.as_deref(), unmigrated);

    let kit = doctor::detect(&root).map(|k| k.name).unwrap_or_else(|| format!("the {} kit", doctor::kit_name(&lang)));
    let pages = if progress.pages { " and the pages on" } else { "" };
    println!("\nMade {shown} from {kit}, with its entries in {}{pages}, in {}.", root.join("highlevel").display(), elapsed(start));
    let mut left = todo(&root, &lang);
    if !left.is_empty() {
        left.extend(later);
        println!("\nStill to do (`highlevel doctor` checks these again):");
        for line in &left {
            println!("  - {line}");
        }
    }
    println!("\nTo see the app:");
    println!("  cd {shown}");
    match lang.as_str() {
        "php" => {
            println!("  highlevel dev       # the app, a queue worker and the scheduler, applying each change to the entries");
            println!("Then open http://127.0.0.1:8000. The console is at http://127.0.0.1:7878, and `npm run dev` in a second terminal rebuilds the pages as they change.");
        }
        _ => {
            println!("  npm run dev         # the app, a queue worker and Vite (or `laravel dev`)");
            println!("Then open http://127.0.0.1:8000. `highlevel console` in a second terminal serves the console at http://127.0.0.1:7878.");
            println!("`{}` runs the app alone, with no queue worker or Vite.", doctor::app_command(&lang, "serve"));
        }
    }
    for line in sign_in {
        println!("{line}");
    }
    Ok(())
}

/// Where the app runs, as `dev` and the kits serve it.
const ADDRESS: &str = "http://127.0.0.1:8000";

/// The app's entries in its folder, where they can be read.
fn app_of(root: &Path) -> Option<crate::app::AppManifest> {
    let project = crate::project::Project::locate(Some(root)).ok()?;
    let (source, diags) = crate::source::load(&project.sources().ok()?);
    if !diags.is_empty() {
        return None;
    }
    crate::app::from_source(&source).ok()
}

/// Where a user signs in: the pages' sign-in (the PHP kit's own has one), or else the API's.
fn sign_in_at(app: &crate::app::AppManifest, lang: &str) -> Option<String> {
    if lang == "php" || app.ui.is_some() {
        return Some(format!("{ADDRESS}/login"));
    }
    let login = app.routes.iter().find(|r| r.controller == crate::app::AUTH_CONTROLLER && r.operation == "login")?;
    Some(format!("{} {ADDRESS}{}", login.method, login.path))
}

/// The first admin's email, asked for at a terminal where the entries in the
/// folder name roles; none where it is not asked or not given.
fn ask_admin(root: &Path) -> Option<String> {
    use std::io::{BufRead, IsTerminal, Write};
    if !(std::io::stdin().is_terminal() && std::io::stdout().is_terminal()) {
        return None;
    }
    let app = app_of(root)?;
    let role = user_command::admin_role(&app)?;
    println!("The app's policies name roles: {}. Its first admin is given the role {role}.", user_command::joined(&app.roles(), "and"));
    loop {
        print!("The first admin's email, to sign in with (Enter for none yet): ");
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        if std::io::stdin().lock().read_line(&mut line).ok()? == 0 {
            return None;
        }
        let email = line.trim();
        if email.is_empty() {
            return None;
        }
        if crate::dry::users::is_email(email) {
            return Some(email.to_string());
        }
        println!("`{email}` is not an email address.");
    }
}

/// Makes the first admin with the email given, where the policies name
/// roles (or a user with no role, where they name none), and gives the lines
/// that end `new`: how to sign in, with the password made at random, shown
/// this once; or, with no email, the command that makes one. It writes a
/// row to the app's database, and no file.
fn first_admin(root: &Path, lang: &str, email: Option<&str>, unmigrated: bool) -> Vec<String> {
    let Some(app) = app_of(root) else { return Vec::new() };
    let role = user_command::admin_role(&app);
    let mut command = user_command::run_in(lang);
    let at = sign_in_at(&app, lang);
    let role_arg = role.as_ref().map(|r| format!(" --role={r}")).unwrap_or_default();
    let Some(email) = email else {
        let shown = format!("{} <email>{role_arg}", command.join(" "));
        return match (&role, lang) {
            (Some(_), _) => vec![
                format!("\nThe app's policies name roles: {}. To make its first admin, run in the app's folder:", user_command::joined(&app.roles(), "and")),
                format!("  {shown}"),
                format!("It shows the password it makes, once.{}", at.map(|at| format!(" Sign in with it at {at}.")).unwrap_or_default()),
            ],
            // Go's and Rust's pages have no sign-up.
            (None, "go" | "rust") if app.ui.is_some() => vec![
                "\nThe pages have no sign-up. To make a user to sign in as, run in the app's folder:".to_string(),
                format!("  {shown}"),
                "It shows the password it makes, once.".to_string(),
            ],
            _ => Vec::new(),
        };
    };
    let who = if role.is_some() { "the first admin" } else { "a user to sign in as" };
    command.push(email.to_string());
    command.extend(role.as_ref().map(|r| format!("--role={r}")));
    let shown = command.join(" ");
    if unmigrated {
        return vec![format!("\nOnce the database's tables are made, make {who}:"), format!("  {shown}")];
    }
    println!("\n==> {shown}");
    let ran = Command::new(&command[0]).args(&command[1..]).current_dir(root).stdin(Stdio::null()).stderr(Stdio::inherit()).output();
    let said = ran.as_ref().map(|out| String::from_utf8_lossy(&out.stdout).to_string()).unwrap_or_default();
    // What it said, but the password, which comes once, at the end.
    for line in said.lines().filter(|l| !l.starts_with(user_command::RANDOM_SAID) && *l != user_command::SHOWN_ONCE) {
        println!("{line}");
    }
    match ran {
        Ok(out) if out.status.success() => {}
        Ok(_) => return vec![format!("\nThe command above failed, so {who} was not made. Once the cause is fixed, run in the app's folder:"), format!("  {shown}")],
        Err(e) => return vec![format!("\n`{}` could not be started ({e}), so {who} was not made. Run in the app's folder:", command[0]), format!("  {shown}")],
    }
    let password = match user_command::password_said(&said) {
        Some(password) => format!("{password}   (shown this once: `{} {email} --password=<another>` sets another)", user_command::run_in(lang).join(" ")),
        None => "the one it had: the user was there already".to_string(),
    };
    let mut lines = vec![format!("\nTo sign in as {who}:")];
    lines.extend(at.map(|at| format!("  at        {at}")));
    lines.push(format!("  email     {email}"));
    lines.push(format!("  password  {password}"));
    lines
}

/// The flags to give `new` again after a step that makes the folder failed.
fn flags(opts: &Options) -> String {
    let mut out = String::new();
    if let Some(lang) = &opts.lang {
        out.push_str(&format!(" --lang {lang}"));
    }
    if let Some(from) = &opts.from {
        out.push_str(&format!(" --from {}", from.display()));
    }
    if !opts.pages {
        out.push_str(" --no-pages");
    }
    if let Some(admin) = &opts.admin {
        out.push_str(&format!(" --admin {admin}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_language_is_made_from_its_kit_then_applied_and_built() {
        let shown = |lang, from: Option<&Path>| steps(lang, "shop", from, true).into_iter().map(|s| s.shown).collect::<Vec<_>>();
        let php = shown("php", None);
        assert_eq!(php[0], "composer create-project --no-interaction --stability=dev laravel/react-starter-kit shop");
        assert_eq!(php[1], "npx --yes shadcn add shadcn/laravel-starter-kits/php-react --yes --overwrite");
        assert_eq!(php[php.len() - 3..], ["highlevel apply", "php artisan migrate --no-interaction", "npm run build"]);
        let go = shown("go", None);
        assert_eq!(go[0], "laravel new shop --go");
        assert!(go.contains(&"go mod tidy".to_string()));
        let rust = shown("rust", Some(Path::new("/kits/rust-react")));
        assert_eq!(rust[..2], ["copy /kits/rust-react", "cp .env.example .env"]);
        assert!(rust.contains(&"cargo run -- key:generate".to_string()));
        assert!(!shown("php", None).iter().any(|s| s.contains("--quiet")));
        let bare = steps("php", "shop", None, false).into_iter().map(|s| s.shown).collect::<Vec<_>>();
        assert!(!bare.iter().any(|s| s.contains("add ui")));
    }

    #[test]
    fn apply_in_new_leaves_out_what_new_runs_next() {
        let ahead: Vec<String> = ["go mod tidy", "go run . key:generate", "go run . migrate", "npm run build"].map(String::from).to_vec();
        assert!(runs_next("Run `go mod tidy`: go.mod does not list what the generated code imports yet.", &ahead));
        assert!(runs_next("Run `npm run build` to build the pages.", &ahead));
        assert!(runs_next("Run `go run . migrate` to apply the schema changes.", &ahead));
        assert!(!runs_next("Set `DATABASE_URL=sqlite://database/database.sqlite?mode=rwc` in .env.", &ahead));
        assert!(!runs_next("Run `highlevel conform --lang go` to hold the Go app to the dry runs.", &ahead));
        assert!(!runs_next("Run `go run .` to start it.", &ahead));
        // A command named without the flags `new` gives it.
        assert!(runs_next("Run `php artisan migrate` to apply the schema changes.", &["php artisan migrate --no-interaction".to_string()]));
        assert!(!runs_next("Run `php artisan migrate` to apply the schema changes.", &[]));
    }

    #[test]
    fn with_no_email_for_the_first_admin_new_ends_with_the_command_that_makes_one() {
        let shop = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/shop"));
        let lines = first_admin(shop, "go", None, false);
        assert_eq!(lines[0], "\nThe app's policies name roles: admin and staff. To make its first admin, run in the app's folder:");
        assert_eq!(lines[1], "  go run . highlevel:user <email> --role=admin");
        assert_eq!(lines[2], "It shows the password it makes, once. Sign in with it at http://127.0.0.1:8000/login.");
        // Before its tables are made, the command is put off: nothing is run.
        let lines = first_admin(shop, "rust", Some("ada@example.com"), true);
        assert_eq!(lines, ["\nOnce the database's tables are made, make the first admin:", "  cargo run -- highlevel:user ada@example.com --role=admin"]);
    }
}
