//! Deploying, piloted with Laravel Cloud.
//!
//! Highlevel deploys through Laravel Cloud's own CLI, `cloud`. It signs in
//! with the browser and keeps its token in its own configuration, so
//! Highlevel holds no secret of Cloud's: it runs `cloud` in the app's
//! folder with `--json` and reads what it says.
//!
//! What is checked first is on this computer and quick: the app, the CLI,
//! and the git repository Cloud deploys from. What Cloud holds, the
//! application, its environment and its deployments, is asked of Cloud.
//!
//! Which application is this app's is settled here, not left to `cloud`:
//! given no application, `cloud deploy` takes an organization's only one,
//! whatever repository it deploys. Here it is the one `.cloud/config.json`
//! names, or else the one that deploys this repository, and `cloud` is
//! given its id.

use crate::make::Make;
use serde_json::{json, Value};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Names a program to run in place of `cloud`: a stand-in, under test.
pub const STAND_IN: &str = "HIGHLEVEL_CLOUD";
/// Where Laravel Cloud's CLI is documented.
pub const DOCS: &str = "https://cloud.laravel.com/docs/api/cli";
/// The regions Laravel Cloud runs in, as its CLI names them.
pub const REGIONS: [(&str, &str); 11] = [
    ("us-east-2", "US East (Ohio)"),
    ("us-east-1", "US East (N. Virginia)"),
    ("ca-central-1", "Canada (Central)"),
    ("eu-central-1", "Europe (Frankfurt)"),
    ("eu-west-1", "Europe (Ireland)"),
    ("eu-west-2", "Europe (London)"),
    ("eu-west-3", "Europe (Paris)"),
    ("me-central-1", "Middle East (UAE)"),
    ("ap-southeast-1", "Asia Pacific (Singapore)"),
    ("ap-southeast-2", "Asia Pacific (Sydney)"),
    ("ap-northeast-1", "Asia Pacific (Tokyo)"),
];
/// The databases a new application can be made with.
pub const DATABASES: [(&str, &str); 3] = [("mysql", "MySQL"), ("postgres", "Postgres"), ("none", "None")];
/// How long a question to Cloud may take.
const PATIENCE: Duration = Duration::from_secs(90);
/// How many deployments are listed.
const LISTED: &str = "15";

pub fn program() -> String {
    std::env::var(STAND_IN).ok().filter(|p| !p.is_empty()).unwrap_or_else(|| "cloud".to_string())
}

/// The version of Laravel Cloud's CLI found here, or why the `cloud` found is not it.
pub fn found() -> (Option<String>, Option<String>) {
    match crate::setup::output(&program(), &["--version"], &[]) {
        Some(said) => match said.split_whitespace().next().and_then(|w| w.strip_prefix("@laravel/cloud-cli/")) {
            Some(version) => (Some(version.to_string()), None),
            None => (None, Some(said!("The `cloud` found here is not Laravel Cloud's CLI: it says “{says}”.", says = said.lines().next().unwrap_or("")))),
        },
        None => (None, None),
    }
}

fn git(root: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(root)
        .env("PATH", crate::setup::path())
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim_end().to_string())
}

/// Where a remote's address points, if Laravel Cloud deploys from there:
/// `git@github.com:acme/shop.git` is GitHub's `acme/shop`.
pub fn repository_of(address: &str) -> Option<(&'static str, String)> {
    let address = address.trim();
    let rest = match address.strip_prefix("git@") {
        Some(rest) => rest.replacen(':', "/", 1),
        None => {
            let rest = address.split_once("://")?.1;
            let (host, path) = rest.split_once('/')?;
            format!("{}/{path}", host.rsplit('@').next().unwrap_or(host))
        }
    };
    let (host, path) = rest.split_once('/')?;
    let provider = match host.split(':').next()?.to_ascii_lowercase().as_str() {
        "github.com" => "github",
        "gitlab.com" => "gitlab",
        "bitbucket.org" => "bitbucket",
        _ => return None,
    };
    let path = path.trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    (parts.len() >= 2).then(|| (provider, parts.join("/")))
}

/// The repository the app is in, as far as a deploy goes.
#[derive(Default)]
pub struct Git {
    pub repo: bool,
    /// Where the app's folder is in the repository, `apps/shop/`, or "".
    pub prefix: String,
    pub branch: Option<String>,
    pub remote: Option<String>,
    pub provider: Option<&'static str>,
    pub repository: Option<String>,
    /// The latest commit, `a1b2c3d Add orders`.
    pub head: Option<String>,
    /// Files changed and not committed.
    pub changed: usize,
    /// Commits not pushed, where the branch has one to push to.
    pub ahead: Option<usize>,
    /// `.cloud/config.json`'s application, where `cloud repo:config` left one.
    pub linked: Option<String>,
}

pub fn git_state(root: &Path) -> Git {
    if git(root, &["rev-parse", "--is-inside-work-tree"]).as_deref() != Some("true") {
        return Git::default();
    }
    let remote = git(root, &["remote", "get-url", "origin"]).filter(|r| !r.is_empty());
    let (provider, repository) = match remote.as_deref().and_then(repository_of) {
        Some((provider, repository)) => (Some(provider), Some(repository)),
        None => (None, None),
    };
    let linked = git(root, &["rev-parse", "--show-toplevel"])
        .and_then(|top| std::fs::read_to_string(PathBuf::from(top).join(".cloud/config.json")).ok())
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .and_then(|config| config["application_id"].as_str().map(str::to_string));
    Git {
        repo: true,
        prefix: git(root, &["rev-parse", "--show-prefix"]).unwrap_or_default(),
        branch: git(root, &["symbolic-ref", "--quiet", "--short", "HEAD"]),
        remote,
        provider,
        repository,
        head: git(root, &["log", "-1", "--format=%h %s"]).filter(|h| !h.is_empty()),
        changed: git(root, &["status", "--porcelain"]).map(|s| s.lines().filter(|l| !l.trim().is_empty()).count()).unwrap_or(0),
        ahead: git(root, &["rev-list", "--count", "@{upstream}..HEAD"]).and_then(|n| n.trim().parse().ok()),
        linked,
    }
}

/// What stands in the way of deploying, from what is on this computer: the
/// step that is missing and what to do. None when nothing does.
pub fn blocked(app: bool, cli: &(Option<String>, Option<String>), git: &Git) -> Option<(&'static str, String)> {
    let push = said!("`gh repo create --private --source . --push` makes a GitHub repository of it and pushes it; or add one you made with `git remote add origin <address>`, then `git push -u origin <branch>`");
    if !app {
        return Some(("app", said!("There is no app here to deploy yet. Make it first: Make the app, or `highlevel new`.").to_string()));
    }
    if cli.0.is_none() {
        let why = cli.1.clone().unwrap_or_else(|| said!("Deploying uses Laravel Cloud's own CLI, which is not installed here.").to_string());
        return Some(("cli", said!("{why} Install it from Settings, or with `npm install -g @laravel/cloud-cli`; it needs Node.js 22 or later.", why = why)));
    }
    if !git.repo {
        return Some(("repo", said!("Laravel Cloud deploys from a git repository, and the app is not in one yet. Make it one with `git init`, `git add -A` and `git commit -m \"First commit\"`; then {push}.", push = push)));
    }
    if git.head.is_none() {
        return Some(("repo", said!("The repository has no commit yet. Commit the app with `git add -A` and `git commit -m \"First commit\"`; then {push}.", push = push)));
    }
    let Some(remote) = &git.remote else {
        return Some(("remote", said!("The repository has no `origin` for Laravel Cloud to deploy from. {push}.", push = capitalized(push))));
    };
    if git.repository.is_none() {
        return Some((
            "remote",
            said!("`origin` is {remote}, which is not on GitHub, GitLab or Bitbucket, where Laravel Cloud deploys from. For GitHub Enterprise or a GitLab of your own, use `cloud ship` and `cloud deploy` in a terminal.", remote = remote),
        ));
    }
    None
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|c| c.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default()
}

/// What a deploy leaves behind: Cloud builds what `origin` holds, so what is
/// not committed, or not pushed, is not in it.
pub fn left_behind(git: &Git) -> Option<String> {
    let branch = git.branch.as_deref().unwrap_or("this branch");
    let mut said = Vec::new();
    if git.changed > 0 {
        said.push(format!("{} not committed", plural(git.changed, "file changed", "files changed")));
    }
    match git.ahead {
        Some(0) => {}
        Some(n) => said.push(format!("{} not pushed", plural(n, "commit", "commits"))),
        None if git.remote.is_some() => said.push(format!("`{branch}` not pushed to `origin` yet")),
        None => {}
    }
    (!said.is_empty()).then(|| format!("{}. Laravel Cloud deploys what `origin/{branch}` holds, without them.", capitalized(&said.join(", and "))))
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// What Laravel Cloud builds: the app's language, and the databases its
/// build has a driver for. Laravel for PHP has every one; a Go app has the
/// drivers its bootstrap registers, and a Rust app those its Cargo features
/// build, as Cloud builds it, with its default features.
#[derive(Debug, PartialEq)]
pub struct Build {
    pub lang: &'static str,
    pub databases: Vec<&'static str>,
}

/// The databases, as `cloud ship` names them, with their drivers' names in Go and in Rust's features.
const DRIVERS: [(&str, &str); 2] = [("postgres", "postgres"), ("mysql", "mysql")];

pub fn build_of(root: &Path) -> Build {
    let lang = crate::doctor::detect(root).map_or("php", |kit| kit.lang);
    let databases = match lang {
        "go" => {
            let mut text = String::new();
            for entry in std::fs::read_dir(root.join("bootstrap")).into_iter().flatten().flatten() {
                if entry.path().extension().is_some_and(|e| e == "go") {
                    text.push_str(&std::fs::read_to_string(entry.path()).unwrap_or_default());
                }
            }
            DRIVERS.iter().filter(|(_, d)| text.contains(&format!("\"go.laravel.com/db/{d}\""))).map(|(db, _)| *db).collect()
        }
        "rust" => {
            let built = crate::gen::rust::built_with(&std::fs::read_to_string(root.join("Cargo.toml")).unwrap_or_default());
            DRIVERS.iter().filter(|(_, d)| built.contains(&format!("database-{d}\""))).map(|(db, _)| *db).collect()
        }
        _ => vec!["mysql", "postgres"],
    };
    Build { lang, databases }
}

/// Why the app cannot use this database on Cloud, and how it can; None when it can.
pub fn unusable(build: &Build, database: &str) -> Option<String> {
    if database == "none" || build.databases.contains(&database) {
        return None;
    }
    let (name, other, other_name) = if database == "mysql" { ("MySQL", "postgres", "Postgres") } else { ("Postgres", "mysql", "MySQL") };
    let or = if build.databases.contains(&other) { format!(" Or make it with {other_name} instead.") } else { String::new() };
    Some(match build.lang {
        "go" => format!(
            "The app's Go build has no {name} driver, so it could not reach a {name} database on Laravel Cloud. Register `{database}.Driver` among the drivers in `bootstrap/app.go`, with `go.laravel.com/db/{database}` imported, run `go mod tidy`, then commit and push it.{or}",
            database = if database == "mysql" { "mysql" } else { "postgres" }
        ),
        "rust" => format!(
            "The app's Rust build has no {name} driver, so it could not reach a {name} database on Laravel Cloud. Add `\"database-{database}\"` to `default` under `[features]` in `Cargo.toml`, then commit and push it.{or}",
            database = if database == "mysql" { "mysql" } else { "postgres" }
        ),
        _ => format!("`{database}` is not a database Laravel Cloud makes: mysql, postgres or none."),
    })
}

/// The database a new application gets: the one the app runs on, where it
/// runs on a server's; else MySQL for PHP, and Postgres for Go and Rust, as
/// Cloud gives a Laravel Go or Rust app, and as their kits are built with.
/// One the app's build can reach, if it can reach either.
pub fn database_for(root: &Path) -> &'static str {
    let build = build_of(root);
    let app = std::fs::read_to_string(root.join(crate::project::DIR).join("app.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok());
    let wanted = match app.as_ref().and_then(|a| a["connections"]["default"].as_str()) {
        Some("pgsql") => "postgres",
        Some("mysql" | "mariadb") => "mysql",
        _ if build.lang == "php" => "mysql",
        _ => "postgres",
    };
    if build.databases.contains(&wanted) {
        wanted
    } else {
        build.databases.first().copied().unwrap_or(wanted)
    }
}

/// Where the app stands for a deploy, from this computer alone: quick, and
/// nothing is asked of Cloud.
pub fn local(root: &Path, app: bool) -> Value {
    let cli = found();
    let git = git_state(root);
    let blocked = blocked(app, &cli, &git);
    let name = root.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let build = build_of(root);
    json!({
        "target": "laravel-cloud",
        "name": "Laravel Cloud",
        "app": app,
        "lang": build.lang,
        "cli": { "version": cli.0, "problem": cli.1, "docs": DOCS },
        "git": {
            "repo": git.repo,
            "branch": git.branch,
            "remote": git.remote,
            "provider": git.provider,
            "repository": git.repository,
            "head": git.head,
            "changed": git.changed,
            "ahead": git.ahead,
            "linked": git.linked,
        },
        "blocked": blocked.map(|(step, why)| json!({ "step": step, "why": why })),
        "left_behind": left_behind(&git),
        "kept": records(root),
        "ship": {
            "name": name,
            "region": REGIONS[0].0,
            "regions": REGIONS.iter().map(|(key, label)| json!({ "key": key, "label": label })).collect::<Vec<_>>(),
            "database": database_for(root),
            "databases": DATABASES.iter().map(|(key, label)| json!({ "key": key, "label": label, "unusable": unusable(&build, key) })).collect::<Vec<_>>(),
        },
    })
}

/// What Cloud's CLI refused with: its error's code, and its words.
#[derive(Debug)]
pub struct Refusal {
    pub code: String,
    pub message: String,
}

/// Ask Cloud's CLI, in the app's folder, and read its answer.
pub fn ask(root: &Path, args: &[&str]) -> Result<Value, Refusal> {
    let mut command = Command::new(program());
    command.args(args).current_dir(root).env("PATH", crate::setup::path()).env("NO_COLOR", "1").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|e| Refusal { code: "missing".to_string(), message: format!("Laravel Cloud's CLI could not be started: {e}.") })?;
    let reading = |stream: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut text = String::new();
            if let Some(mut stream) = stream {
                let _ = stream.read_to_string(&mut text);
            }
            text
        })
    };
    let out = reading(child.stdout.take().map(|s| Box::new(s) as Box<dyn Read + Send>));
    let err = reading(child.stderr.take().map(|s| Box::new(s) as Box<dyn Read + Send>));
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < PATIENCE => std::thread::sleep(Duration::from_millis(25)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Refusal { code: "timeout".to_string(), message: "Laravel Cloud did not answer in time.".to_string() });
            }
        }
    };
    let (out, err) = (out.join().unwrap_or_default(), err.join().unwrap_or_default());
    let last = |text: &str| text.lines().rev().find_map(|l| serde_json::from_str::<Value>(l.trim()).ok());
    if status.success() {
        return last(&out).ok_or_else(|| Refusal { code: "unread".to_string(), message: "Laravel Cloud's CLI answered in a way Highlevel does not read.".to_string() });
    }
    let said = err.lines().rev().filter_map(|l| serde_json::from_str::<Value>(l.trim()).ok()).find(|v| v["error"] == true);
    Err(match said {
        Some(said) => Refusal { code: said["code"].as_str().unwrap_or("").to_string(), message: said["message"].as_str().unwrap_or("Laravel Cloud refused.").to_string() },
        None => Refusal { code: String::new(), message: err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("Laravel Cloud's CLI failed.").trim().to_string() },
    })
}

/// What is said of a deployment cancelled on Cloud's dashboard.
pub const CANCELLED: &str = "Cancelled on Laravel Cloud. What was live stays live.";

/// What a deployment's status means for a person, and whether it is over.
pub fn status_words(status: &str) -> (&'static str, &'static str) {
    match status {
        "deployment.succeeded" => ("Deployed", "ok"),
        "build.failed" => ("Build failed", "failed"),
        "deployment.failed" => ("Failed to go live", "failed"),
        "failed" => ("Failed", "failed"),
        "cancelled" => ("Cancelled", "cancelled"),
        "build.running" => ("Building", "running"),
        "build.succeeded" => ("Built", "running"),
        "deployment.running" => ("Going live", "running"),
        s if s.starts_with("deployment.") => ("Waiting to go live", "running"),
        "queued" => ("Queued", "running"),
        _ => ("Waiting to build", "running"),
    }
}

/// A deployment as Highlevel shows it.
fn deployment(d: &Value, live: Option<&str>) -> Value {
    let status = d["status"].as_str().unwrap_or("pending");
    let (words, state) = status_words(status);
    let seconds = match (d["startedAt"].as_str().and_then(seconds_of), d["finishedAt"].as_str().and_then(seconds_of)) {
        (Some(start), Some(end)) if end >= start => Some(end - start),
        _ => None,
    };
    json!({
        "id": d["id"],
        "status": status,
        "words": words,
        "state": state,
        "cancellable": state == "running" && cancellable(status),
        "live": live.is_some() && d["id"].as_str() == live,
        "branch": d["branchName"],
        "commit": d["commitHash"].as_str().map(|h| h.chars().take(7).collect::<String>()),
        "message": d["commitMessage"].as_str().and_then(|m| m.lines().next()),
        "author": d["commitAuthor"],
        "by": d["initiator"]["name"],
        "started": d["startedAt"].as_str().or(d["createdAt"].as_str()),
        "seconds": seconds,
        "failure": d["failureReason"],
    })
}

/// Seconds since 1970 of an ISO 8601 time, `2026-12-08T10:15:30Z` or with an offset.
fn seconds_of(time: &str) -> Option<i64> {
    let (date, rest) = time.split_once('T')?;
    let mut d = date.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let clock: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == ':').collect();
    let mut c = clock.split(':').map(|p| p.parse::<i64>().ok());
    let (h, min, s) = (c.next()??, c.next()??, c.next().flatten().unwrap_or(0));
    let zone = &rest[rest.find(['Z', '+', '-']).unwrap_or(rest.len())..];
    let offset = match zone.chars().next() {
        Some(sign @ ('+' | '-')) => {
            let digits: String = zone[1..].chars().filter(char::is_ascii_digit).collect();
            let minutes = digits.get(0..2)?.parse::<i64>().ok()? * 60 + digits.get(2..4).and_then(|m| m.parse().ok()).unwrap_or(0);
            if sign == '+' {
                minutes * 60
            } else {
                -minutes * 60
            }
        }
        _ => 0,
    };
    // Days from the civil date (Howard Hinnant's algorithm).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + h * 3600 + min * 60 + s - offset)
}

/// Where the app is on Cloud: whether this computer is signed in, the
/// application that deploys this repository, the environment of this
/// branch, and its latest deployments.
pub fn remote(root: &Path) -> Value {
    let git = git_state(root);
    let apps = match ask(root, &["application:list", "--json"]) {
        Ok(Value::Array(apps)) => apps,
        Ok(_) => return json!({ "ok": false, "message": "Laravel Cloud's CLI answered in a way Highlevel does not read." }),
        Err(r) if r.code == "auth_required" => return json!({ "ok": true, "signed_in": false, "message": r.message }),
        Err(r) => return json!({ "ok": false, "message": r.message }),
    };
    let named = |a: &&Value| git.linked.as_deref().is_some_and(|id| a["id"].as_str() == Some(id));
    let deploys_this = |a: &&Value| git.repository.as_deref().is_some_and(|r| a["repositoryFullName"].as_str().is_some_and(|f| f.eq_ignore_ascii_case(r)));
    let mine: Vec<&Value> = apps.iter().filter(|a| named(a) || deploys_this(a)).collect();
    let Some(application) = mine.iter().copied().find(|a| named(&a)).or(mine.first().copied()) else {
        return json!({ "ok": true, "signed_in": true, "application": null, "others": apps.len(), "repository": git.repository });
    };
    let environments: Vec<&Value> = application["environments"].as_array().map(|e| e.iter().collect()).unwrap_or_default();
    let environment = environments
        .iter()
        .find(|e| git.branch.is_some() && e["branch"].as_str() == git.branch.as_deref())
        .or_else(|| environments.iter().find(|e| e["id"] == application["defaultEnvironmentId"]))
        .or(environments.first())
        .copied();
    let (deployments, trouble) = match environment.and_then(|e| e["id"].as_str()) {
        Some(id) => match ask(root, &["deployment:list", id, "--json", "--limit", LISTED]) {
            Ok(Value::Array(list)) => (list, None),
            Ok(_) => (Vec::new(), None),
            Err(r) => (Vec::new(), Some(r.message)),
        },
        None => (Vec::new(), None),
    };
    let live = environment.and_then(|e| e["currentDeploymentId"].as_str());
    let mut deployments: Vec<Value> = deployments
        .iter()
        .map(|d| {
            let mut shown = deployment(d, live);
            if let Some(kept) = shown["id"].as_str().and_then(|id| record(root, id)) {
                shown["kept"] = json!(true);
                shown["from"] = kept["from"].clone();
            }
            shown
        })
        .collect();
    deployments.sort_by_key(|d| std::cmp::Reverse(d["started"].as_str().and_then(seconds_of).unwrap_or(i64::MAX)));
    json!({
        "ok": true,
        "signed_in": true,
        "application": {
            "id": application["id"],
            "name": application["name"],
            "region": application["region"],
            "repository": application["repositoryFullName"],
            "organization": application["organization"]["name"],
            "several": mine.len(),
        },
        "environment": environment.map(|e| json!({
            "id": e["id"],
            "name": e["name"],
            "branch": e["branch"],
            "url": e["url"],
            "status": e["status"],
        })),
        "environments": environments.iter().map(|e| json!({ "id": e["id"], "name": e["name"], "branch": e["branch"] })).collect::<Vec<_>>(),
        "dashboard": dashboard(application, environment.and_then(|e| e["name"].as_str())),
        "deployments": deployments,
        "trouble": trouble,
    })
}

/// The environment's page on Cloud's dashboard, made as Cloud's CLI makes it:
/// the organization, the application and the environment. A deployment is
/// cancelled there, as Cloud's API and CLI cannot cancel one.
fn dashboard(application: &Value, environment: Option<&str>) -> String {
    let base = std::env::var("CLOUD_BASE_URL").ok().map(|u| u.trim().trim_end_matches('/').to_string()).filter(|u| !u.is_empty());
    let base = match base {
        Some(u) if u.starts_with("http://") || u.starts_with("https://") => u,
        Some(u) => format!("https://{u}"),
        None => "https://cloud.laravel.com".to_string(),
    };
    let parts = [application["organization"]["slug"].as_str(), application["slug"].as_str(), environment];
    std::iter::once(base.as_str()).chain(parts.into_iter().flatten().filter(|p| !p.is_empty())).collect::<Vec<_>>().join("/")
}

/// Whether Cloud can still cancel a deployment with this status: while it
/// waits or builds. Once it goes live it cannot.
pub fn cancellable(status: &str) -> bool {
    matches!(status, "pending" | "queued" | "build.pending" | "build.created" | "build.queued" | "build.running")
}

/// A word that cannot be taken for a flag or reach a shell: an id or a name.
pub fn plain_word(word: &str) -> bool {
    !word.is_empty() && !word.starts_with('-') && word.len() <= 200 && word.chars().all(|c| c.is_alphanumeric() || "-_.".contains(c))
}

/// `cloud deploy`, for an application and environment Highlevel settled on.
pub fn deploy_args(application: &str, environment: &str) -> Result<Vec<String>, String> {
    if !plain_word(application) || !plain_word(environment) {
        return Err("That is not an application and environment of Laravel Cloud's.".to_string());
    }
    Ok(["deploy", application, environment, "--json", "--no-interaction"].map(str::to_string).to_vec())
}

/// `cloud ship`: the application made on Cloud, with its environment and
/// database, and deployed the first time.
pub fn ship_args(name: &str, region: &str, database: &str, prefix: &str) -> Result<Vec<String>, String> {
    let name = name.trim();
    if name.is_empty() || name.len() > 100 || name.starts_with('-') || name.chars().any(char::is_control) {
        return Err("Give the application a name.".to_string());
    }
    if !REGIONS.iter().any(|(key, _)| *key == region) {
        return Err(format!("`{region}` is not a region Laravel Cloud runs in."));
    }
    if !DATABASES.iter().any(|(key, _)| *key == database) {
        return Err(format!("`{database}` is not a database Laravel Cloud makes: mysql, postgres or none."));
    }
    let mut args: Vec<String> = ["ship", "--name", name, "--region", region, "--database", database].map(str::to_string).to_vec();
    if !prefix.trim_matches('/').is_empty() {
        args.extend(["--root-directory".to_string(), prefix.trim_matches('/').to_string()]);
    }
    args.extend(["--json", "--no-interaction"].map(str::to_string));
    Ok(args)
}

/// A command as a person would type it.
pub fn shown(args: &[String]) -> String {
    let quoted: Vec<String> = args.iter().map(|a| if a.chars().all(|c| c.is_alphanumeric() || "-_./=:@".contains(c)) { a.clone() } else { format!("'{}'", a.replace('\'', "'\\''")) }).collect();
    format!("cloud {}", quoted.join(" "))
}

/// A line of what `cloud deploy --json` and `cloud ship --json` say as they
/// go, in words; None for a line with nothing to say.
pub fn said(line: &str) -> Option<String> {
    let Ok(v) = serde_json::from_str::<Value>(line.trim()) else {
        return Some(line.to_string()).filter(|l| !l.trim().is_empty());
    };
    if v["error"] == true {
        // That it was cancelled is said by the line before it.
        return v["message"].as_str().filter(|m| !m.ends_with("was cancelled.")).map(str::to_string);
    }
    if v["status"] == "cancelled" {
        return Some(CANCELLED.to_string());
    }
    if v["warning"] == true {
        return v["message"].as_str().map(|m| format!("Note: {m}"));
    }
    if let Some(id) = v["queued_deployment_id"].as_str() {
        return Some(format!("Deployment {id} is queued: Cloud is still making the environment's resources."));
    }
    if v["status"] == "initiated" {
        return v["deployment_id"].as_str().map(|id| format!("Deployment {id} started."));
    }
    if v["status"] == "failed" {
        let step = v["failed_step"]["description"].as_str().map(|s| format!(" at “{s}”")).unwrap_or_default();
        return Some(format!("It failed{step}: {}", v["failure_reason"].as_str().unwrap_or("Cloud gave no reason")));
    }
    if let (Some(url), Some(duration)) = (v["url"].as_str(), v["duration"].as_str()) {
        return Some(format!("Live in {duration}, at {url}"));
    }
    if let Some(status) = v["status"].as_str().filter(|s| s.contains('.')) {
        return Some(status_words(status).0.to_string());
    }
    v["message"].as_str().map(str::to_string)
}

// ---------------------------------------------------------------- records

/// Where each deployment's record is kept: in the project, in a folder git
/// is told to leave alone, as build logs are this computer's to keep.
pub const RECORDS: &str = ".highlevel/deployments";

fn records_dir(root: &Path) -> PathBuf {
    root.join(RECORDS)
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Keep a record, whole or not at all: a reader never finds half of one.
fn keep(root: &Path, record: &Value) -> std::io::Result<()> {
    let id = record["id"].as_str().filter(|id| plain_word(id)).ok_or_else(|| std::io::Error::other("a record without an id"))?;
    let dir = records_dir(root);
    std::fs::create_dir_all(&dir)?;
    let ignore = root.join(".highlevel/.gitignore");
    if !ignore.exists() {
        std::fs::write(&ignore, "# Highlevel's own, for this computer alone: never committed.\n*\n")?;
    }
    // Whether Cloud can still cancel it, for whoever reads the record as it goes.
    let mut record = record.clone();
    record["cancellable"] = json!(record["state"] == "running" && cancellable(record["status"].as_str().unwrap_or("pending")));
    let part = dir.join(format!(".{id}.json.part"));
    std::fs::write(&part, serde_json::to_string_pretty(&record).map_err(std::io::Error::other)?)?;
    std::fs::rename(&part, dir.join(format!("{id}.json")))
}

/// A deployment's record, as kept here.
pub fn record(root: &Path, id: &str) -> Option<Value> {
    if !plain_word(id) {
        return None;
    }
    serde_json::from_str(&std::fs::read_to_string(records_dir(root).join(format!("{id}.json"))).ok()?).ok()
}

/// The deployments kept here, newest first, without their logs.
pub fn records(root: &Path) -> Vec<Value> {
    let Ok(entries) = std::fs::read_dir(records_dir(root)) else { return Vec::new() };
    let mut out: Vec<Value> = entries
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".json") && !e.file_name().to_string_lossy().starts_with('.'))
        .filter_map(|e| serde_json::from_str::<Value>(&std::fs::read_to_string(e.path()).ok()?).ok())
        .map(|mut r| {
            if let Some(r) = r.as_object_mut() {
                r.remove("logs");
                r.remove("events");
            }
            r
        })
        .collect();
    out.sort_by_key(|r| std::cmp::Reverse(r["started"].as_str().and_then(seconds_of).or(r["began"].as_i64()).unwrap_or(0)));
    out
}

/// A deployment followed to its end: what Cloud says of it as it goes, its
/// build and deploy logs as they grow, and the record of it all kept here.
pub struct Follow {
    root: PathBuf,
    pub record: Value,
    /// How many lines of each step's output have been given out already.
    given: std::collections::HashMap<String, usize>,
}

impl Follow {
    /// A deployment begun here, `from` the console, a terminal or an agent;
    /// `remote` is what `remote()` said of the application, `git` the
    /// repository it was deployed from.
    pub fn begun(root: &Path, id: &str, from: &str, remote: &Value, git: &Git) -> Follow {
        // A deployment `ship` began: its application is there now, to be named.
        let asked;
        let remote = if remote["application"].is_null() {
            asked = self::remote(root);
            &asked
        } else {
            remote
        };
        let record = json!({
            "id": id,
            "target": "laravel-cloud",
            "from": from,
            "application": { "id": remote["application"]["id"], "name": remote["application"]["name"] },
            "environment": { "id": remote["environment"]["id"], "name": remote["environment"]["name"], "url": remote["environment"]["url"] },
            "repository": git.repository,
            "branch": git.branch,
            "commit": git.head.as_deref().and_then(|h| h.split_whitespace().next()),
            "message": git.head.as_deref().and_then(|h| h.split_once(' ')).map(|(_, m)| m),
            "status": "pending",
            "words": status_words("pending").0,
            "state": "running",
            "started": null,
            "finished": null,
            "seconds": null,
            "url": remote["environment"]["url"],
            "dashboard": remote["dashboard"],
            "failure": null,
            "began": now(),
            "events": [],
            "logs": null,
        });
        let follow = Follow { root: root.to_path_buf(), record, given: Default::default() };
        let _ = keep(root, &follow.record);
        follow
    }

    /// A deployment kept here already, or one begun elsewhere, picked up.
    pub fn picked_up(root: &Path, id: &str) -> Follow {
        let record = record(root, id).unwrap_or_else(|| json!({ "id": id, "target": "laravel-cloud", "from": "elsewhere", "events": [], "logs": null, "state": "running", "began": now() }));
        Follow { root: root.to_path_buf(), record, given: Default::default() }
    }

    pub fn id(&self) -> &str {
        self.record["id"].as_str().unwrap_or("")
    }

    /// Something Cloud said of it as it went, kept with the time.
    pub fn event(&mut self, text: &str) {
        if let Some(events) = self.record["events"].as_array_mut() {
            // What was said already, as why it failed, is not kept twice.
            let reason = text.split_once(": ").map_or(text, |(_, r)| r);
            if events.iter().any(|e| e["text"].as_str().is_some_and(|t| t == text || (reason.len() >= 12 && t.ends_with(reason)))) {
                return;
            }
            events.push(json!({ "at": now(), "text": text }));
        }
        self.record["kept"] = json!(now());
        let _ = keep(&self.root, &self.record);
    }

    /// Ask Cloud for the logs once, keep them, and give out the lines of
    /// output not given out before, each with its phase and step. While it
    /// is followed the record says it is running, even once the logs say it
    /// is over: it is over once `finish` has kept the rest of it.
    pub fn poll(&mut self) -> Vec<String> {
        let fresh = self.read(false);
        self.record["kept"] = json!(now());
        let _ = keep(&self.root, &self.record);
        fresh
    }

    fn read(&mut self, last: bool) -> Vec<String> {
        let Ok(logs) = ask(&self.root, &["deployment:logs", self.id(), "--json"]) else { return Vec::new() };
        let mut fresh = Vec::new();
        for (phase, label) in [("build", "Build"), ("deploy", "Deploy")] {
            for step in logs[phase]["steps"].as_array().cloned().unwrap_or_default() {
                let key = format!("{phase}.{}", step["step"].as_str().map(str::to_string).unwrap_or_else(|| step["description"].to_string()));
                let lines: Vec<&str> = step["output"].as_str().unwrap_or("").lines().collect();
                let given = self.given.entry(key).or_insert(0);
                if *given == 0 && !lines.is_empty() {
                    fresh.push(format!("{label} · {}", step["description"].as_str().unwrap_or("")));
                }
                fresh.extend(lines.iter().skip(*given).map(|l| format!("  {l}")));
                *given = (*given).max(lines.len());
            }
        }
        if let Some(status) = logs["deploymentStatus"].as_str() {
            let (words, state) = status_words(status);
            if last || state == "running" {
                self.record["status"] = json!(status);
                self.record["words"] = json!(words);
                self.record["state"] = json!(state);
            }
        }
        self.record["logs"] = json!({ "build": logs["build"], "deploy": logs["deploy"] });
        fresh
    }

    /// Once it is over, or its watch is: the last of the logs, and what
    /// Cloud holds of it, its commit, its times and why it failed, kept at once.
    pub fn finish(&mut self) -> Vec<String> {
        let fresh = self.read(true);
        if let Ok(d) = ask(&self.root, &["deployment:get", self.id(), "--json"]) {
            let shown = deployment(&d, None);
            for key in ["status", "words", "state", "branch", "commit", "message", "author", "by", "started", "seconds", "failure"] {
                if !shown[key].is_null() {
                    self.record[key] = shown[key].clone();
                }
            }
            self.record["finished"] = d["finishedAt"].clone();
            if let Some(environment) = d["environment"].as_object() {
                self.record["environment"]["name"] = environment.get("name").cloned().unwrap_or(Value::Null);
                if let Some(url) = environment.get("url").filter(|u| !u.is_null()) {
                    self.record["url"] = url.clone();
                }
            }
        }
        // A deployment begun by `ship` was begun before its application was
        // there to name: what deploys this repository is asked for now.
        if self.record["application"]["id"].is_null() {
            let remote = remote(&self.root);
            if !remote["application"].is_null() {
                self.record["application"] = json!({ "id": remote["application"]["id"], "name": remote["application"]["name"] });
                self.record["environment"]["id"] = remote["environment"]["id"].clone();
            }
        }
        self.record["kept"] = json!(now());
        let _ = keep(&self.root, &self.record);
        fresh
    }
}

/// A deployment's record with its logs: kept here once it is over, else
/// asked of Cloud, and kept.
pub fn recorded(root: &Path, id: &str) -> Result<Value, Refusal> {
    if !plain_word(id) {
        return Err(Refusal { code: "invalid".to_string(), message: format!("`{id}` is not a deployment's id.") });
    }
    if let Some(kept) = record(root, id).filter(|r| r["state"] != "running" && !r["logs"].is_null()) {
        return Ok(kept);
    }
    // Asked first, so that a refusal is said rather than an empty record kept.
    ask(root, &["deployment:logs", id, "--json"])?;
    let mut follow = Follow::picked_up(root, id);
    follow.finish();
    Ok(follow.record)
}

// ---------------------------------------------------------------- the console's runs

/// The runs started from the console, one at a time: a deploy, an
/// application made, or signing in, each shown line by line as it comes. A
/// deploy is followed to its end, its record kept as it goes.
pub struct Deploys {
    job: Arc<Make>,
    root: PathBuf,
    /// What runs, or ran last: deploy, ship or sign-in.
    what: Mutex<Option<String>>,
    /// The deployment the last deploy began, once Cloud has said which.
    current: Arc<Mutex<Option<String>>>,
}

impl Deploys {
    pub fn new(root: &Path) -> Arc<Deploys> {
        Arc::new(Deploys { job: Make::new(root), root: root.to_path_buf(), what: Mutex::new(None), current: Arc::new(Mutex::new(None)) })
    }

    /// The run's lines since `after`, how it stands, and the deployment it began.
    pub fn log(&self, after: usize) -> Value {
        let mut out = self.job.status(after);
        out["what"] = json!(*self.what.lock().unwrap_or_else(|e| e.into_inner()));
        out["deployment"] = json!(*self.current.lock().unwrap_or_else(|e| e.into_inner()));
        out
    }

    /// Start a run. A deploy is given what `remote()` said of the
    /// application, to keep with its record.
    pub fn start(&self, what: &str, args: Vec<String>, remote: Option<Value>) -> Result<(), String> {
        let mut command = Command::new(program());
        command.args(&args).current_dir(&self.root);
        let named = match what {
            "auth" => "Signing in to Laravel Cloud",
            "ship" => "Making the application on Laravel Cloud",
            _ => "A deploy",
        };
        self.job.spawn(command, shown(&args), named)?;
        *self.what.lock().unwrap_or_else(|e| e.into_inner()) = Some(what.to_string());
        *self.current.lock().unwrap_or_else(|e| e.into_inner()) = None;
        if what == "deploy" || what == "ship" {
            self.watch(remote.unwrap_or(Value::Null));
        }
        Ok(())
    }

    /// Follow what the run says: once Cloud names the deployment, its record
    /// is begun, and its logs are asked for until it is over.
    fn watch(&self, remote: Value) {
        let (job, root, current) = (self.job.clone(), self.root.clone(), self.current.clone());
        std::thread::spawn(move || {
            let git = git_state(&root);
            let mut follow: Option<Follow> = None;
            let mut next = 0;
            let mut asked = Instant::now() - Duration::from_secs(60);
            loop {
                let status = job.status(next);
                next = status["next"].as_u64().unwrap_or(0) as usize;
                for line in status["lines"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                    if line.starts_with("$ ") {
                        continue;
                    }
                    let said_json = serde_json::from_str::<Value>(line.trim()).unwrap_or(Value::Null);
                    if follow.is_none() {
                        if let Some(id) = said_json["deployment_id"].as_str().filter(|id| plain_word(id)) {
                            follow = Some(Follow::begun(&root, id, "console", &remote, &git));
                            *current.lock().unwrap_or_else(|e| e.into_inner()) = Some(id.to_string());
                        }
                    }
                    if let (Some(f), Some(words)) = (follow.as_mut(), said(line)) {
                        f.event(&words);
                    }
                }
                let running = status["running"] == true;
                if let Some(f) = follow.as_mut() {
                    if !running {
                        f.finish();
                        return;
                    }
                    if asked.elapsed() >= Duration::from_secs(3) {
                        asked = Instant::now();
                        f.poll();
                    }
                } else if !running {
                    return;
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        });
    }

    pub fn stop(&self) {
        self.job.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_remote_names_its_repository_where_cloud_deploys_from() {
        assert_eq!(repository_of("git@github.com:acme/shop.git"), Some(("github", "acme/shop".to_string())));
        assert_eq!(repository_of("https://github.com/acme/shop"), Some(("github", "acme/shop".to_string())));
        assert_eq!(repository_of("https://ada@bitbucket.org/acme/shop.git"), Some(("bitbucket", "acme/shop".to_string())));
        assert_eq!(repository_of("ssh://git@gitlab.com:22/acme/tools/shop.git/"), Some(("gitlab", "acme/tools/shop".to_string())));
        assert_eq!(repository_of("https://git.example.com/acme/shop.git"), None);
        assert_eq!(repository_of("/srv/git/shop.git"), None);
        assert_eq!(repository_of("https://github.com/acme"), None);
    }

    #[test]
    fn what_cloud_says_twice_is_kept_once() {
        let root = std::env::temp_dir().join(format!("highlevel-deploy-events-{}", std::process::id()));
        let mut follow = Follow { root: root.clone(), record: json!({ "id": "depl-1", "events": [] }), given: Default::default() };
        for text in ["Deployment depl-1 started.", "Building", "Building", "It failed at “Build assets”: The build command failed.", "Deployment failed: The build command failed."] {
            follow.event(text);
        }
        let texts: Vec<&str> = follow.record["events"].as_array().unwrap().iter().filter_map(|e| e["text"].as_str()).collect();
        assert_eq!(texts, ["Deployment depl-1 started.", "Building", "It failed at “Build assets”: The build command failed."]);
        assert_eq!(record(&root, "depl-1").unwrap()["events"].as_array().unwrap().len(), 3, "and kept as it goes");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn what_is_not_pushed_is_said_before_a_deploy() {
        let git = Git { repo: true, branch: Some("main".into()), remote: Some("git@github.com:acme/shop.git".into()), changed: 2, ahead: Some(1), ..Git::default() };
        assert_eq!(left_behind(&git).unwrap(), "2 files changed not committed, and 1 commit not pushed. Laravel Cloud deploys what `origin/main` holds, without them.");
        let never = Git { ahead: None, changed: 0, ..git };
        assert_eq!(left_behind(&never).unwrap(), "`main` not pushed to `origin` yet. Laravel Cloud deploys what `origin/main` holds, without them.");
        let clean = Git { ahead: Some(0), ..never };
        assert!(left_behind(&clean).is_none());
    }

    #[test]
    fn a_deploy_waits_for_the_app_the_cli_and_a_remote_in_turn() {
        let cli = (Some("0.8.8".to_string()), None);
        let ready = Git { repo: true, head: Some("a1b2c3d First".into()), remote: Some("git@github.com:acme/shop.git".into()), repository: Some("acme/shop".into()), ..Git::default() };
        assert_eq!(blocked(false, &cli, &ready).unwrap().0, "app");
        assert_eq!(blocked(true, &(None, None), &ready).unwrap().0, "cli");
        assert!(blocked(true, &(None, None), &ready).unwrap().1.contains("npm install -g @laravel/cloud-cli"));
        assert_eq!(blocked(true, &cli, &Git::default()).unwrap().0, "repo");
        let bare = Git { head: None, ..Git { repo: true, ..Git::default() } };
        assert!(blocked(true, &cli, &bare).unwrap().1.contains("no commit yet"));
        let alone = Git { remote: None, repository: None, ..Git { repo: true, head: Some("x".into()), ..Git::default() } };
        assert_eq!(blocked(true, &cli, &alone).unwrap().0, "remote");
        let elsewhere = Git { remote: Some("https://git.example.com/a/b".into()), repository: None, repo: true, head: Some("x".into()), ..Git::default() };
        assert!(blocked(true, &cli, &elsewhere).unwrap().1.contains("not on GitHub, GitLab or Bitbucket"));
        assert!(blocked(true, &cli, &ready).is_none());
    }

    #[test]
    fn nothing_given_to_cloud_can_be_taken_for_a_flag() {
        assert!(deploy_args("app-9f02", "production").is_ok());
        assert!(deploy_args("--open", "production").is_err());
        assert!(deploy_args("app", "prod uction").is_err());
        let args = ship_args("Shop", "eu-west-2", "postgres", "apps/shop/").unwrap();
        assert_eq!(shown(&args), "cloud ship --name Shop --region eu-west-2 --database postgres --root-directory apps/shop --json --no-interaction");
        assert_eq!(shown(&ship_args("My shop", "us-east-2", "none", "").unwrap()), "cloud ship --name 'My shop' --region us-east-2 --database none --json --no-interaction");
        assert!(ship_args("-n", "us-east-2", "none", "").is_err());
        assert!(ship_args("Shop", "mars-1", "none", "").is_err());
        assert!(ship_args("Shop", "us-east-2", "sqlite", "").is_err());
    }

    #[test]
    fn what_cloud_says_as_it_deploys_is_put_in_words() {
        assert_eq!(said(r#"{"deployment_id":"depl-1","status":"initiated","timestamp":1}"#).unwrap(), "Deployment depl-1 started.");
        assert_eq!(said(r#"{"status":"build.running","message":"Build running","timestamp":1}"#).unwrap(), "Building");
        assert_eq!(said(r#"{"status":"deployment.succeeded","message":"Deployment succeeded!","duration":"1m 4s","url":"https://shop.laravel.cloud"}"#).unwrap(), "Live in 1m 4s, at https://shop.laravel.cloud");
        assert_eq!(said(r#"{"deployment_id":"d","status":"failed","failure_reason":"Build command failed","failed_step":{"description":"npm run build"}}"#).unwrap(), "It failed at “npm run build”: Build command failed");
        assert_eq!(said(r#"{"error":true,"message":"Deployment failed: Build command failed"}"#).unwrap(), "Deployment failed: Build command failed");
        assert_eq!(said("$ cloud deploy").unwrap(), "$ cloud deploy");
        assert!(said("   ").is_none());
    }

    #[test]
    fn times_are_read_with_their_offset() {
        assert_eq!(seconds_of("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(seconds_of("2026-12-08T10:15:30Z"), Some(1_796_724_930));
        assert_eq!(seconds_of("2026-12-08T12:15:30+02:00"), seconds_of("2026-12-08T10:15:30.000000Z"));
        assert_eq!(seconds_of("not a time"), None);
    }

    #[test]
    fn a_deployment_says_how_long_it_took_and_whether_it_is_live() {
        let d = json!({ "id": "depl-2", "status": "deployment.succeeded", "commitHash": "a1b2c3d4e5", "commitMessage": "Add orders\n\nAnd more", "startedAt": "2026-12-08T10:00:00Z", "finishedAt": "2026-12-08T10:01:12Z" });
        let shown = deployment(&d, Some("depl-2"));
        assert_eq!((shown["words"].as_str(), shown["seconds"].as_i64(), shown["live"].as_bool()), (Some("Deployed"), Some(72), Some(true)));
        assert_eq!((shown["commit"].as_str(), shown["message"].as_str()), (Some("a1b2c3d"), Some("Add orders")));
        assert_eq!(status_words("build.failed"), ("Build failed", "failed"));
        assert_eq!(status_words("deployment.queued").1, "running");
    }

    /// While it is followed, a deployment Cloud's logs call over is kept as
    /// running: it is over once what Cloud holds of it, its commit's author
    /// and its times, is kept with it. Read in between, as the console reads
    /// it, or left there by a deploy that was stopped, it is never a record
    /// that says it is over with half of it missing.
    #[cfg(unix)]
    #[test]
    fn a_deployment_is_over_once_all_of_it_is_kept() {
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!("highlevel-deploy-over-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let cloud = root.join("cloud");
        std::fs::write(&cloud, concat!(
            "#!/bin/sh\n",
            "case \"$1\" in\n",
            "  deployment:logs) echo '{\"deploymentId\":\"depl-9\",\"deploymentStatus\":\"deployment.succeeded\",\"build\":{\"available\":true,\"steps\":[{\"step\":\"build-0\",\"status\":\"finished\",\"description\":\"Build assets\",\"output\":\"vite build\"}]},\"deploy\":{\"available\":false,\"steps\":[]}}' ;;\n",
            "  deployment:get) echo '{\"id\":\"depl-9\",\"status\":\"deployment.succeeded\",\"commitHash\":\"a1b2c3d\",\"commitMessage\":\"Add orders\",\"commitAuthor\":\"Ada\",\"startedAt\":\"2026-12-08T10:00:00Z\",\"finishedAt\":\"2026-12-08T10:01:12Z\"}' ;;\n",
            "esac\n",
        )).unwrap();
        std::fs::set_permissions(&cloud, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::env::set_var(STAND_IN, &cloud);

        let mut follow = Follow::picked_up(&root, "depl-9");
        assert_eq!(follow.poll(), ["Build · Build assets", "  vite build"]);
        let kept = record(&root, "depl-9").unwrap();
        assert_eq!((kept["state"].as_str(), kept["author"].as_str()), (Some("running"), None), "{kept}");
        follow.finish();
        let kept = record(&root, "depl-9").unwrap();
        assert_eq!((kept["state"].as_str(), kept["words"].as_str(), kept["author"].as_str()), (Some("ok"), Some("Deployed"), Some("Ada")), "{kept}");
        assert_eq!(kept["seconds"], 72, "{kept}");

        // A record left running, as by a deploy that was stopped, is read again from Cloud.
        let mut left = kept.clone();
        left["state"] = json!("running");
        left["author"] = Value::Null;
        keep(&root, &left).unwrap();
        let read = recorded(&root, "depl-9").unwrap();
        assert_eq!((read["state"].as_str(), read["author"].as_str()), (Some("ok"), Some("Ada")), "{read}");
        std::env::remove_var(STAND_IN);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_go_or_rust_app_is_deployed_with_a_database_its_build_has_a_driver_for() {
        let dir = std::env::temp_dir().join(format!("highlevel-deploy-build-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let at = |lang: &str| {
            let folder = dir.join(lang);
            std::fs::create_dir_all(folder.join("bootstrap")).unwrap();
            std::fs::create_dir_all(folder.join(crate::project::DIR)).unwrap();
            folder
        };
        let write = |folder: &Path, path: &str, text: &str| std::fs::write(folder.join(path), text).unwrap();

        // PHP: Laravel has every driver, and an app on SQLite here gets MySQL.
        let php = at("php");
        write(&php, "artisan", "<?php\n");
        assert_eq!(build_of(&php), Build { lang: "php", databases: vec!["mysql", "postgres"] });
        assert_eq!(database_for(&php), "mysql");

        // Go: the kit's Postgres driver, and SQLite's for the app here; it gets Postgres.
        let go = at("go");
        write(&go, "go.mod", "module app\n\ngo 1.27\n\nrequire go.laravel.com v0.2.0\n");
        write(&go, "bootstrap/app.go", "import (\n\t\"go.laravel.com/db/postgres\"\n)\n");
        write(&go, "bootstrap/highlevel.go", "import (\n\t\"go.laravel.com/db/sqlite\"\n)\n");
        assert_eq!(build_of(&go), Build { lang: "go", databases: vec!["postgres"] });
        assert_eq!(database_for(&go), "postgres");
        assert_eq!(unusable(&build_of(&go), "postgres"), None);
        let why = unusable(&build_of(&go), "mysql").unwrap();
        assert!(why.starts_with("The app's Go build has no MySQL driver") && why.contains("`mysql.Driver`") && why.contains("`go mod tidy`") && why.ends_with("Or make it with Postgres instead."), "{why}");
        // A MySQL connection registers its driver, and MySQL is the database it gets.
        write(&go, "highlevel/app.json", r#"{"connections": {"default": "mysql"}}"#);
        write(&go, "bootstrap/highlevel.go", "import (\n\t\"go.laravel.com/db/mysql\"\n)\n");
        assert_eq!(build_of(&go).databases, ["postgres", "mysql"]);
        assert_eq!(database_for(&go), "mysql");

        // Rust: the drivers laravel-rust is built with, by its own features and by the app's default ones.
        let rust = at("rust");
        write(&rust, "Cargo.toml", "[package]\nname = \"shop\"\n\n[features]\ndefault = [\"database-sqlite\"]\ndatabase-mysql = [\"laravel-rust/database-mysql\"]\n\n[dependencies]\nlaravel-rust = { version = \"0.2\", features = [\"database-postgres\", \"redis\"] }\n");
        assert_eq!(build_of(&rust), Build { lang: "rust", databases: vec!["postgres"] });
        assert_eq!(database_for(&rust), "postgres");
        let why = unusable(&build_of(&rust), "mysql").unwrap();
        assert!(why.contains("Add `\"database-mysql\"` to `default` under `[features]` in `Cargo.toml`"), "{why}");
        write(&rust, "Cargo.toml", "[features]\ndefault = [\"database-sqlite\", \"database-mysql\"]\n\n[dependencies.laravel-rust]\nversion = \"0.2\"\nfeatures = [\n    \"redis\",\n]\n");
        assert_eq!(build_of(&rust).databases, ["mysql"]);
        // Without a driver for either, it is told how to build one, and none is always there.
        let why = unusable(&Build { lang: "rust", databases: vec![] }, "postgres").unwrap();
        assert!(why.contains("`\"database-postgres\"`") && !why.contains("instead"), "{why}");
        assert_eq!(unusable(&Build { lang: "go", databases: vec![] }, "none"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
