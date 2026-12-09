//! Setup: the tools each kind of app needs on this computer, checked, and
//! installed from the console by each tool's own installer.
//!
//! An installer puts its tool in the home folder and tells the shell's
//! startup files where. A console started before it ran does not have that
//! folder on its PATH, so the folders the installers use are added to the
//! PATH of every program the console starts: a tool works the moment it is
//! installed, with no new terminal and no restart.

use crate::agent::Harness;
use crate::make::Make;
use serde_json::{json, Value};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// A tool an app needs on this computer.
pub struct Tool {
    pub key: &'static str,
    pub name: &'static str,
    /// What it does for the app, in a few words.
    pub about: &'static str,
    /// The least version that will do, or "" for any.
    pub need: &'static str,
    /// Where it is installed by hand.
    pub link: &'static str,
}

pub const TOOLS: [Tool; 12] = [
    Tool { key: "php", name: "PHP", about: said!("runs Laravel apps"), need: "8.3", link: "https://www.php.net/downloads" },
    Tool { key: "composer", name: "Composer", about: said!("installs PHP packages"), need: "2", link: "https://getcomposer.org/download/" },
    Tool { key: "node", name: "Node.js", about: said!("builds the pages"), need: "20", link: "https://nodejs.org/en/download" },
    Tool { key: "pnpm", name: "pnpm", about: said!("installs the starter kit's components"), need: "", link: "https://pnpm.io/installation" },
    // 1.21 is the first Go that fetches the Go an app's go.mod asks for by itself.
    Tool { key: "go", name: "Go", about: said!("runs Laravel for Go apps, and fetches the Go each app asks for"), need: "1.21", link: "https://go.dev/dl/" },
    Tool { key: "rust", name: "Rust", about: said!("runs Laravel for Rust apps, with rustup to install the Rust each app asks for"), need: "", link: "https://rustup.rs" },
    Tool { key: "cc", name: said!("C compiler"), about: said!("links Rust apps"), need: "", link: CC_LINK },
    Tool { key: "laravel", name: "Laravel CLI", about: said!("makes Go and Rust apps"), need: "", link: "https://laravel.com/rust/docs/installation" },
    Tool { key: "claude", name: "Claude Code", about: said!("an agent, signed in with your Claude account"), need: "", link: "https://docs.claude.com/en/docs/claude-code/setup" },
    Tool { key: "opencode", name: "OpenCode", about: said!("an agent, with the model provider you choose"), need: "", link: "https://opencode.ai/docs" },
    Tool { key: "grok", name: "Grok Build", about: said!("an agent, signed in with your Grok account or an xAI API key"), need: "", link: "https://docs.x.ai/build/overview" },
    Tool { key: "cloud", name: "Laravel Cloud CLI", about: said!("deploys the app to Laravel Cloud"), need: "", link: crate::deploy::DOCS },
];

/// What each kind of app needs: its key, its name, its framework and its tools.
pub const STACKS: [(&str, &str, &str, &[&str]); 6] = [
    ("php", "PHP", "Laravel", &["php", "composer", "node", "pnpm"]),
    ("go", "Go", "Laravel for Go", &["laravel", "go", "node"]),
    ("rust", "Rust", "Laravel for Rust", &["laravel", "rust", "cc", "node"]),
    ("agent", "Agent", "Claude Code", &["claude"]),
    ("agent-opencode", "Agent", "OpenCode", &["opencode"]),
    ("agent-grok", "Agent", "Grok Build", &["grok"]),
];

/// Where a C compiler for Rust is installed by hand.
const CC_LINK: &str = if cfg!(windows) {
    "https://rust-lang.github.io/rustup/installation/windows-msvc.html"
} else if cfg!(target_os = "macos") {
    "https://developer.apple.com/xcode/resources/"
} else {
    "https://www.rust-lang.org/tools/install"
};

/// The least Rust the kit's Cargo.toml asks for, where no rustup installs it.
const RUST_NEED: &str = "1.99";

/// Names a shell command to run in place of a tool's installer: under test,
/// `HIGHLEVEL_SETUP_PNPM` stands in for pnpm's.
pub const INSTEAD: &str = "HIGHLEVEL_SETUP_";

fn home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).filter(|h| !h.is_empty()).map(PathBuf::from)
}

/// The folders the installers put their tools in.
fn installed_in() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Some(home) = home() else { return out };
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    if cfg!(windows) {
        out.push(home.join(".config/herd-lite/bin"));
        if let Some(local) = var("LOCALAPPDATA") {
            out.push(local.join("pnpm"));
        }
        if let Some(roaming) = var("APPDATA") {
            out.push(roaming.join("npm"));
        }
        out.extend([home.join(".cargo/bin"), home.join(".local/bin"), home.join("go/bin"), var("GROK_HOME").unwrap_or_else(|| home.join(".grok")).join("bin")]);
        if let Some(programs) = var("ProgramFiles") {
            out.extend([programs.join("Go/bin"), programs.join("nodejs")]);
        }
        return out;
    }
    out.push(home.join(".config/herd-lite/bin"));
    out.push(var("PNPM_HOME").unwrap_or_else(|| if cfg!(target_os = "macos") { home.join("Library/pnpm") } else { home.join(".local/share/pnpm") }));
    out.extend([
        home.join(".local/bin"),
        home.join(".local/go/bin"),
        home.join("go/bin"),
        home.join(".cargo/bin"),
        home.join(".laravel/bin"),
        // Claude Code's own install, where `claude migrate-installer` puts it.
        home.join(".claude/local"),
        home.join(".opencode/bin"),
        var("GROK_HOME").unwrap_or_else(|| home.join(".grok")).join("bin"),
        home.join(".config/composer/vendor/bin"),
        home.join(".composer/vendor/bin"),
    ]);
    // nvm's Node.js: the newest it has.
    let nvm = var("NVM_DIR").unwrap_or_else(|| home.join(".nvm")).join("versions/node");
    if let Ok(entries) = std::fs::read_dir(&nvm) {
        let newest = entries.flatten().map(|e| e.file_name().to_string_lossy().to_string()).max_by_key(|v| numbers(v));
        if let Some(newest) = newest {
            out.push(nvm.join(newest).join("bin"));
        }
    }
    out
}

/// The shell's PATH, then the folders the installers use that are there and not on it already.
fn searched() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    for dir in installed_in() {
        if dir.is_dir() && !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

/// The names a program is found by: on Windows, with each of PATHEXT's
/// endings (`npm` is `npm.cmd`), as the shell finds it and Rust does not.
fn file_names(name: &str) -> Vec<String> {
    if !cfg!(windows) || Path::new(name).extension().is_some() {
        return vec![name.to_string()];
    }
    let exts = std::env::var("PATHEXT").ok().filter(|e| !e.is_empty()).unwrap_or_else(|| ".COM;.EXE;.BAT;.CMD".into());
    exts.split(';').filter(|e| !e.is_empty()).map(|e| format!("{name}{}", e.to_ascii_lowercase())).collect()
}

/// Every file `name` could start, in the order the folders are searched.
fn every(name: &str, dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for dir in dirs {
        for file in file_names(name) {
            let at = dir.join(file);
            if at.is_file() && !out.contains(&at) {
                out.push(at);
            }
        }
    }
    out
}

/// The tools whose version decides whether an app can be made, with the
/// least that will do: an older one ahead of a newer one on the PATH (a
/// system PHP 8.1 ahead of php.new's 8.4, a packaged Node.js 12 ahead of
/// nvm's) is passed over, and the newer one's folder put first.
const PICKED: [(&str, &str); 3] = [("php", "8.3"), ("node", "20"), ("go", "1.21")];

/// A tool's version, asked of the file at `at`, with `path` as its PATH.
fn version_at(key: &str, at: &Path, path: &OsString) -> Option<String> {
    let program = at.to_string_lossy();
    match key {
        // A startup warning (an extension that will not load) goes elsewhere than the version.
        "php" => last_version(&run(&program, &["-d", "display_errors=stderr", "-d", "display_startup_errors=0", "-r", "echo PHP_VERSION;"], &[], path)?),
        "node" => last_version(&run(&program, &["--version"], &[], path)?),
        "go" => last_version(&run(&program, &["env", "GOVERSION"], &[("GOTOOLCHAIN", "local")], path)?),
        "cargo" => last_version(&run(&program, &["--version"], &[], path)?.split('(').next().unwrap_or_default().to_string()),
        _ => None,
    }
}

/// The last word of a program's output that reads as a version: `v22.1.0`
/// is 22.1.0, `go1.24.7` is 1.24.7, after any lines that come before it.
fn last_version(said: &str) -> Option<String> {
    said.split_whitespace()
        .map(|w| w.trim_start_matches("go").trim_start_matches('v').trim_end_matches([',', ';']))
        .filter(|w| w.starts_with(|c: char| c.is_ascii_digit()) && w.contains('.'))
        .next_back()
        .map(str::to_string)
}

/// The PATH for the programs Highlevel starts, and the one its own checks
/// use: the shell's, then the installers' folders, with the folder of a tool
/// that will do ahead of an older one, and rustup's Cargo ahead of another.
/// Kept a moment, as each answer asks every tool its version.
pub fn path() -> OsString {
    let shell = std::env::var_os("PATH").unwrap_or_default();
    if let Some((at, of, path)) = KEPT.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        if at.elapsed() < Duration::from_secs(5) && *of == shell {
            return path.clone();
        }
    }
    let path = picked();
    *KEPT.lock().unwrap_or_else(|e| e.into_inner()) = Some((std::time::Instant::now(), shell, path.clone()));
    path
}

/// The last `path()`: when, for which shell PATH, and what it was.
static KEPT: Mutex<Option<(std::time::Instant, OsString, OsString)>> = Mutex::new(None);

/// The next `path()` looks again: after an install, which may have put a tool in.
pub fn forget() {
    *KEPT.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn picked() -> OsString {
    let mut dirs = searched();
    let plain = std::env::join_paths(&dirs).unwrap_or_default();
    let mut first: Vec<PathBuf> = Vec::new();
    for (key, need) in PICKED {
        let found = every(key, &dirs);
        // The first is the one the shell runs: it stays first unless it is
        // known to be too old (one whose version cannot be read is left be).
        if !found.first().is_some_and(|at| version_at(key, at, &plain).is_some_and(|v| !at_least(&v, need))) {
            continue;
        }
        if let Some(good) = found.iter().skip(1).find(|at| version_at(key, at, &plain).is_some_and(|v| at_least(&v, need))) {
            first.extend(good.parent().map(Path::to_path_buf));
        }
    }
    // rustup's Cargo reads the Rust an app pins and installs it; another Cargo does not.
    if let Some(rustup) = every("rustup", &dirs).first() {
        let cargo = every("cargo", &dirs);
        if cargo.first().is_some_and(|c| c.parent() != rustup.parent()) {
            first.extend(rustup.parent().map(Path::to_path_buf));
        }
    }
    let mut out = Vec::new();
    for dir in first.into_iter().chain(dirs.drain(..)) {
        if !out.contains(&dir) {
            out.push(dir);
        }
    }
    std::env::join_paths(out).unwrap_or(plain)
}

/// The file a program name starts, found on `path()` as a shell would find
/// it there (on Windows, `npm` is `npm.cmd`): the name itself when there is
/// none, for starting it to fail with NotFound.
pub fn program(name: &str) -> PathBuf {
    let dirs: Vec<PathBuf> = std::env::split_paths(&path()).collect();
    every(name, &dirs).into_iter().next().unwrap_or_else(|| PathBuf::from(name))
}

/// A program, found as `program` finds it, to run with `path()` as its PATH.
pub fn command(name: &str) -> Command {
    let mut command = Command::new(program(name));
    command.env("PATH", path());
    command
}

/// How the Laravel CLI is installed: its own installer, which puts it in
/// `~/.laravel/bin`.
pub const LARAVEL_INSTALL: &str = "curl -fsSL https://laravel.com/install.sh | sh";
pub const LARAVEL_INSTALL_WINDOWS: &str = "irm https://laravel.com/install.ps1 | iex";

/// Why there is no Laravel CLI to make Go and Rust apps with.
pub enum NoLaravelCli {
    /// No `laravel` at all.
    Missing,
    /// A `laravel` that is another program: where it is, and what it says it is.
    Other { at: PathBuf, said: String },
}

/// The Laravel CLI, which makes Go and Rust apps: where it is, and what it
/// says it is. Herd, php.new and Composer's `laravel/installer` each bring a
/// `laravel` of their own that makes PHP apps only, and it is often first on
/// the PATH, ahead of `~/.laravel/bin`; so every `laravel` on it is asked,
/// and the first that says it is the Laravel CLI is the one.
pub fn laravel_cli() -> Result<(PathBuf, String), NoLaravelCli> {
    let names: &[&str] = if cfg!(windows) { &["laravel.exe", "laravel.bat", "laravel.cmd"] } else { &["laravel"] };
    let mut dirs: Vec<PathBuf> = std::env::split_paths(&path()).collect();
    if let Some(home) = home() {
        dirs.push(home.join(".laravel").join("bin"));
    }
    let mut asked: Vec<PathBuf> = Vec::new();
    let mut other = None;
    for dir in dirs {
        for name in names {
            let at = dir.join(name);
            if !at.is_file() || asked.contains(&at) {
                continue;
            }
            asked.push(at.clone());
            match output(&at.to_string_lossy(), &["--version"], &[]) {
                Some(said) if said.trim_start().starts_with("Laravel CLI") => return Ok((at, said.lines().next().unwrap_or("").trim().to_string())),
                Some(said) if other.is_none() => other = Some((at, said.lines().next().unwrap_or("").trim().to_string())),
                _ => {}
            }
        }
    }
    Err(match other {
        Some((at, said)) => NoLaravelCli::Other { at, said },
        None => NoLaravelCli::Missing,
    })
}

/// A `laravel` that is not the Laravel CLI, in words: where it is and what it is.
pub fn other_laravel(at: &Path, said: &str) -> String {
    let at = shown(at);
    if said.starts_with("Laravel Installer") {
        format!("the only `laravel` here, at {at}, is Laravel's older installer (it says “{said}”), which makes PHP apps only")
    } else {
        format!("the only `laravel` here, at {at}, is not the Laravel CLI (it says “{said}”)")
    }
}

/// A path as a person reads it: the home folder as `~`.
fn shown(at: &Path) -> String {
    match home().and_then(|home| at.strip_prefix(&home).ok().map(Path::to_path_buf)) {
        Some(rest) if !cfg!(windows) => format!("~/{}", rest.display()),
        Some(rest) => format!("%USERPROFILE%\\{}", rest.display()),
        None => at.display().to_string(),
    }
}

/// A version's numbers: `v22.1.0` is [22, 1, 0].
fn numbers(version: &str) -> Vec<u32> {
    version.trim().trim_start_matches(['v', 'g', 'o']).split(['.', '-', ' ', '+']).map_while(|p| p.parse().ok()).collect()
}

pub(crate) fn at_least(have: &str, need: &str) -> bool {
    need.is_empty() || {
        let (have, need) = (numbers(have), numbers(need));
        !have.is_empty() && have >= need
    }
}

/// How long a question to a program (its version, whether it is signed in)
/// is waited for: one that hangs is stopped, and taken as no answer.
pub(crate) const ASKED: Duration = Duration::from_secs(15);

/// What a command printed and how it ended, if it ends within `limit`; one
/// that runs on longer is stopped, and gives nothing.
pub(crate) fn finished(mut command: Command, limit: Duration) -> Option<std::process::Output> {
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().ok()?;
    let read = |pipe: Option<Box<dyn std::io::Read + Send>>| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            if let Some(mut pipe) = pipe {
                let _ = pipe.read_to_end(&mut bytes);
            }
            bytes
        })
    };
    let stdout = read(child.stdout.take().map(|p| Box::new(p) as Box<dyn std::io::Read + Send>));
    let stderr = read(child.stderr.take().map(|p| Box::new(p) as Box<dyn std::io::Read + Send>));
    let started = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(std::process::Output { status, stdout: stdout.join().ok()?, stderr: stderr.join().ok()? }),
            Ok(None) if started.elapsed() < limit => std::thread::sleep(Duration::from_millis(20)),
            // What it started may hold its output open: the readers are let go, not waited for.
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// What a program prints, if it can be started and ends well within a few seconds.
pub(crate) fn output(program: &str, args: &[&str], vars: &[(&str, &str)]) -> Option<String> {
    let path = path();
    let found = if Path::new(program).components().count() > 1 { PathBuf::from(program) } else { every(program, &std::env::split_paths(&path).collect::<Vec<_>>()).into_iter().next()? };
    run(&found.to_string_lossy(), args, vars, &path)
}

/// What a program prints, with `path` as its PATH, if it can be started and ends well within a few seconds.
fn run(program: &str, args: &[&str], vars: &[(&str, &str)], path: &OsString) -> Option<String> {
    let mut command = Command::new(program);
    command.args(args).env("PATH", path).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    command.current_dir(std::env::temp_dir());
    for (key, value) in vars {
        command.env(key, value);
    }
    let mut child = command.spawn().ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = std::io::Read::read_to_string(&mut stdout, &mut text);
        text
    });
    let started = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let text = reader.join().ok()?;
                return status.success().then(|| text.trim().to_string());
            }
            Ok(None) if started.elapsed() < Duration::from_secs(15) => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// The version of a tool found here, or why the one found will not do.
pub(crate) fn found(key: &str) -> (Option<String>, Option<String>) {
    let word = |text: String, at: usize| text.split_whitespace().nth(at).map(str::to_string);
    let version = match key {
        // A startup warning (an extension that will not load) goes elsewhere than the version.
        "php" => output("php", &["-d", "display_errors=stderr", "-d", "display_startup_errors=0", "-r", "echo PHP_VERSION;"], &[]).and_then(|t| last_version(&t)),
        "composer" => output("composer", &["--version", "--no-ansi"], &[("COMPOSER_ALLOW_SUPERUSER", "1")])
            .and_then(|t| t.lines().find_map(|l| l.strip_prefix("Composer version ").and_then(|v| v.split_whitespace().next()).map(str::to_string))),
        "node" => output("node", &["--version"], &[]).and_then(|t| last_version(&t)),
        "pnpm" => output("pnpm", &["--version"], &[]).and_then(|t| last_version(&t)),
        "go" => output("go", &["env", "GOVERSION"], &[("GOTOOLCHAIN", "local")]).and_then(|t| last_version(&t)),
        "rust" => {
            let cargo = output("cargo", &["--version"], &[]).and_then(|t| word(t, 1));
            // rustup installs the Rust an app asks for by itself; another Cargo must be new enough.
            let rustup = output("rustup", &["--version"], &[]).is_some();
            return match cargo {
                Some(have) if !rustup && !at_least(&have, RUST_NEED) => {
                    (Some(have.clone()), Some(said!("Rust {have} is installed without rustup, and Laravel for Rust needs Rust {need} or later. Install rustup: it installs the Rust each app asks for.", have = have, need = RUST_NEED)))
                }
                Some(have) => (Some(have), None),
                None if rustup => (None, Some(said!("rustup is installed with no Rust yet: run `rustup default stable`.").into())),
                None => (None, None),
            };
        }
        "cc" => return c_compiler(),
        "laravel" => {
            return match laravel_cli() {
                Ok((_, said)) => (word(said.clone(), 2).or(Some(said)), None),
                Err(NoLaravelCli::Other { at, said }) => {
                    let at = shown(&at);
                    let problem = if said.starts_with("Laravel Installer") {
                        said!("The only `laravel` here, at {at}, is Laravel's older installer (it says “{said}”), which makes PHP apps only. Install the Laravel CLI beside it: Highlevel finds it in ~/.laravel/bin, wherever the other one is on your PATH.", at = at, said = said)
                    } else {
                        said!("The only `laravel` here, at {at}, is not the Laravel CLI (it says “{said}”). Install the Laravel CLI beside it: Highlevel finds it in ~/.laravel/bin, wherever the other one is on your PATH.", at = at, said = said)
                    };
                    (None, Some(problem))
                }
                Err(NoLaravelCli::Missing) => (None, None),
            };
        }
        "claude" => output(&Harness::Claude.program(), &["--version"], &[]).and_then(|t| word(t, 0)),
        "opencode" => output(&Harness::OpenCode.program(), &["--version"], &[]).and_then(|t| t.split_whitespace().last().map(|v| v.trim_start_matches('v').to_string())),
        // The first word that reads as a version: `grok 2.0.15`, or `v2.0.15`.
        "grok" => output(&Harness::Grok.program(), &["--version"], &[])
            .and_then(|t| t.split_whitespace().map(|w| w.trim_start_matches('v')).find(|w| w.starts_with(|c: char| c.is_ascii_digit())).map(str::to_string)),
        "cloud" => {
            let (version, problem) = crate::deploy::found();
            // Laravel Cloud's CLI runs on Node.js 22 or later: with an older one it is said before it is installed, or why it does not answer.
            if version.is_none() && problem.is_none() {
                if let Some(node) = output("node", &["--version"], &[]).and_then(|t| last_version(&t)).filter(|v| !at_least(v, "22")) {
                    return (None, Some(said!("Laravel Cloud's CLI needs Node.js 22 or later, and Node.js {node} is installed here. Install a newer Node.js first.", node = node)));
                }
            }
            return (version, problem);
        }
        _ => None,
    };
    (version, None)
}

/// A C compiler and linker, which Rust links each app with: its version,
/// or why there is none.
fn c_compiler() -> (Option<String>, Option<String>) {
    if cfg!(windows) {
        // The Visual Studio Build Tools' C++ linker, as rustup looks for it.
        let programs = std::env::var_os("ProgramFiles(x86)").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Program Files (x86)"));
        let vswhere = programs.join(r"Microsoft Visual Studio\Installer\vswhere.exe");
        let at = output(&vswhere.to_string_lossy(), &["-latest", "-products", "*", "-requires", "Microsoft.VisualStudio.Component.VC.Tools.x86.x64", "-property", "catalog_productDisplayVersion"], &[]);
        return match at.filter(|v| !v.is_empty()) {
            Some(version) => (Some(version), None),
            None => (None, Some(said!("Rust links apps with the Visual Studio Build Tools' C++ linker, which is not installed. Install them, with “Desktop development with C++”.").into())),
        };
    }
    if cfg!(target_os = "macos") {
        // `cc` is there on every Mac, and asks for the Command Line Tools when they are not.
        if output("xcode-select", &["-p"], &[]).is_none() {
            return (None, Some(said!("Rust links apps with Apple’s Command Line Tools, which are not installed. Installing them opens a window of macOS’s own; it takes a few minutes.").into()));
        }
    }
    match output("cc", &["--version"], &[]) {
        Some(said) => (said.lines().next().and_then(|l| last_version(l)).or(Some("installed".into())), None),
        None if cfg!(target_os = "macos") => (None, None),
        None => (None, Some(said!("Rust links apps with the system's C compiler, `cc`, which is not installed. Install your system's build tools as an administrator: `sudo apt install build-essential` on Debian and Ubuntu, `sudo dnf install gcc` on Fedora.").into())),
    }
}

/// Whether a tool will do here: None when it will, or what is wrong, in words.
pub fn tool_problem(key: &str) -> Option<String> {
    let tool = TOOLS.iter().find(|t| t.key == key)?;
    let (version, problem) = found(key);
    problem.or_else(|| match &version {
        Some(have) if !at_least(have, tool.need) => Some(said!("{name} {have} is installed; {name} {need} or later is needed.", name = tool.name, have = have, need = tool.need)),
        Some(_) => None,
        None => Some(said!("{name} is not found on this computer.", name = tool.name)),
    })
}

/// How a tool is installed on this computer: the command, as it is shown
/// and run, and what it does. None where it is installed by hand.
pub fn recipe(key: &str) -> Option<(String, &'static str)> {
    if let Some(instead) = std::env::var(format!("{INSTEAD}{}", key.to_ascii_uppercase())).ok().filter(|c| !c.is_empty()) {
        return Some((instead, said!("A stand-in for the installer.")));
    }
    let os = if cfg!(target_os = "macos") { "mac" } else if cfg!(windows) { "windows" } else { "linux" };
    let php = said!("Laravel's own installer, php.new: PHP 8.4, Composer and the Laravel installer, in your home folder.");
    let found = match (key, os) {
        ("php" | "composer", "windows") => ("Set-ExecutionPolicy Bypass -Scope Process -Force; [System.Net.ServicePointManager]::SecurityProtocol = [System.Net.ServicePointManager]::SecurityProtocol -bor 3072; iex ((New-Object System.Net.WebClient).DownloadString('https://php.new/install/windows/8.4'))".to_string(), php),
        ("php" | "composer", os) => (format!("/bin/bash -c \"$(curl -fsSL https://php.new/install/{os}/8.4)\""), php),
        ("node", "windows") => ("winget install --id OpenJS.NodeJS.LTS -e --accept-source-agreements --accept-package-agreements".to_string(), said!("The LTS release of Node.js, with winget. Windows may ask to allow it.")),
        ("node", _) => (
            "export NVM_DIR=\"$HOME/.nvm\" && curl -fsSL https://raw.githubusercontent.com/nvm-sh/nvm/v0.40.3/install.sh | bash && . \"$NVM_DIR/nvm.sh\" && nvm install --lts".to_string(),
            said!("nvm, then the LTS release of Node.js with it, in your home folder."),
        ),
        ("pnpm", "windows") => ("Invoke-WebRequest https://get.pnpm.io/install.ps1 -UseBasicParsing | Invoke-Expression".to_string(), said!("pnpm's own installer, in your home folder.")),
        ("pnpm", _) => ("curl -fsSL https://get.pnpm.io/install.sh | sh -".to_string(), "pnpm's own installer, in your home folder."),
        ("go", "windows") => ("winget install --id GoLang.Go -e --accept-source-agreements --accept-package-agreements".to_string(), said!("The latest Go, with winget. Windows may ask to allow it.")),
        ("go", os) => {
            let os = if os == "mac" { "darwin" } else { "linux" };
            (
                format!("arch=$(uname -m); case $arch in x86_64) arch=amd64;; aarch64|arm64) arch=arm64;; esac; version=$(curl -fsSL 'https://go.dev/VERSION?m=text' | head -n 1) && mkdir -p \"$HOME/.local\" && rm -rf \"$HOME/.local/go\" && curl -fsSL \"https://go.dev/dl/$version.{os}-$arch.tar.gz\" | tar -xz -C \"$HOME/.local\" && \"$HOME/.local/go/bin/go\" version"),
                said!("The latest Go, from go.dev, into ~/.local/go."),
            )
        }
        ("rust", "windows") => ("winget install --id Rustlang.Rustup -e --accept-source-agreements --accept-package-agreements".to_string(), said!("rustup, which installs Rust, with winget. Windows may ask to allow it.")),
        ("rust", _) => ("curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y".to_string(), said!("rustup, Rust's own installer, and the stable Rust with it, in your home folder.")),
        ("cc", "windows") => (
            "winget install --id Microsoft.VisualStudio.2022.BuildTools -e --accept-source-agreements --accept-package-agreements --override \"--quiet --wait --norestart --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended\"".to_string(),
            "The Visual Studio Build Tools, with their C++ linker, with winget. Windows asks to allow it, and it takes a while.",
        ),
        ("cc", "mac") => ("xcode-select --install".to_string(), said!("Apple’s Command Line Tools. macOS opens a window of its own to install them: answer it, then check again here.")),
        // Installed with the system's package manager, as an administrator: by hand.
        ("cc", _) => return None,
        ("laravel", "windows") => (LARAVEL_INSTALL_WINDOWS.to_string(), said!("The Laravel CLI's own installer, into %USERPROFILE%\\.laravel\\bin.")),
        ("laravel", _) => (LARAVEL_INSTALL.to_string(), said!("The Laravel CLI's own installer, into ~/.laravel/bin.")),
        ("claude", "windows") => ("irm https://claude.ai/install.ps1 | iex".to_string(), said!("Claude Code's own installer, in your home folder.")),
        ("claude", _) => ("curl -fsSL https://claude.ai/install.sh | bash".to_string(), said!("Claude Code's own installer, in your home folder.")),
        ("opencode", "windows") => return None,
        ("opencode", _) => ("curl -fsSL https://opencode.ai/v2/install | bash".to_string(), said!("OpenCode's own installer, in your home folder.")),
        ("grok", "windows") => ("irm https://x.ai/cli/unified/install.ps1 | iex".to_string(), said!("Grok Build's own installer, in your home folder.")),
        ("grok", _) => ("curl -fsSL https://x.ai/cli/unified/install.sh | bash".to_string(), said!("Grok Build's own installer, in your home folder.")),
        ("cloud", "windows") => ("npm install --global @laravel/cloud-cli".to_string(), said!("Laravel Cloud's CLI, from npm, for your user. It needs Node.js 22 or later.")),
        ("cloud", _) => ("npm install --global --prefix \"$HOME/.local\" @laravel/cloud-cli".to_string(), said!("Laravel Cloud's CLI, from npm, into ~/.local. It needs Node.js 22 or later.")),
        _ => return None,
    };
    Some(found)
}

/// Every tool as it stands here, and which kinds of app can be made.
pub fn tools() -> Value {
    forget();
    let checks: Vec<_> = TOOLS.iter().map(|t| (t.key, std::thread::spawn(move || found(t.key)))).collect();
    let mut found_at = std::collections::HashMap::new();
    for (key, check) in checks {
        found_at.insert(key, check.join().unwrap_or((None, None)));
    }
    let mut ok_at = std::collections::HashMap::new();
    let tools: Vec<Value> = TOOLS
        .iter()
        .map(|t| {
            let (version, problem) = found_at.remove(t.key).unwrap_or((None, None));
            let problem = problem.or_else(|| match &version {
                Some(have) if !at_least(have, t.need) => Some(said!("{name} {have} is installed; {name} {need} or later is needed.", name = t.name, have = have, need = t.need)),
                _ => None,
            });
            let ok = version.is_some() && problem.is_none();
            ok_at.insert(t.key, ok);
            let install = recipe(t.key).map(|(script, note)| json!({ "script": script, "note": note }));
            json!({ "key": t.key, "name": t.name, "about": t.about, "need": t.need, "version": version, "ok": ok, "problem": problem, "install": install, "link": t.link })
        })
        .collect();
    let stacks: Vec<Value> = STACKS
        .iter()
        .map(|(key, name, framework, needs)| json!({ "key": key, "name": name, "framework": framework, "needs": needs, "ready": needs.iter().all(|n| ok_at.get(n) == Some(&true)) }))
        .collect();
    let os = if cfg!(target_os = "macos") { "macos" } else if cfg!(windows) { "windows" } else { "linux" };
    json!({ "os": os, "tools": tools, "stacks": stacks })
}

/// The installs started from the console: one at a time, its output shown as it comes.
pub struct Setup {
    job: Arc<Make>,
    /// The tool being installed, or last installed.
    key: Mutex<Option<String>>,
    /// Once an install has ended well: its run, and what is still wrong with the tool, if anything.
    checked: Mutex<Option<(u64, Option<String>)>>,
}

impl Setup {
    pub fn new() -> Arc<Setup> {
        Arc::new(Setup { job: Make::new(&home().unwrap_or_else(std::env::temp_dir)), key: Mutex::new(None), checked: Mutex::new(None) })
    }

    /// The install's lines since `after`, and how it stands. An installer
    /// that ends well has installed nothing when its download failed, or put
    /// its tool behind an older one: the tool is looked for once it ends, and
    /// the install fails where it will not do, with why.
    pub fn log(&self, after: usize) -> Value {
        let mut out = self.job.status(after);
        let key = self.key.lock().unwrap_or_else(|e| e.into_inner()).clone();
        out["key"] = json!(key);
        if out["running"] == json!(false) && out["ok"] == json!(true) {
            if let (Some(key), Some(run)) = (key, out["run"].as_u64()) {
                let mut checked = self.checked.lock().unwrap_or_else(|e| e.into_inner());
                if checked.as_ref().map(|c| c.0) != Some(run) {
                    forget();
                    *checked = Some((run, tool_problem(&key)));
                }
                if let Some((_, Some(problem))) = checked.as_ref() {
                    out["ok"] = json!(false);
                    out["still"] = json!(said!("The installer ended without an error, and this is still so: {problem} Its output above may say why: a download that failed, or a step it asks you to take.", problem = problem));
                }
            }
        }
        out
    }

    pub fn install(&self, key: &str) -> Result<(), String> {
        let tool = TOOLS.iter().find(|t| t.key == key).ok_or_else(|| said!("`{key}` is not a tool Setup installs.", key = key))?;
        let (script, _) = recipe(key).ok_or_else(|| said!("{name} is installed by hand here: {link}", name = tool.name, link = tool.link))?;
        let mut command = if cfg!(windows) {
            let mut c = Command::new("powershell");
            c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &script]);
            c
        } else {
            // pipefail: `curl … | sh` fails when the download does, not only when `sh` does.
            let c = if Path::new("/bin/bash").exists() {
                let mut c = Command::new("/bin/bash");
                c.args(["-o", "pipefail", "-c", &script]);
                c
            } else {
                let mut c = Command::new("/bin/sh");
                c.args(["-c", &script]);
                c
            };
            c
        };
        command.current_dir(home().unwrap_or_else(std::env::temp_dir));
        // Nobody is there to answer an installer's questions.
        command.env("CI", "1").env("NONINTERACTIVE", "1");
        self.job.spawn(command, script.clone(), &format!("the {} installer", tool.name))?;
        *self.key.lock().unwrap_or_else(|e| e.into_inner()) = Some(key.to_string());
        Ok(())
    }

    pub fn stop(&self) {
        self.job.stop();
    }
}

// ------------------------------------------------------------ at a terminal

/// What `highlevel setup` was told on its command line.
pub struct Wanted<'a> {
    /// The kind of app to set up for: `php`, `go` or `rust`. None asks.
    pub stack: Option<&'a str>,
    /// The agent to install: `claude`, `opencode`, `grok` or `none`. None asks.
    pub agent: Option<&'a str>,
    /// Install without asking: every `y/n` is taken as yes.
    pub yes: bool,
}

/// How the guide ended.
#[derive(Debug, PartialEq)]
pub enum Guided {
    /// Every tool the stack needs is here.
    Ready,
    /// Some are still missing: declined, installed by hand, or an install failed.
    Missing(Vec<&'static str>),
    /// Nothing was chosen: later.
    Later,
}

/// The agents `setup` offers, as the console's Setup does, with none last.
const AGENTS: [(&str, &str, &str); 4] = [
    ("claude", "Claude Code", "signed in with your Claude account (recommended)"),
    ("opencode", "OpenCode", "with the model provider you choose"),
    ("grok", "Grok Build", "signed in with your Grok account or an xAI API key"),
    ("none", "None for now", "the console works without one, and Setup adds one later"),
];

/// The kinds of app `setup` offers, with later last.
const KINDS: [(&str, &str, &str); 4] = [
    ("php", "PHP", "Laravel: PHP, Composer, Node.js and pnpm"),
    ("go", "Go", "Laravel for Go: the Laravel CLI, Go and Node.js"),
    ("rust", "Rust", "Laravel for Rust: the Laravel CLI, Rust, a C compiler and Node.js"),
    ("later", "Later", "nothing now: `highlevel setup` asks again"),
];

/// A tool as it stands here: its version where it will do, or what is wrong.
fn stands(tool: &Tool) -> Result<String, String> {
    let (version, problem) = found(tool.key);
    if let Some(problem) = problem {
        return Err(problem);
    }
    match version {
        Some(have) if !at_least(&have, tool.need) => Err(format!("{name} {have} is installed; {name} {need} or later is needed.", name = tool.name, need = tool.need)),
        Some(have) => Ok(have),
        None => Err("not found on this computer.".to_string()),
    }
}

/// `PHP 8.4.1`, or the name alone where the tool says no version.
fn named(tool: &Tool, version: &str) -> String {
    if version.is_empty() || version == "installed" {
        tool.name.to_string()
    } else {
        format!("{} {version}", tool.name)
    }
}

/// `PHP`, `PHP and Composer`, `A, B and C`.
fn listed(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => one.to_string(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// Runs a tool's installer, each line it prints shown as it comes, and says
/// whether the tool is here afterwards. This is the console's own install:
/// the same command, and the same look for the tool once it ends.
fn install_shown(ask: &mut crate::wizard::Ask, key: &str) -> Result<(), String> {
    let setup = Setup::new();
    setup.install(key)?;
    let mut after = 0;
    loop {
        let log = setup.log(after);
        for line in log["lines"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            ask.quoted(line);
        }
        after = log["next"].as_u64().unwrap_or(after as u64) as usize;
        if log["running"] != json!(true) {
            return match (log["ok"].as_bool(), log["still"].as_str()) {
                (Some(true), _) => Ok(()),
                (_, Some(still)) => Err(still.to_string()),
                _ => Err("The installer ended with an error. What it printed above may say why.".to_string()),
            };
        }
        std::thread::sleep(Duration::from_millis(120));
    }
}

/// How every kind of app stands on this computer, with nothing asked and
/// nothing installed: what `setup` shows away from a terminal.
pub fn standing(ask: &mut crate::wizard::Ask) {
    forget();
    for (i, (_, name, _, needs)) in STACKS.iter().filter(|(key, ..)| !key.starts_with("agent")).enumerate() {
        if i > 0 {
            ask.gap();
        }
        ask.say(&format!("For {name} apps"));
        for tool in needs.iter().filter_map(|key| TOOLS.iter().find(|t| t.key == *key)) {
            match stands(tool) {
                Ok(version) => ask.say(&format!("  ✓ {}", named(tool, &version))),
                Err(problem) => ask.say(&format!("  ✗ {}: {problem}", tool.name)),
            }
        }
    }
    ask.gap();
    ask.say("Nothing is installed without a yes: `highlevel setup` at a terminal asks before each, and `highlevel setup --stack php --yes` asks nothing.");
}

/// `highlevel setup` at a terminal: what a kind of app needs on this
/// computer, each tool that is missing installed by its own installer once
/// the answer to `Install it? [Y/n]` is yes, then an agent if one is wanted.
/// Nothing is installed without a yes, or `--yes`.
pub fn guide(ask: &mut crate::wizard::Ask, wanted: &Wanted, asks: bool) -> Result<Guided, crate::wizard::Ended> {
    forget();
    let stack = match wanted.stack {
        Some(stack) => stack.to_string(),
        None if asks => ask.choose("Which kind of app will you make first?", &KINDS, 0)?,
        None => "php".to_string(),
    };
    if stack == "later" {
        ask.gap();
        ask.say("Later: `highlevel setup` asks again, and so does Setup in the console (`highlevel dev`).");
        return Ok(Guided::Later);
    }
    let Some((_, name, _, needs)) = STACKS.iter().find(|(key, ..)| *key == stack) else {
        ask.say(&format!("error: `{stack}` is not a kind of app. Use php, go or rust."));
        return Ok(Guided::Missing(Vec::new()));
    };
    let mut missing = steps(ask, &format!("For {name} apps"), needs, wanted.yes, asks)?;

    // An agent is optional: asked for at a terminal, or named with `--agent`.
    let agent = match wanted.agent {
        Some(agent) => agent.to_string(),
        None if asks && !wanted.yes => {
            ask.gap();
            ask.say("An agent builds the app with you in the console. It is optional.");
            ask.choose("Which agent?", &AGENTS, 0)?
        }
        None => "none".to_string(),
    };
    if agent != "none" {
        match TOOLS.iter().find(|t| t.key == agent && AGENTS.iter().any(|(key, ..)| *key == t.key)) {
            // An agent that is missing does not keep the stack from being ready.
            Some(tool) => {
                steps(ask, "The agent", &[tool.key], wanted.yes, asks)?;
            }
            None => ask.say(&format!("error: `{agent}` is not an agent Setup installs. Use claude, opencode, grok or none.")),
        }
    }

    missing.retain(|key| TOOLS.iter().find(|t| t.key == *key).is_some_and(|t| stands(t).is_err()));
    ask.gap();
    if missing.is_empty() {
        ask.say(&format!("✓ This computer is ready to make {name} apps."));
        ask.say("Next: `highlevel dev` opens the console in your browser, to make your first project.");
        Ok(Guided::Ready)
    } else {
        let names: Vec<&str> = missing.iter().filter_map(|key| TOOLS.iter().find(|t| t.key == *key)).map(|t| t.name).collect();
        ask.say(&format!("Still needed for {name} apps: {}.", listed(&names)));
        ask.say("Next: `highlevel setup` asks again; Setup in the console (`highlevel dev`) installs them too.");
        Ok(Guided::Missing(missing))
    }
}

/// The tools named, as they stand, and each missing one installed if the
/// answer is yes. Gives back the ones still missing.
fn steps(ask: &mut crate::wizard::Ask, heading: &str, needs: &[&'static str], yes: bool, asks: bool) -> Result<Vec<&'static str>, crate::wizard::Ended> {
    let tools: Vec<&Tool> = needs.iter().filter_map(|key| TOOLS.iter().find(|t| t.key == *key)).collect();
    ask.gap();
    ask.say(heading);
    let mut missing: Vec<&Tool> = Vec::new();
    for tool in &tools {
        match stands(tool) {
            Ok(version) => ask.say(&format!("  ✓ {}", named(tool, &version))),
            Err(problem) => {
                ask.say(&format!("  ✗ {}: {problem}", tool.name));
                missing.push(tool);
            }
        }
    }
    // One installer may bring several tools: PHP and Composer come together.
    let mut done: Vec<&'static str> = Vec::new();
    for tool in &missing {
        if done.contains(&tool.key) || stands(tool).is_ok() {
            continue;
        }
        let Some((script, note)) = recipe(tool.key) else {
            ask.gap();
            ask.say(&format!("{} is installed by hand on this computer: {}", tool.name, tool.link));
            continue;
        };
        let together: Vec<&&Tool> = missing.iter().filter(|other| recipe(other.key).is_some_and(|(s, _)| s == script)).collect();
        done.extend(together.iter().map(|t| t.key));
        let names = listed(&together.iter().map(|t| t.name).collect::<Vec<_>>());
        ask.gap();
        ask.say(&names);
        ask.say(&format!("  {note}"));
        ask.command(&script);
        let go = if yes {
            true
        } else if asks {
            ask.yes(&format!("Install {names}?"), true)?
        } else {
            false
        };
        if !go {
            ask.say(&format!("  – Not installed. By hand: {}", tool.link));
            continue;
        }
        forget();
        match install_shown(ask, tool.key) {
            Ok(()) => {
                forget();
                for each in &together {
                    match stands(each) {
                        Ok(version) => ask.say(&format!("  ✓ {}", named(each, &version))),
                        Err(problem) => ask.say(&format!("  ✗ {}: {problem}", each.name)),
                    }
                }
            }
            Err(why) => {
                ask.say(&format!("  ✗ {why}"));
                ask.say(&format!("    By hand: {}", tool.link));
            }
        }
    }
    forget();
    Ok(tools.iter().filter(|t| stands(t).is_err()).map(|t| t.key).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_by_their_numbers() {
        assert!(at_least("8.3.6", "8.3"));
        assert!(at_least("22.1.0", "20"));
        assert!(!at_least("18.19.0", "20"));
        assert!(at_least("anything", ""));
        assert!(!at_least("", "2"));
    }

    #[test]
    fn every_tool_says_how_it_is_installed_or_where() {
        for tool in TOOLS {
            // A C compiler on Linux comes from the system's packages, which need root: its problem says how.
            let by_hand = cfg!(windows) || (tool.key == "cc" && cfg!(target_os = "linux"));
            assert!(recipe(tool.key).is_some() || by_hand, "{}", tool.key);
            assert!(tool.link.starts_with("https://"), "{}", tool.key);
        }
        for (_, _, _, needs) in STACKS {
            assert!(needs.iter().all(|n| TOOLS.iter().any(|t| t.key == *n)));
        }
    }
}
