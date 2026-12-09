//! `highlevel new`: an app made from its language's starter kit, with its
//! entries, its pages and a first apply, ready to run.
//!
//! Each step is a command a person could type, printed before it runs, with
//! its output as it comes. A step that fails stops the rest: if the app's
//! folder was not made yet, what there is of it is removed; once it is, it is
//! kept, with a note of the steps done, so that running `new` again carries on
//! from the step that failed.
//!
//! A folder that is there already, empty or holding Highlevel's entries and
//! nothing else, as `init`, `new --bare` and the console's wizard leave it,
//! is made into the app where it is: the kit is made in `.highlevel-new/`,
//! inside it, under the folder's name, and moved up. The folder, a terminal
//! open in it, and the entries stay where they are, and nothing is written
//! outside it. `new` with no name makes the app so in the folder it is run in.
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
    /// Run in the app's folder itself, with no name: what is said says "this
    /// folder" and `highlevel new`, not its path and name.
    pub here: bool,
    pub lang: Option<String>,
    /// A copy of a kit to make the app from, in place of downloading one.
    pub from: Option<PathBuf>,
    pub pages: bool,
    /// The email of the first admin, or the first user where no role is named.
    pub admin: Option<String>,
}

/// The note a `new` that did not finish leaves in the app's folder.
const MARK: &str = ".highlevel-new.json";
/// Where the kit is made for a folder that is there already, inside it: a
/// kit's installer makes a folder of its own, which is then moved up.
const HOME: &str = ".highlevel-new";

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

/// How far a `new` that did not finish got in `root`: the steps done, all
/// of them, and the one next. None where no `new` was left part-way there.
pub struct Unfinished {
    pub done: usize,
    pub total: usize,
    pub next: String,
}

pub fn unfinished(root: &Path) -> Option<Unfinished> {
    let name = root.canonicalize().ok().and_then(|r| r.file_name().map(|n| n.to_string_lossy().to_string())).unwrap_or_default();
    let progress = match std::fs::read_to_string(root.join(MARK)) {
        Ok(text) => serde_json::from_str::<Progress>(&text).ok()?,
        // Stopped while the kit was made or moved in: nothing of it is done.
        Err(_) if root.join(HOME).is_dir() => {
            let lang = entries_lang(root).unwrap_or_else(|| "php".into());
            Progress { lang, from: None, pages: root.join(crate::project::DIR).join("ui.json").is_file(), done: Vec::new(), admin: None }
        }
        Err(_) => return None,
    };
    let plan = steps(&progress.lang, &name, progress.from.as_deref(), progress.pages);
    let next = plan.iter().find(|s| !progress.done.contains(&s.shown))?;
    Some(Unfinished { done: progress.done.len().min(plan.len()), total: plan.len(), next: next.shown.clone() })
}

/// What a step does.
enum Do {
    /// Make the app's folder with a program run in the folder above it (or,
    /// for a folder that is there already, in `.highlevel-new/` inside it).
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
    /// Laravel Sanctum, which issues the API's tokens, where the entries'
    /// API uses token auth and the app has no Sanctum yet.
    Sanctum(Vec<String>),
    /// The HasApiTokens trait on App\Models\User, where the API uses token
    /// auth, written in as the kit's file has its traits.
    Tokens,
    /// The database line of `.env` in Go and Rust, for the app's default
    /// connection: written where it is missing or the kit's placeholder.
    /// What is shown after "set".
    Database(&'static str),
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
        Do::Make(args) | Do::Run(args) | Do::Key(args) | Do::Migrate(args) | Do::Sanctum(args) => words(args),
        Do::Copy(from) => format!("copy {}", from.display()),
        Do::Script(name) => format!("composer run-script {name}"),
        Do::Env => "cp .env.example .env".to_string(),
        Do::Highlevel(args) => format!("highlevel {}", words(args)),
        Do::Pages => "highlevel add api v1 && highlevel add ui".to_string(),
        Do::Tokens => format!("add HasApiTokens to {USER}"),
        Do::Database(keys) => format!("set {keys} in .env"),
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
/// nothing else, in their first language, run in that folder: `highlevel new`,
/// with the folder named when it is not the one Highlevel was started in.
pub fn make_around(root: &Path, lang: &str) -> Option<String> {
    if !beside_entries(root).is_some_and(|beside| beside.is_ok()) || entries_lang(root).as_deref().unwrap_or("php") != lang {
        return None;
    }
    new_in(root).map(|(command, _)| command)
}

/// `highlevel new` as run in a folder, and whether that is the folder
/// Highlevel was started in; elsewhere, the command names it.
fn new_in(folder: &Path) -> Option<(String, bool)> {
    let folder = folder.canonicalize().ok()?;
    if std::env::current_dir().ok().and_then(|d| d.canonicalize().ok()).as_deref() == Some(folder.as_path()) {
        return Some(("highlevel new".to_string(), true));
    }
    let path = folder.display().to_string();
    let plain = path.chars().all(|c| c.is_ascii_alphanumeric() || "-_./\\:".contains(c));
    let path = if plain { path } else { format!("'{}'", path.replace('\'', "'\\''")) };
    Some((format!("highlevel -C {path} new"), false))
}

/// How to make the app when the entries share their folder with other files:
/// a copy of them on their own, which `new` makes the app around.
pub fn make_from_copy(root: &Path, lang: &str) -> String {
    let order = match entries_lang(root) {
        Some(first) if first != lang => format!(", and put `{lang}` first in the copy's targets"),
        _ => String::new(),
    };
    format!(
        "Copy highlevel/ into an empty folder, leaving out its state/ folder{order}, then run `highlevel new` in that folder: it makes the app from the {} kit around the entries.",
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
            // The settings that follow are written to `.env`: made here where
            // the Laravel CLI left none, and left alone where it made one.
            out.push(step(Do::Env));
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
    // What the entries ask of the app around the code, before it is written,
    // so that `apply` finds it done and does not ask for it.
    match lang {
        "php" => {
            out.push(step(Do::Sanctum(args(&["php", "artisan", "install:api", "--without-migration-prompt", "--no-interaction"]))));
            out.push(step(Do::Tokens));
        }
        "go" => out.push(step(Do::Database("DATABASE_URL"))),
        _ => out.push(step(Do::Database("DB_CONNECTION and DATABASE_URL"))),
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

/// Whether a program can be started at all. It is asked its version, and
/// one that does not answer in time is stopped: it was there to start.
fn found(program: &str) -> bool {
    let arg = if program == "go" { "version" } else { "--version" };
    let mut command = crate::setup::command(program);
    command.arg(arg).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    match command.spawn() {
        Err(e) => e.kind() != std::io::ErrorKind::NotFound,
        Ok(mut child) => {
            let started = std::time::Instant::now();
            while matches!(child.try_wait(), Ok(None)) && started.elapsed() < crate::setup::ASKED {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            if matches!(child.try_wait(), Ok(None)) {
                let _ = child.kill();
                let _ = child.wait();
            }
            true
        }
    }
}

fn install_hint(program: &str) -> &'static str {
    match program {
        "composer" => "Composer: https://getcomposer.org/download/",
        "php" => "PHP 8.3 or later: https://www.php.net/downloads",
        "npm" | "npx" => "Node.js, with npm: https://nodejs.org/en/download",
        "go" => "Go 1.21 or later: https://go.dev/dl/",
        "cargo" => "Rust, with rustup: https://rustup.rs",
        "laravel" => "the Laravel CLI: `curl -fsSL https://laravel.com/install.sh | sh` (on Windows, in PowerShell: `irm https://laravel.com/install.ps1 | iex`)",
        "pnpm" => "pnpm, which the starter kit's `shadcn add` installs packages with: `npm install -g pnpm`",
        _ => "it",
    }
}

/// The tool in Setup's list that a program the steps run comes with.
fn tool_key(program: &str) -> &str {
    match program {
        "npm" | "npx" => "node",
        "cargo" => "rust",
        other => other,
    }
}

/// Why a tool `new` needs will not do here (not installed, too old, or the
/// wrong one), with how to install one that will: None when it will do.
/// A program that runs but does not say its version is taken as it is.
pub(crate) fn lacking(key: &str, lang: &str) -> Option<String> {
    let tool = crate::setup::TOOLS.iter().find(|t| t.key == key)?;
    let name = tool.name;
    let why = if key == "laravel" {
        match crate::setup::laravel_cli() {
            Ok(_) => return None,
            Err(crate::setup::NoLaravelCli::Missing) => format!("The Laravel CLI makes {lang} apps (`laravel new <name> --{lang}`), and is not installed."),
            Err(crate::setup::NoLaravelCli::Other { at, said }) => {
                let install = crate::setup::recipe("laravel").map(|(command, _)| command).unwrap_or_default();
                return Some(format!(
                    "The Laravel CLI makes {lang} apps (`laravel new <name> --{lang}`), and {}. It goes in {}, where Highlevel finds it even when the other `laravel` comes first on your PATH. Install the Laravel CLI beside it with:\n      {install}",
                    crate::setup::other_laravel(&at, &said),
                    if cfg!(windows) { "%USERPROFILE%\\.laravel\\bin" } else { "~/.laravel/bin" }
                ));
            }
        }
    } else if key != "cc" && key != "rust" && !found(key) {
        format!("{name} ({}) is not installed.", tool.about)
    } else if key == "node" && !found("npm") {
        "npm, which installs the pages' packages, is not installed. It comes with Node.js from nodejs.org; a Node.js from a Linux system's packages may need its npm package too.".to_string()
    } else {
        match crate::setup::found(key) {
            (_, Some(problem)) => problem,
            (Some(have), None) if !crate::setup::at_least(&have, tool.need) => format!("{name} {have} is installed, and {} or later is needed.", tool.need),
            (None, None) if key == "rust" && !found("cargo") => format!("{name} ({}) is not installed.", tool.about),
            _ => return None,
        }
    };
    // A command short enough to read and copy, on a line of its own; else the tool's own page.
    Some(match crate::setup::recipe(key).filter(|(command, _)| command.len() <= 100) {
        Some((command, _)) => format!("{why} Install it with:\n      {command}"),
        None => format!("{why} Install it from {}.", tool.link),
    })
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

/// The files under a folder, as paths relative to it.
fn files_under(dir: &Path) -> Vec<String> {
    fn walk(dir: &Path, at: &str, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            let path = if at.is_empty() { name } else { format!("{at}/{name}") };
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => walk(&entry.path(), &path, out),
                Ok(_) => out.push(path),
                Err(_) => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, "", &mut out);
    out
}

/// What may be in a folder that `new` makes the app in: a repository's
/// history and the Finder's notes are kept, and nothing else may be there.
const KEPT: [&str; 2] = [".git", ".DS_Store"];

/// A few of what a folder holds, by name, for a person to see why it is
/// not empty: `notes.txt, src/ and 4 more`.
fn some_files(root: &Path) -> String {
    let mut names: Vec<String> = std::fs::read_dir(root)
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| !KEPT.iter().any(|k| e.file_name() == *k))
                .map(|e| format!("{}{}", e.file_name().to_string_lossy(), if e.path().is_dir() { "/" } else { "" }))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    let more = names.len().saturating_sub(3);
    names.truncate(3);
    let last = names.pop().unwrap_or_default();
    match (names.is_empty(), more) {
        (true, 0) => last,
        (false, 0) => format!("{} and {last}", names.join(", ")),
        (_, more) => format!("{}, {last} and {more} more", names.join(", ")).trim_start_matches(", ").to_string(),
    }
}

/// Whether a folder holds nothing but what `new` keeps.
pub fn empty(root: &Path) -> bool {
    std::fs::read_dir(root).is_ok_and(|mut entries| entries.all(|e| e.is_ok_and(|e| KEPT.iter().any(|k| e.file_name() == *k))))
}

/// What makes an app in a folder with neither an app nor entries: `new` in
/// the folder when it is empty, or else in a folder of its own.
pub fn start_new(folder: &Path, flag: &str, kit: &str) -> String {
    if let Some((command, here)) = new_in(folder).filter(|_| empty(folder)) {
        let there = if here { "this" } else { "that" };
        format!("Run `{command}{flag}`: it makes an app from the {kit} kit in {there} folder, with its entries.")
    } else {
        format!("Run `highlevel new <name>{flag}`: it makes ./<name>, an app from the {kit} kit with its entries.")
    }
}

/// How to start a `new` that stopped again, from nothing.
fn start_over(root: &Path, shown: &str, here: bool) -> String {
    if root.join("highlevel/app.json").is_file() {
        format!("to start over, remove everything in {shown} but its highlevel/ folder, which holds the entries")
    } else if here {
        format!("to start over, remove everything in {shown}")
    } else {
        format!("remove {shown} to start over")
    }
}

/// Moves a kit made in `home`, inside the folder the app is made in, up into
/// that folder, which is never removed: the files Highlevel wrote there with
/// no app are set aside first, and let go of once the kit is in, with the
/// state that records them, since the app's first apply writes them again.
/// Anything that fails puts the folder back as it was.
fn move_in(home: &Path, name: &str, root: &Path, written: &[String], shown: &str) -> Result<(), String> {
    let kit = home.join(name);
    let kept = home.join("written");
    let mut moved: Vec<String> = Vec::new();
    let result = (|| -> std::io::Result<()> {
        for (i, file) in written.iter().enumerate() {
            if let Err(e) = move_files(root, &kept, std::slice::from_ref(file)) {
                let _ = move_files(&kept, root, &written[..i]);
                return Err(e);
            }
        }
        prune(root, written);
        merge(&kit, root, "", &mut moved)
    })();
    match result {
        Ok(()) => {
            let _ = std::fs::remove_dir_all(root.join("highlevel/state"));
            let _ = std::fs::remove_dir_all(home);
            Ok(())
        }
        Err(e) => {
            // Back as it was: the kit's files out, Highlevel's files in.
            for path in moved.iter().rev() {
                let _ = std::fs::rename(root.join(path), kit.join(path));
            }
            let _ = move_files(&kept, root, &files_under(&kept));
            let _ = std::fs::remove_dir_all(home);
            Err(format!("could not move the kit into {shown}: {e}.\nNothing was made: {shown} is as it was."))
        }
    }
}

/// Removes the folders that moving files out of `root` left empty.
fn prune(root: &Path, files: &[String]) {
    for file in files {
        let mut dir = Path::new(file).parent();
        while let Some(d) = dir.filter(|d| !d.as_os_str().is_empty()) {
            if std::fs::remove_dir(root.join(d)).is_err() {
                break;
            }
            dir = d.parent();
        }
    }
}

/// Moves what is in `from` into `to`, folder into folder: a file of the
/// same name on both sides fails. A repository's history already in `to`
/// is kept, and the kit's own left behind. `moved` gathers what was moved.
fn merge(from: &Path, to: &Path, at: &str, moved: &mut Vec<String>) -> std::io::Result<()> {
    let mut entries: Vec<_> = std::fs::read_dir(from.join(at))?.collect::<Result<_, _>>()?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let name = entry.file_name().to_string_lossy().to_string();
        let path = if at.is_empty() { name.clone() } else { format!("{at}/{name}") };
        let target = to.join(&path);
        if at.is_empty() && KEPT.contains(&name.as_str()) && target.exists() {
            continue;
        }
        if target.symlink_metadata().is_err() {
            std::fs::rename(entry.path(), &target)?;
            moved.push(path);
        } else if entry.file_type()?.is_dir() && target.is_dir() {
            merge(from, to, &path, moved)?;
        } else {
            return Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, format!("{path} is both in the kit and in the folder")));
        }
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

/// Whether a step's program ended because it was stopped. Ctrl-C, or Stop in
/// the console, reaches it at the same moment as `new`, and it may end first.
fn was_stopped(status: &std::process::ExitStatus) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if matches!(status.signal(), Some(libc::SIGINT | libc::SIGTERM | libc::SIGHUP)) {
            return true;
        }
    }
    // A shell's 128 + SIGINT or SIGTERM, and Windows' STATUS_CONTROL_C_EXIT.
    matches!(status.code(), Some(130 | 143 | -1073741510))
}

fn program_with(words: &[String], dir: &Path, vars: &[(&str, String)]) -> Outcome {
    // `laravel` is the Laravel CLI wherever it is, ahead of another `laravel` on the PATH.
    // Each program as Setup finds it: a tool it installed is found with no new terminal.
    let exe: std::ffi::OsString = match words[0].as_str() {
        "laravel" => crate::setup::laravel_cli().map(|(at, _)| at.into_os_string()).unwrap_or_else(|_| "laravel".into()),
        other => crate::setup::program(other).into_os_string(),
    };
    match Command::new(&exe).args(&words[1..]).current_dir(dir).env("PATH", crate::setup::path()).envs(vars.iter().map(|(k, v)| (k, v))).status() {
        Ok(status) if status.success() => Outcome::Done,
        Ok(status) if was_stopped(&status) => Outcome::Failed("stopped.".into()),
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
                Outcome::Failed(why) if why != "stopped." => Outcome::Failed(format!("`highlevel {}` failed; what it said is above.", words.join(" "))),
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
                let default = default_connection(root);
                if !doctor::database_set(std::fs::read_to_string(root.join(".env")).ok().as_deref(), &default) {
                    return Outcome::Skipped(format!("DATABASE_URL in .env is not a {default} database yet, as the app's default connection is"));
                }
            }
            program(words, root)
        }
        Do::Sanctum(words) => {
            if !token_api(root) {
                return Outcome::Skipped("the entries have no API with token auth".into());
            }
            let composer = std::fs::read_to_string(root.join("composer.json")).unwrap_or_default();
            if composer.contains("\"laravel/sanctum\"") {
                return Outcome::Skipped("Laravel Sanctum is in the app already".into());
            }
            program(words, root)
        }
        Do::Tokens => {
            if !token_api(root) {
                return Outcome::Skipped("the entries have no API with token auth".into());
            }
            let Ok(user) = std::fs::read_to_string(root.join(USER)) else {
                return Outcome::Skipped(format!("there is no {USER}"));
            };
            if user.contains("HasApiTokens") {
                return Outcome::Skipped("App\\Models\\User has it already".into());
            }
            let Some(text) = doctor::with_tokens(&user) else {
                return Outcome::Skipped(format!("{USER} is not as the kit has it, so it is left as it is, and what to change in it is listed at the end"));
            };
            if let Err(e) = (crate::project::Project { root: root.to_path_buf() }).write(USER, &text) {
                return Outcome::Failed(format!("could not write {USER}: {e}"));
            }
            for line in text.lines().filter(|l| l.contains("HasApiTokens")) {
                println!("    {}", line.trim());
            }
            Outcome::Done
        }
        Do::Database(_) => {
            let default = default_connection(root);
            let Ok(env) = std::fs::read_to_string(root.join(".env")) else {
                return Outcome::Skipped("there is no .env".into());
            };
            if doctor::database_set(Some(&env), &default) {
                return Outcome::Skipped(format!("DATABASE_URL in .env is a {default} database already"));
            }
            let lines = doctor::database_lines(lang, &default);
            if lines.is_empty() {
                return Outcome::Skipped(format!("the app's default connection is {default}, whose server is yours to name: the line to set is listed at the end"));
            }
            let example = std::fs::read_to_string(root.join(".env.example")).unwrap_or_default();
            let Some((text, written)) = env_with(&env, &example, lines) else {
                return Outcome::Skipped("DATABASE_URL in .env is set to another database, and is left as it is: the line the app's default connection needs is listed at the end".into());
            };
            if let Err(e) = (crate::project::Project { root: root.to_path_buf() }).write(".env", &text) {
                return Outcome::Failed(format!("could not write .env: {e}"));
            }
            for line in written {
                println!("    {line}");
            }
            Outcome::Done
        }
    }
}

/// The app's model of users, which issues the API's tokens.
const USER: &str = "app/Models/User.php";

/// Whether the entries' API uses token auth, which Laravel Sanctum serves.
fn token_api(root: &Path) -> bool {
    app_of(root).is_some_and(|app| app.apis.iter().any(|api| api.auth == "token"))
}

/// The driver of the app's default connection, as the entries give it.
fn default_connection(root: &Path) -> String {
    let app = std::fs::read_to_string(root.join("highlevel/app.json")).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()).unwrap_or_default();
    app["connections"]["default"].as_str().unwrap_or("sqlite").to_string()
}

/// `.env` with each line given, where its key is missing, empty, or holds
/// the kit's placeholder (its value in `.env.example`): changed where it
/// is, or put beside the other keys given. With the lines written, each
/// with what it replaced. `None` where `DATABASE_URL` holds a value of the
/// person's own, which is never written over; another key of theirs is
/// left as it is, and so is every other line.
fn env_with(env: &str, example: &str, lines: &[(&str, &str)]) -> Option<(String, Vec<String>)> {
    let value_in = |text: &str, key: &str| -> Option<(usize, String)> {
        text.lines().enumerate().find_map(|(i, line)| line.trim().strip_prefix(key)?.strip_prefix('=').map(|v| (i, v.trim().trim_matches('"').to_string())))
    };
    let mut out: Vec<String> = env.lines().map(String::from).collect();
    let mut written = Vec::new();
    // Where the last key given is, for the next one that is missing.
    let mut beside: Option<usize> = None;
    for (n, (key, value)) in lines.iter().enumerate() {
        let wanted = format!("{key}={value}");
        let placeholder = value_in(example, key).map(|(_, v)| v).filter(|v| !v.is_empty());
        match value_in(&out.join("\n"), key) {
            Some((at, now)) if now == *value => beside = Some(at),
            Some((at, now)) if now.is_empty() || placeholder.as_deref() == Some(now.as_str()) => {
                let was = if now.is_empty() { String::new() } else { format!("   (was {now}, the kit's)") };
                written.push(format!("{wanted}{was}"));
                out[at] = wanted;
                beside = Some(at);
            }
            Some((at, _)) if *key != "DATABASE_URL" => beside = Some(at),
            Some(_) => return None,
            None => {
                // Beside the key given before it, or else before the next one given, or else at the end.
                let later = lines[n + 1..].iter().find_map(|(k, _)| value_in(&out.join("\n"), k).map(|(at, _)| at));
                let at = beside.map(|b| b + 1).or(later).unwrap_or(out.len());
                written.push(wanted.clone());
                out.insert(at, wanted);
                beside = Some(at);
            }
        }
    }
    let mut text = out.join("\n");
    if env.ends_with('\n') || env.is_empty() {
        text.push('\n');
    }
    Some((text, written))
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
    let shown = if opts.here { "this folder".to_string() } else { root.display().to_string() };
    // The command that carries on, or starts again, with the flags given.
    let again = |flags: &str| if opts.here { format!("highlevel new{flags}") } else { format!("highlevel new {}{flags}", opts.name) };
    // How to change something in the app's folder, from where `new` was run.
    let cd = if opts.here { String::new() } else { format!("cd {shown} && ") };
    let mark = root.join(MARK);
    let home = root.join(HOME);
    // Ctrl-C, or Stop in the console, before the steps ends `new` at once:
    // nothing is made yet. During them, it stops the step that runs, and what
    // it leaves is dealt with as for any step that fails.
    let stopped = Arc::new(AtomicBool::new(false));
    let stepping = Arc::new(AtomicBool::new(false));
    {
        let (stopped, stepping) = (stopped.clone(), stepping.clone());
        let _ = ctrlc::set_handler(move || {
            if !stepping.load(Ordering::SeqCst) {
                eprintln!("\nStopped: nothing was made.");
                std::process::exit(130);
            }
            stopped.store(true, Ordering::SeqCst);
        });
    }
    if home.exists() {
        // Left by a `new` that was stopped while it made the kit or moved it in:
        // what was set aside goes back first.
        let kept = home.join("written");
        if root.is_dir() {
            if let Err(e) = move_files(&kept, &root, &files_under(&kept)) {
                return Err(format!("{} holds files set aside by a `highlevel new` that was stopped, and they could not be put back ({e}). Move what is in it into {shown}, remove {HOME}/, and run `{}` again. Nothing was made.", kept.display(), again(&flags(opts))));
            }
        }
        if let Err(e) = std::fs::remove_dir_all(&home) {
            return Err(format!("{} is left from a `highlevel new` that was stopped, and could not be removed ({e}). Remove it, and run `{}` again. Nothing was made.", home.display(), again(&flags(opts))));
        }
    }
    // A folder that is there already is made into the app where it is, with
    // the files Highlevel wrote beside its entries (`apply --no-app`), which
    // the app's first apply writes again.
    let mut in_place = false;
    let mut written: Vec<String> = Vec::new();
    let fresh = || {
        let lang = match (&opts.lang, &opts.from) {
            (Some(lang), _) => lang.clone(),
            (None, Some(from)) => doctor::detect(from).map(|k| k.lang.to_string()).unwrap_or_else(|| "php".into()),
            (None, None) => "php".into(),
        };
        Progress { lang, from: opts.from.clone(), pages: opts.pages, done: Vec::new(), admin: None }
    };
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
            in_place = true;
            written = ours;
            Progress { lang: theirs, from: opts.from.clone(), pages: opts.pages, done: Vec::new(), admin: None }
        } else if let Some(Err(theirs)) = beside {
            return Err(format!(
                "{shown} holds Highlevel's entries and, beside them, files Highlevel did not write or that were changed since it wrote them:\n{}\n`new` makes the app around the entries only where nothing else would be lost. Move these out of {shown}, or delete them, and run `{}` again. Nothing was made.",
                in_the_way(&theirs),
                again("")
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
                     Run `{}` to carry on, or {}. Nothing was changed.",
                    begun(&progress),
                    differs.join(" or "),
                    again(""),
                    start_over(&root, &shown, opts.here)
                ));
            }
            println!("Carrying on with {shown} where `highlevel new` stopped: {} of its steps are done.", progress.done.len());
            progress
        } else if empty(&root) {
            in_place = true;
            fresh()
        } else {
            let next = if root.join("highlevel/app.json").is_file() {
                format!("It is a Highlevel app already: `{cd}highlevel doctor` says what it still needs.")
            } else if doctor::detect(&root).is_some() {
                format!("It holds an app: `{cd}highlevel init` adds Highlevel's entries to it.")
            } else if opts.here {
                "`highlevel new` makes the app in a folder that is empty, or that holds only Highlevel's entries: make an empty folder for it, and run `highlevel new` in it.".to_string()
            } else {
                "Pick another name, or remove it first.".to_string()
            };
            let other = !root.join("highlevel/app.json").is_file() && doctor::detect(&root).is_none();
            let there = match (opts.here, other) {
                (true, true) => format!("this folder is not empty: it holds {}", some_files(&root)),
                (true, false) => "this folder is not empty".to_string(),
                _ => format!("{shown} already exists"),
            };
            return Err(format!("{there}. {next}"));
        }
    } else {
        fresh()
    };
    // Whether the app is made around entries that were there before it.
    let around = in_place && root.join("highlevel/app.json").is_file();
    let lang = progress.lang.clone();
    if !crate::check::LANGUAGES.contains(&lang.as_str()) {
        return Err(format!("`{lang}` is not a language Highlevel knows. Use php, go or rust."));
    }
    if let Some(from) = &progress.from {
        match doctor::detect(from) {
            Some(kit) if kit.lang == lang => {}
            // The language came from the entries, not from --lang: they are what would change.
            Some(kit) if opts.lang.is_none() && around => {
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
            if let Do::Make(words) | Do::Run(words) | Do::Key(words) | Do::Migrate(words) | Do::Sanctum(words) = &s.what {
                if !needed.contains(&words[0].as_str()) {
                    needed.push(&words[0]);
                }
            }
        }
        if lang == "php" && progress.from.is_some() {
            needed.push("composer");
        }
        // Laravel's React starter kit has pnpm's files, so `shadcn add` installs the UI SDK's packages with pnpm.
        if lang == "php" && progress.from.is_none() {
            needed.push("pnpm");
        }
        // Rust links each app with the system's C compiler.
        if lang == "rust" {
            needed.push("cc");
        }
        // Each tool once, however many of its programs the steps run (npm and npx are Node.js's).
        let mut tools: Vec<&str> = Vec::new();
        for program in needed {
            let key = tool_key(program);
            if !tools.contains(&key) {
                tools.push(key);
            }
        }
        // Every tool that will not do, at once: one round of installing, not one per run.
        let lacking: Vec<String> = tools.iter().filter_map(|key| lacking(key, &lang)).collect();
        if !lacking.is_empty() {
            let laravel = tools.contains(&"laravel") && lacking.iter().any(|l| l.starts_with("The Laravel CLI"));
            let instead = if laravel {
                format!(
                    "\nInstead of the Laravel CLI, a copy of the {} kit will do: `{}`.",
                    doctor::kit_name(&lang),
                    again(&format!(" --lang {lang} --from <path>{}{}", if opts.pages { "" } else { " --no-pages" }, opts.admin.as_deref().map(|a| format!(" --admin {a}")).unwrap_or_default()))
                )
            } else {
                String::new()
            };
            return Err(format!(
                "this computer is not ready to make a {lang} app:\n{}{instead}\nThe console's Setup installs these from their own installers, showing each as it runs: `highlevel dev`, outside a project. Nothing was made.",
                lacking.iter().map(|l| format!("  - {l}")).collect::<Vec<_>>().join("\n")
            ));
        }
    }

    // The first admin's email, asked for before the steps, which take minutes.
    if let Some(email) = opts.admin.clone() {
        progress.admin = Some(email);
    } else if progress.admin.is_none() {
        progress.admin = ask_admin(&root);
    }

    if in_place {
        let what = if around { format!("around the entries in {shown}") } else { format!("in {shown}") };
        let inside = if opts.here { format!("{HOME}/") } else { format!("{shown}/{HOME}/") };
        println!("Making the app {what}: the starter kit is made in {inside}, then its files are moved up into the folder.");
        if !written.is_empty() {
            println!("The {} files Highlevel wrote beside the entries with no app are let go of: the app's first `highlevel apply` writes them again.", written.len());
        }
    }

    stepping.store(true, Ordering::SeqCst);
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
        let ahead: Vec<String> = plan[i + 1..].iter().filter(|s| matches!(s.what, Do::Run(_) | Do::Key(_) | Do::Migrate(_) | Do::Sanctum(_))).map(|s| s.shown.clone()).collect();
        let makes = matches!(s.what, Do::Make(_) | Do::Copy(_));
        let outcome = if stopped.load(Ordering::SeqCst) {
            Outcome::Failed("stopped.".into())
        } else if makes && in_place {
            match std::fs::create_dir_all(&home) {
                Ok(()) => perform(s, &home, &home.join(&opts.name), &lang, &ahead),
                Err(e) => Outcome::Failed(format!("could not make {}: {e}", home.display())),
            }
        } else {
            perform(s, &opts.parent, &root, &lang, &ahead)
        };
        let outcome = if stopped.load(Ordering::SeqCst) { Outcome::Failed("stopped.".into()) } else { outcome };
        match outcome {
            Outcome::Done => {
                if makes && in_place {
                    move_in(&home, &opts.name, &root, &written, &shown)?;
                    let beside = if around { ", beside the entries" } else { "" };
                    println!("    (moved into {shown}{beside})");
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
                // Stopped on purpose, there is nothing to fix first.
                let stopped = why == "stopped.";
                let then = if stopped { "To make the app, run" } else { "Once the cause is fixed, run" };
                if makes && in_place {
                    let _ = std::fs::remove_dir_all(&home);
                    return Err(format!("{why}\nNothing was made: {shown} is as it was.\n{then} `{}` again.", again(&flags(opts))));
                }
                if makes {
                    let removed = root.exists() && std::fs::remove_dir_all(&root).is_ok();
                    let left = if removed { format!("\nRemoved {shown} again: it held only part of the kit.") } else { String::new() };
                    return Err(format!("{why}{left}\n{then} `{}` again.", again(&flags(opts))));
                }
                save(&progress);
                let then = if stopped { "Run" } else { "Once the cause is fixed, run" };
                return Err(format!(
                    "{why}\n{shown} holds the app as far as it got: {} of {} steps are done, and `{}` is next.\n{then} `{}` again to carry on from there, or {}.",
                    progress.done.len(),
                    plan.len(),
                    s.shown,
                    again(""),
                    start_over(&root, &shown, opts.here)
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
    let made = if opts.here { format!("the app in {}", root.display()) } else { shown.clone() };
    println!("\nMade {made} from {kit}, with its entries in {}{pages}, in {}.", root.join("highlevel").display(), elapsed(start));
    let mut left = todo(&root, &lang);
    if !left.is_empty() {
        left.extend(later);
        println!("\nStill to do (`highlevel doctor` checks these again):");
        for line in &left {
            println!("  - {line}");
        }
    }
    println!("\nTo see the app:");
    if !opts.here {
        println!("  cd {shown}");
    }
    match lang.as_str() {
        "php" => {
            println!("  highlevel dev       # the app, a queue worker and the scheduler, applying each change to the entries");
            println!("Then open http://127.0.0.1:8000. The console is beside it, at the address `dev` prints; `npm run dev` in a second terminal rebuilds the pages as they change.");
        }
        _ => {
            println!("  highlevel dev       # the kit's `npm run dev` (the app, a queue worker and Vite), applying each change to the entries");
            println!("Then open http://127.0.0.1:8000. The console is beside it, at the address `dev` prints.");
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
    let ran = crate::setup::command(&command[0]).args(&command[1..]).current_dir(root).stdin(Stdio::null()).stderr(Stdio::inherit()).output();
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
    let mut lines = vec![if role.is_some() { format!("\nTo sign in as {who}:") } else { "\nTo sign in:".to_string() }];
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

    /// The kit made beside a folder moves into it: the files Highlevel wrote
    /// there with no app are let go of, a repository's history is kept, and a
    /// file on both sides puts everything back as it was.
    #[test]
    fn a_kit_moves_into_the_folder_or_leaves_it_as_it_was() {
        let base = std::env::temp_dir().join(format!("highlevel-move-in-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let put = |path: &Path, text: &str| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        let root = base.join("shop");
        let home = root.join(HOME);
        let set_up = |kit_entries: bool| {
            let _ = std::fs::remove_dir_all(&base);
            put(&root.join("highlevel/app.json"), "{}");
            put(&root.join("highlevel/state/files.json"), "{}");
            put(&root.join("app/Models/Order.php"), "written");
            put(&root.join(".git/HEAD"), "ours");
            put(&home.join("shop/app/Models/User.php"), "kit");
            put(&home.join("shop/artisan"), "");
            put(&home.join("shop/.git/HEAD"), "kit's");
            if kit_entries {
                put(&home.join("shop/highlevel/app.json"), "kit's");
            }
        };
        let written = vec!["app/Models/Order.php".to_string()];

        set_up(false);
        move_in(&home, "shop", &root, &written, "shop").unwrap();
        let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap();
        assert_eq!((read("app/Models/User.php").as_str(), read(".git/HEAD").as_str(), read("highlevel/app.json").as_str()), ("kit", "ours", "{}"));
        assert!(root.join("artisan").is_file() && !root.join("app/Models/Order.php").exists());
        assert!(!root.join("highlevel/state").exists() && !home.exists());

        set_up(true);
        let refused = move_in(&home, "shop", &root, &written, "shop").unwrap_err();
        assert!(refused.contains("highlevel/app.json is both in the kit and in the folder") && refused.contains("Nothing was made: shop is as it was."), "{refused}");
        assert_eq!((read("app/Models/Order.php").as_str(), read("highlevel/app.json").as_str()), ("written", "{}"));
        assert!(!root.join("artisan").exists() && !root.join("app/Models/User.php").exists() && root.join("highlevel/state/files.json").is_file());
        assert!(!home.exists());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn each_language_is_made_from_its_kit_then_applied_and_built() {
        let shown = |lang, from: Option<&Path>| steps(lang, "shop", from, true).into_iter().map(|s| s.shown).collect::<Vec<_>>();
        let php = shown("php", None);
        assert_eq!(php[0], "composer create-project --no-interaction --stability=dev laravel/react-starter-kit shop");
        assert_eq!(php[1], "npx --yes shadcn add shadcn/laravel-starter-kits/php-react --yes --overwrite");
        assert_eq!(php[php.len() - 3..], ["highlevel apply", "php artisan migrate --no-interaction", "npm run build"]);
        let go = shown("go", None);
        assert_eq!(go[..3], ["laravel new shop --go", "npx --yes shadcn add shadcn/laravel-starter-kits/go-react --yes --overwrite", "cp .env.example .env"]);
        assert!(go.contains(&"go mod tidy".to_string()));
        let rust = shown("rust", Some(Path::new("/kits/rust-react")));
        assert_eq!(rust[..2], ["copy /kits/rust-react", "cp .env.example .env"]);
        assert!(rust.contains(&"cargo run -- key:generate".to_string()));
        assert!(!shown("php", None).iter().any(|s| s.contains("--quiet")));
        let bare = steps("php", "shop", None, false).into_iter().map(|s| s.shown).collect::<Vec<_>>();
        assert!(!bare.iter().any(|s| s.contains("add ui")));
    }

    #[test]
    fn what_the_entries_ask_of_the_app_is_done_after_the_pages_and_before_the_apply() {
        let shown = |lang, from: Option<&Path>| steps(lang, "shop", from, true).into_iter().map(|s| s.shown).collect::<Vec<_>>();
        let after_pages = |steps: &[String]| steps.iter().position(|s| s == "highlevel add api v1 && highlevel add ui").unwrap() + 1;
        for from in [None, Some(Path::new("/kits/php-react"))] {
            let php = shown("php", from);
            let at = after_pages(&php);
            assert_eq!(
                php[at..at + 3],
                ["php artisan install:api --without-migration-prompt --no-interaction", "add HasApiTokens to app/Models/User.php", "highlevel apply"],
                "{php:?}"
            );
        }
        let go = shown("go", None);
        assert_eq!(go[after_pages(&go)..after_pages(&go) + 2], ["set DATABASE_URL in .env", "highlevel apply"]);
        let rust = shown("rust", Some(Path::new("/kits/rust-react")));
        assert_eq!(rust[after_pages(&rust)..after_pages(&rust) + 2], ["set DB_CONNECTION and DATABASE_URL in .env", "highlevel apply"]);
        // Without pages, after `init`; and Go and Rust take no Sanctum, PHP no line in .env.
        let bare = steps("php", "shop", None, false).into_iter().map(|s| s.shown).collect::<Vec<_>>();
        let init = bare.iter().position(|s| s == "highlevel init --lang php").unwrap();
        assert_eq!(bare[init + 1..init + 3], ["php artisan install:api --without-migration-prompt --no-interaction", "add HasApiTokens to app/Models/User.php"]);
        assert!(!go.iter().chain(&rust).any(|s| s.contains("install:api") || s.contains("HasApiTokens")) && !bare.iter().any(|s| s.contains(".env")));
    }

    #[test]
    fn a_folder_that_is_not_empty_is_said_by_a_few_of_its_names() {
        let dir = std::env::temp_dir().join(format!("highlevel-some-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        std::fs::write(dir.join("notes.txt"), "").unwrap();
        assert_eq!(some_files(&dir), "notes.txt");
        std::fs::create_dir_all(dir.join("src")).unwrap();
        assert_eq!(some_files(&dir), "notes.txt and src/");
        for name in ["a.md", "b.md", "c.md"] {
            std::fs::write(dir.join(name), "").unwrap();
        }
        assert_eq!(some_files(&dir), "a.md, b.md, c.md and 2 more");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_database_line_is_written_where_it_is_missing_or_the_kits_and_never_over_yours() {
        let example = "APP_KEY=\nDB_CONNECTION=postgres\nDATABASE_URL=postgres://postgres@127.0.0.1/laravel\nSESSION_DRIVER=database\n";
        let go = doctor::database_lines("go", "sqlite");
        let rust = doctor::database_lines("rust", "sqlite");

        // The kit's placeholder: changed where it is, and said with what it was.
        let (text, said) = env_with(example, example, rust).unwrap();
        assert_eq!(text, "APP_KEY=\nDB_CONNECTION=sqlite\nDATABASE_URL=sqlite://database/database.sqlite?mode=rwc\nSESSION_DRIVER=database\n");
        assert_eq!(said, ["DB_CONNECTION=sqlite   (was postgres, the kit's)", "DATABASE_URL=sqlite://database/database.sqlite?mode=rwc   (was postgres://postgres@127.0.0.1/laravel, the kit's)"]);
        let (text, _) = env_with("APP_KEY=base64:k\nDATABASE_URL=\"postgres://postgres@127.0.0.1/laravel\"\n", example, go).unwrap();
        assert_eq!(text, "APP_KEY=base64:k\nDATABASE_URL=sqlite:database/database.sqlite\n");
        assert!(doctor::database_set(Some(&text), "sqlite"));

        // Missing, or empty: written beside the other key given, or at the end.
        let (text, said) = env_with("APP_KEY=x\nDB_CONNECTION=postgres\nMAIL_MAILER=log", example, rust).unwrap();
        assert_eq!(text, "APP_KEY=x\nDB_CONNECTION=sqlite\nDATABASE_URL=sqlite://database/database.sqlite?mode=rwc\nMAIL_MAILER=log");
        assert_eq!(said[1], "DATABASE_URL=sqlite://database/database.sqlite?mode=rwc");
        let (text, _) = env_with("APP_KEY=x\nDATABASE_URL=\n", example, rust).unwrap();
        assert_eq!(text, "APP_KEY=x\nDB_CONNECTION=sqlite\nDATABASE_URL=sqlite://database/database.sqlite?mode=rwc\n");
        assert_eq!(env_with("APP_KEY=x\n", "", go).unwrap().0, "APP_KEY=x\nDATABASE_URL=sqlite:database/database.sqlite\n");

        // Yours: a database of your own is never written over, nor is anything else in the file.
        for yours in ["DATABASE_URL=postgres://me@db.example.com/shop\n", "DB_CONNECTION=postgres\nDATABASE_URL=mysql://root@127.0.0.1/shop\n"] {
            assert_eq!(env_with(yours, example, rust), None, "{yours}");
            assert_eq!(env_with(yours, example, go), None, "{yours}");
        }
        // A connection name of yours stays, beside the line the kit had.
        let (text, said) = env_with("DB_CONNECTION=primary\nDATABASE_URL=postgres://postgres@127.0.0.1/laravel\n# DATABASE_URL=mine\n", example, rust).unwrap();
        assert_eq!(text, "DB_CONNECTION=primary\nDATABASE_URL=sqlite://database/database.sqlite?mode=rwc\n# DATABASE_URL=mine\n");
        assert_eq!(said.len(), 1);
        // A server's address is never guessed: no line is given for one.
        assert!(doctor::database_lines("go", "pgsql").is_empty() && doctor::database_lines("rust", "mysql").is_empty() && doctor::database_lines("php", "sqlite").is_empty());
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
