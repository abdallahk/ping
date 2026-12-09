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

pub const TOOLS: [Tool; 11] = [
    Tool { key: "php", name: "PHP", about: "runs Laravel apps", need: "8.3", link: "https://www.php.net/downloads" },
    Tool { key: "composer", name: "Composer", about: "installs PHP packages", need: "2", link: "https://getcomposer.org/download/" },
    Tool { key: "node", name: "Node.js", about: "builds the pages", need: "20", link: "https://nodejs.org/en/download" },
    Tool { key: "pnpm", name: "pnpm", about: "installs the starter kit's components", need: "", link: "https://pnpm.io/installation" },
    Tool { key: "go", name: "Go", about: "runs Laravel for Go apps", need: "", link: "https://go.dev/dl/" },
    Tool { key: "rust", name: "Rust", about: "runs Laravel for Rust apps", need: "", link: "https://rustup.rs" },
    Tool { key: "laravel", name: "Laravel CLI", about: "makes Go and Rust apps", need: "", link: "https://laravel.com/rust/docs/installation" },
    Tool { key: "claude", name: "Claude Code", about: "an agent, signed in with your Claude account", need: "", link: "https://docs.claude.com/en/docs/claude-code/setup" },
    Tool { key: "opencode", name: "OpenCode", about: "an agent, with the model provider you choose", need: "", link: "https://opencode.ai/docs" },
    Tool { key: "grok", name: "Grok Build", about: "an agent, signed in with your Grok account or an xAI API key", need: "", link: "https://docs.x.ai/build/overview" },
    Tool { key: "cloud", name: "Laravel Cloud CLI", about: "deploys the app to Laravel Cloud", need: "", link: crate::deploy::DOCS },
];

/// What each kind of app needs: its key, its name, its framework and its tools.
pub const STACKS: [(&str, &str, &str, &[&str]); 6] = [
    ("php", "PHP", "Laravel", &["php", "composer", "node", "pnpm"]),
    ("go", "Go", "Laravel for Go", &["laravel", "go", "node"]),
    ("rust", "Rust", "Laravel for Rust", &["laravel", "rust", "node"]),
    ("agent", "Agent", "Claude Code", &["claude"]),
    ("agent-opencode", "Agent", "OpenCode", &["opencode"]),
    ("agent-grok", "Agent", "Grok Build", &["grok"]),
];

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

/// The PATH for the programs the console starts: its own, then the folders
/// the installers use that are there and not on it already.
pub fn path() -> OsString {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    for dir in installed_in() {
        if dir.is_dir() && !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    std::env::join_paths(dirs).unwrap_or_else(|_| std::env::var_os("PATH").unwrap_or_default())
}

/// How the Laravel CLI is installed: its own installer, which puts it in
/// `~/.laravel/bin`.
pub const LARAVEL_INSTALL: &str = "curl -fsSL https://laravel.com/install.sh | sh";
pub const LARAVEL_INSTALL_WINDOWS: &str = "irm https://laravel.com/install.ps1 | iex";

/// The Laravel CLI's installer for this computer.
pub fn laravel_install() -> &'static str {
    if cfg!(windows) {
        LARAVEL_INSTALL_WINDOWS
    } else {
        LARAVEL_INSTALL
    }
}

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

fn at_least(have: &str, need: &str) -> bool {
    need.is_empty() || {
        let (have, need) = (numbers(have), numbers(need));
        !have.is_empty() && have >= need
    }
}

/// What a program prints, if it can be started and ends well within a few seconds.
pub(crate) fn output(program: &str, args: &[&str], vars: &[(&str, &str)]) -> Option<String> {
    let mut command = Command::new(program);
    command.args(args).env("PATH", path()).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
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
fn found(key: &str) -> (Option<String>, Option<String>) {
    let word = |text: String, at: usize| text.split_whitespace().nth(at).map(str::to_string);
    let version = match key {
        "php" => output("php", &["-r", "echo PHP_VERSION;"], &[]),
        "composer" => output("composer", &["--version", "--no-ansi"], &[("COMPOSER_ALLOW_SUPERUSER", "1")])
            .and_then(|t| t.lines().find_map(|l| l.strip_prefix("Composer version ").and_then(|v| v.split_whitespace().next()).map(str::to_string))),
        "node" => output("node", &["--version"], &[]).map(|v| v.trim_start_matches('v').to_string()),
        "pnpm" => output("pnpm", &["--version"], &[]),
        "go" => output("go", &["env", "GOVERSION"], &[("GOTOOLCHAIN", "local")]).map(|v| v.trim_start_matches("go").to_string()),
        "rust" => output("cargo", &["--version"], &[]).and_then(|t| word(t, 1)),
        "laravel" => {
            return match laravel_cli() {
                Ok((_, said)) => (word(said.clone(), 2).or(Some(said)), None),
                Err(NoLaravelCli::Other { at, said }) => {
                    let why = other_laravel(&at, &said);
                    let why = why[..1].to_uppercase() + &why[1..];
                    (None, Some(format!("{why}. Install the Laravel CLI beside it: Highlevel finds it in ~/.laravel/bin, wherever the other one is on your PATH.")))
                }
                Err(NoLaravelCli::Missing) => (None, None),
            };
        }
        "claude" => output(&Harness::Claude.program(), &["--version"], &[]).and_then(|t| word(t, 0)),
        "opencode" => output(&Harness::OpenCode.program(), &["--version"], &[]).and_then(|t| t.split_whitespace().last().map(|v| v.trim_start_matches('v').to_string())),
        // The first word that reads as a version: `grok 2.0.15`, or `v2.0.15`.
        "grok" => output(&Harness::Grok.program(), &["--version"], &[])
            .and_then(|t| t.split_whitespace().map(|w| w.trim_start_matches('v')).find(|w| w.starts_with(|c: char| c.is_ascii_digit())).map(str::to_string)),
        "cloud" => return crate::deploy::found(),
        _ => None,
    };
    (version, None)
}

/// How a tool is installed on this computer: the command, as it is shown
/// and run, and what it does. None where it is installed by hand.
pub fn recipe(key: &str) -> Option<(String, &'static str)> {
    if let Some(instead) = std::env::var(format!("{INSTEAD}{}", key.to_ascii_uppercase())).ok().filter(|c| !c.is_empty()) {
        return Some((instead, "A stand-in for the installer."));
    }
    let os = if cfg!(target_os = "macos") { "mac" } else if cfg!(windows) { "windows" } else { "linux" };
    let php = "Laravel's own installer, php.new: PHP 8.4, Composer and the Laravel installer, in your home folder.";
    let found = match (key, os) {
        ("php" | "composer", "windows") => ("Set-ExecutionPolicy Bypass -Scope Process -Force; [System.Net.ServicePointManager]::SecurityProtocol = [System.Net.ServicePointManager]::SecurityProtocol -bor 3072; iex ((New-Object System.Net.WebClient).DownloadString('https://php.new/install/windows/8.4'))".to_string(), php),
        ("php" | "composer", os) => (format!("/bin/bash -c \"$(curl -fsSL https://php.new/install/{os}/8.4)\""), php),
        ("node", "windows") => ("winget install --id OpenJS.NodeJS.LTS -e --accept-source-agreements --accept-package-agreements".to_string(), "The LTS release of Node.js, with winget. Windows may ask to allow it."),
        ("node", _) => (
            "export NVM_DIR=\"$HOME/.nvm\" && curl -fsSL https://raw.githubusercontent.com/nvm-sh/nvm/v0.40.3/install.sh | bash && . \"$NVM_DIR/nvm.sh\" && nvm install --lts".to_string(),
            "nvm, then the LTS release of Node.js with it, in your home folder.",
        ),
        ("pnpm", "windows") => ("Invoke-WebRequest https://get.pnpm.io/install.ps1 -UseBasicParsing | Invoke-Expression".to_string(), "pnpm's own installer, in your home folder."),
        ("pnpm", _) => ("curl -fsSL https://get.pnpm.io/install.sh | sh -".to_string(), "pnpm's own installer, in your home folder."),
        ("go", "windows") => ("winget install --id GoLang.Go -e --accept-source-agreements --accept-package-agreements".to_string(), "The latest Go, with winget. Windows may ask to allow it."),
        ("go", os) => {
            let os = if os == "mac" { "darwin" } else { "linux" };
            (
                format!("arch=$(uname -m); case $arch in x86_64) arch=amd64;; aarch64|arm64) arch=arm64;; esac; version=$(curl -fsSL 'https://go.dev/VERSION?m=text' | head -n 1) && mkdir -p \"$HOME/.local\" && rm -rf \"$HOME/.local/go\" && curl -fsSL \"https://go.dev/dl/$version.{os}-$arch.tar.gz\" | tar -xz -C \"$HOME/.local\" && \"$HOME/.local/go/bin/go\" version"),
                "The latest Go, from go.dev, into ~/.local/go.",
            )
        }
        ("rust", "windows") => ("winget install --id Rustlang.Rustup -e --accept-source-agreements --accept-package-agreements".to_string(), "rustup, which installs Rust, with winget."),
        ("rust", _) => ("curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y".to_string(), "rustup, Rust's own installer, and the stable Rust with it, in your home folder."),
        ("laravel", "windows") => (LARAVEL_INSTALL_WINDOWS.to_string(), "The Laravel CLI's own installer, into %USERPROFILE%\\.laravel\\bin."),
        ("laravel", _) => (LARAVEL_INSTALL.to_string(), "The Laravel CLI's own installer, into ~/.laravel/bin."),
        ("claude", "windows") => ("irm https://claude.ai/install.ps1 | iex".to_string(), "Claude Code's own installer, in your home folder."),
        ("claude", _) => ("curl -fsSL https://claude.ai/install.sh | bash".to_string(), "Claude Code's own installer, in your home folder."),
        ("opencode", "windows") => return None,
        ("opencode", _) => ("curl -fsSL https://opencode.ai/v2/install | bash".to_string(), "OpenCode's own installer, in your home folder."),
        ("grok", "windows") => ("irm https://x.ai/cli/unified/install.ps1 | iex".to_string(), "Grok Build's own installer, in your home folder."),
        ("grok", _) => ("curl -fsSL https://x.ai/cli/unified/install.sh | bash".to_string(), "Grok Build's own installer, in your home folder."),
        ("cloud", "windows") => ("npm install --global @laravel/cloud-cli".to_string(), "Laravel Cloud's CLI, from npm, for your user. It needs Node.js 22 or later."),
        ("cloud", _) => ("npm install --global --prefix \"$HOME/.local\" @laravel/cloud-cli".to_string(), "Laravel Cloud's CLI, from npm, into ~/.local. It needs Node.js 22 or later."),
        _ => return None,
    };
    Some(found)
}

/// Every tool as it stands here, and which kinds of app can be made.
pub fn tools() -> Value {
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
                Some(have) if !at_least(have, t.need) => Some(format!("{} {have} is installed; {} {} or later is needed.", t.name, t.name, t.need)),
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
}

impl Setup {
    pub fn new() -> Arc<Setup> {
        Arc::new(Setup { job: Make::new(&home().unwrap_or_else(std::env::temp_dir)), key: Mutex::new(None) })
    }

    /// The install's lines since `after`, and how it stands.
    pub fn log(&self, after: usize) -> Value {
        let mut out = self.job.status(after);
        out["key"] = json!(*self.key.lock().unwrap_or_else(|e| e.into_inner()));
        out
    }

    pub fn install(&self, key: &str) -> Result<(), String> {
        let tool = TOOLS.iter().find(|t| t.key == key).ok_or_else(|| format!("`{key}` is not a tool Setup installs."))?;
        let (script, _) = recipe(key).ok_or_else(|| format!("{} is installed by hand here: {}", tool.name, tool.link))?;
        let mut command = if cfg!(windows) {
            let mut c = Command::new("powershell");
            c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &script]);
            c
        } else {
            let shell = if Path::new("/bin/bash").exists() { "/bin/bash" } else { "/bin/sh" };
            let mut c = Command::new(shell);
            c.args(["-c", &script]);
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
            assert!(recipe(tool.key).is_some() || cfg!(windows), "{}", tool.key);
            assert!(tool.link.starts_with("https://"), "{}", tool.key);
        }
        for (_, _, _, needs) in STACKS {
            assert!(needs.iter().all(|n| TOOLS.iter().any(|t| t.key == *n)));
        }
    }
}
