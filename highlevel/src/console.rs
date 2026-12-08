//! `highlevel console`: the app composed in the browser. A wizard starts a
//! project; after that every entity is a storyboard of its table, its forms
//! and what it sets off.
//!
//! The page is a view. Everything it changes goes through the same commands
//! as the command line and the agent interface: a request to `/api/tool/…`
//! runs this binary with `--json`, so the checks and refusals are the same.

use crate::agent::Agent;
use crate::mcp;
use crate::project::{hash, Project, DIR};
use serde_json::{json, Map, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const INDEX: &str = include_str!("console/index.html");
const SCRIPTS: [(&str, &str); 12] = [
    ("/console.js", include_str!("console/console.js")),
    ("/editors.js", include_str!("console/editors.js")),
    ("/logic.js", include_str!("console/logic.js")),
    ("/canvas.js", include_str!("console/canvas.js")),
    ("/entry.js", include_str!("console/entry.js")),
    ("/play.js", include_str!("console/play.js")),
    ("/compose.js", include_str!("console/compose.js")),
    ("/library.js", include_str!("console/library.js")),
    ("/wizard.js", include_str!("console/wizard.js")),
    ("/shell.js", include_str!("console/shell.js")),
    ("/design.js", include_str!("console/design.js")),
    ("/pages.js", include_str!("console/pages.js")),
];
const STYLE: &str = include_str!("console/console.css");

/// The largest request body taken: far more than any set of entries.
const MAX_BODY: usize = 8 * 1024 * 1024;

pub struct Options {
    pub host: String,
    pub port: u16,
    pub open: bool,
    /// Where the app itself is running, when `dev` serves the console beside it.
    pub app: Option<String>,
    /// Migrate the database after an apply made from the console. `dev` does
    /// this for the applies it makes itself.
    pub migrate: bool,
    /// The consents `dev` gives each apply it makes (`allow_stubs`, …): an
    /// apply made from the console beside it gives them too.
    pub allows: Vec<&'static str>,
}

/// How the applies stand under `dev`, whoever makes them: `dev` as the
/// entries change, or the console's Review. The page shows this, so that it
/// never says a change is being applied when the apply was refused.
#[derive(Default)]
pub struct Applies {
    /// `dev` is applying, or has seen a change it is about to apply. It
    /// stays so while the database is migrated after the apply.
    pub applying: bool,
    /// How the last apply ended.
    pub last: Option<Applied>,
    /// How the last migration after an apply ended. A failed one stands
    /// until a migration succeeds: the database is behind the code till then.
    pub migration: Option<Migrated>,
    /// Goes up with each change to the above, for the page's poll.
    pub seq: u64,
}

/// `php artisan migrate`, run after an apply by `dev` or the console's Review.
pub struct Migrated {
    pub ok: bool,
    /// What the migrator said when it failed, trimmed to what failed and why.
    pub text: String,
    /// `dev` or `console`.
    pub by: &'static str,
}

pub struct Applied {
    pub ok: bool,
    /// What it said, as the command line says it.
    pub text: String,
    /// The entries and state as they were once it ended (`revision`).
    pub rev: String,
    /// `dev` or `console`.
    pub by: &'static str,
}

impl Applies {
    pub fn started(&mut self) {
        if !self.applying {
            self.applying = true;
            self.seq += 1;
        }
    }

    pub fn ended(&mut self, applied: Applied) {
        self.applying = false;
        self.last = Some(applied);
        self.seq += 1;
    }

    pub fn migrated(&mut self, migrated: Migrated) {
        self.migration = Some(migrated);
        self.seq += 1;
    }

    fn json(&self, allows: &[&str]) -> Value {
        let last = self.last.as_ref().map(|a| json!({ "ok": a.ok, "text": a.text, "rev": a.rev, "by": a.by }));
        let migration = self.migration.as_ref().map(|m| json!({ "ok": m.ok, "text": m.text, "by": m.by }));
        json!({ "applying": self.applying, "allows": allows, "last": last, "migration": migration, "seq": self.seq })
    }
}

/// What the migrator said, cut to what failed and why: the migration that
/// failed, the error and its message. The code around the line that threw,
/// the stack under it, Laravel's progress lines and its colours are left out.
pub fn trimmed(said: &str) -> String {
    const LINES: usize = 12;
    const WIDTH: usize = 400;
    let mut out: Vec<String> = Vec::new();
    for line in said.lines() {
        let line = plain(line);
        let line = line.trim();
        // Where it was thrown, `at vendor/…/Connection.php:825`: what follows is the code's, not the reason.
        if !out.is_empty() && line.strip_prefix("at ").is_some_and(|place| place.contains(':') && !place.contains(' ')) {
            break;
        }
        if line.is_empty() || line.starts_with("INFO ") {
            continue;
        }
        if out.len() == LINES {
            out.push("…".to_string());
            break;
        }
        // `2026_01_01_000002_highlevel_batch_2 ....... 3.41ms FAIL`, without the dots.
        let words: Vec<&str> = line.split_whitespace().filter(|w| !(w.len() > 2 && w.chars().all(|c| c == '.'))).collect();
        let line = words.join(" ");
        out.push(if line.chars().count() > WIDTH { format!("{}…", line.chars().take(WIDTH).collect::<String>()) } else { line });
    }
    out.join("\n")
}

/// A line without the terminal's colours.
fn plain(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            // `ESC [ … letter`
            for c in chars.by_ref() {
                if c.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

struct Server {
    root: PathBuf,
    /// Sent with every page and asked back with every call, so that only the
    /// console's own page can use the API.
    token: String,
    /// The names the console answers to. A request for any other host is refused.
    hosts: Vec<String>,
    /// One command at a time: two edits never interleave.
    turn: Mutex<()>,
    app: Option<String>,
    migrate: bool,
    allows: Vec<&'static str>,
    /// Under `dev`: how its applies stand.
    applies: Arc<Mutex<Applies>>,
    agent: Arc<Agent>,
    /// "Make the app": `highlevel new` run in this folder.
    make: Arc<crate::make::Make>,
}

struct Request {
    method: String,
    path: String,
    query: String,
    host: String,
    token: String,
    body: Vec<u8>,
}

struct Response {
    status: u16,
    kind: &'static str,
    body: Vec<u8>,
}

impl Response {
    fn json(status: u16, value: &Value) -> Response {
        Response { status, kind: "application/json; charset=utf-8", body: value.to_string().into_bytes() }
    }

    fn text(status: u16, kind: &'static str, body: &str) -> Response {
        Response { status, kind, body: body.as_bytes().to_vec() }
    }

    fn refused(status: u16, message: &str) -> Response {
        Response::json(status, &json!({ "ok": false, "error": message }))
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        _ => "Error",
    }
}

/// Read one request. `None` when the connection gave nothing usable.
fn read_request(stream: &TcpStream) -> Option<Result<Request, Response>> {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.by_ref().take(8192).read_line(&mut line).ok()?;
    let mut parts = line.split_whitespace();
    let (method, target) = (parts.next()?.to_string(), parts.next()?.to_string());
    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
    let (mut host, mut token, mut length) = (String::new(), String::new(), 0usize);
    let mut seen = 0;
    loop {
        let mut header = String::new();
        let n = reader.by_ref().take(8192).read_line(&mut header).ok()?;
        seen += n;
        if n == 0 || seen > 64 * 1024 {
            return None;
        }
        let header = header.trim_end();
        if header.is_empty() {
            break;
        }
        let Some((name, value)) = header.split_once(':') else { continue };
        match name.trim().to_ascii_lowercase().as_str() {
            "host" => host = value.trim().to_ascii_lowercase(),
            "x-highlevel-token" => token = value.trim().to_string(),
            "content-length" => length = value.trim().parse().ok()?,
            _ => {}
        }
    }
    if length > MAX_BODY {
        return Some(Err(Response::refused(413, "The request is too large.")));
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).ok()?;
    Some(Ok(Request { method, path: path.to_string(), query: query.to_string(), host, token, body }))
}

fn send(mut stream: &TcpStream, response: &Response) {
    let head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-ancestors 'none'; base-uri 'none'; form-action 'none'\r\nConnection: close\r\n\r\n",
        response.status,
        reason(response.status),
        response.kind,
        response.body.len()
    );
    let _ = stream.write_all(head.as_bytes()).and_then(|_| stream.write_all(&response.body)).and_then(|_| stream.flush());
}

/// A token nobody can guess, from the system's own randomness.
fn new_token() -> String {
    let mut seed = Vec::new();
    if let Ok(mut file) = std::fs::File::open("/dev/urandom") {
        let mut bytes = [0u8; 32];
        if file.read_exact(&mut bytes).is_ok() {
            seed.extend_from_slice(&bytes);
        }
    }
    // Where there is no such file: whatever differs from one start to the next.
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    seed.extend_from_slice(format!("{now}:{}:{:p}", std::process::id(), &seed).as_bytes());
    for (key, value) in std::env::vars_os().take(64) {
        seed.extend_from_slice(key.as_encoded_bytes());
        seed.extend_from_slice(value.as_encoded_bytes());
    }
    hash(&String::from_utf8_lossy(&seed))
}

/// Something that changes whenever anything under `highlevel/` does: the
/// entries, the native bodies, or the state after an apply elsewhere. And
/// whenever a file Highlevel writes does: one edited by hand stands in the
/// way of the next apply.
pub fn revision(root: &Path) -> String {
    fn walk(dir: &Path, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                if entry.file_name() != ".cache" {
                    walk(&entry.path(), out);
                }
            } else {
                let at = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_nanos()).unwrap_or(0);
                out.push(format!("{}:{at}:{}", entry.path().display(), meta.len()));
            }
        }
    }
    let mut seen = Vec::new();
    walk(&root.join(DIR), &mut seen);
    let written = std::fs::read_to_string(root.join(crate::project::STATE).join("files.json")).ok()
        .and_then(|text| serde_json::from_str::<crate::project::Manifest>(&text).ok())
        .map(|manifest| manifest.files.into_iter().filter(|(_, file)| !file.owned).map(|(path, _)| path).collect::<Vec<_>>())
        .unwrap_or_default();
    for path in written {
        let at = std::fs::metadata(root.join(&path)).ok().map(|meta| {
            let at = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_nanos()).unwrap_or(0);
            format!("{at}:{}", meta.len())
        });
        seen.push(format!("{path}:{}", at.as_deref().unwrap_or("gone")));
    }
    seen.sort();
    hash(&seen.join("\n"))[..16].to_string()
}

/// Why `apply --json` refused, in words: its `error` is a short code, and
/// what it is about is in the plan beside it.
fn refusal(data: &Value) -> String {
    let list = |key: &str| data[key].as_array().cloned().unwrap_or_default();
    let texts = |key: &str, flag: &str| -> Vec<String> {
        list(key).iter().filter(|c| c[flag] == json!(true)).filter_map(|c| c["text"].as_str().map(String::from)).collect()
    };
    let error = data["error"].as_str().unwrap_or("");
    match error {
        "escaped files" => {
            let paths: Vec<String> = list("files").iter().filter(|f| f["action"] == "conflict").filter_map(|f| f["path"].as_str().map(String::from)).collect();
            format!("files changed by hand, or not written by Highlevel, stand in the way: {}", paths.join(", "))
        }
        "destructive changes" => format!("this would lose data: {}", texts("schema", "destructive").join(", ")),
        "breaking API changes" => format!("this would break clients of the API: {}", texts("api", "breaking").join("; ")),
        "native functions not written" => {
            let names: Vec<String> = list("missing").iter().filter_map(|n| n.as_str().map(String::from)).collect();
            format!("these native functions are not written in {} yet: {}", data["lang"].as_str().unwrap_or("its language"), names.join(", "))
        }
        "" => "see the console".to_string(),
        other => other.trim_end_matches('.').to_string(),
    }
}

fn parsed(ran: Result<mcp::Ran, String>) -> Value {
    match ran {
        Ok(ran) => serde_json::from_str::<Value>(&ran.out)
            .unwrap_or_else(|_| json!({ "ok": false, "error": if ran.err.is_empty() { ran.out } else { ran.err } })),
        Err(e) => json!({ "ok": false, "error": e }),
    }
}

impl Server {
    fn has_project(&self) -> bool {
        self.root.join(DIR).join("app.json").is_file()
    }

    fn command(&self, args: &[&str]) -> Value {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        parsed(mcp::run_command(Some(&self.root), &args))
    }

    /// Everything the page draws from, in one answer.
    fn state(&self) -> Value {
        let folder = self.root.canonicalize().unwrap_or_else(|_| self.root.clone());
        let name = folder.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let base = json!({
            "version": env!("CARGO_PKG_VERSION"),
            "root": folder.display().to_string(),
            "folder": name,
            "laravel": self.root.join("artisan").exists(),
            // Which language's app the folder already is, as `apply` looks for each.
            "made": {
                "php": self.root.join("artisan").exists(),
                "go": self.root.join("go.mod").exists(),
                "rust": std::fs::read_to_string(self.root.join("Cargo.toml")).is_ok_and(|t| t.contains("laravel-rust")),
            },
            // With `dev`: where the app runs. Changes are then applied as they are made.
            "app": self.app,
            // With `dev`: whether it is applying, and how its last apply ended.
            "dev": self.app.as_ref().map(|_| self.applies.lock().map(|a| a.json(&self.allows)).unwrap_or(Value::Null)),
        });
        let mut out = base.as_object().cloned().unwrap_or_default();
        if !self.has_project() {
            out.insert("project".into(), json!(false));
            return Value::Object(out);
        }
        let _turn = self.turn.lock();
        let files = Project { root: self.root.clone() }.sources().unwrap_or_default();
        out.insert("project".into(), json!(true));
        out.insert("rev".into(), json!(revision(&self.root)));
        out.insert("files".into(), json!(files));
        out.insert("check".into(), self.command(&["check"]));
        out.insert("status".into(), self.command(&["status"]));
        out.insert("functions".into(), self.command(&["functions"]));
        out.insert("routes".into(), self.command(&["routes"]));
        // The pages and their design tokens, when the app has them.
        let ui = self.command(&["ui", "show"]);
        let pages = ui.get("ui").is_some_and(Value::is_object);
        out.insert("ui".into(), ui.get("ui").cloned().unwrap_or(Value::Null));
        // Every slot an icon marks, with its icon and where it comes from,
        // the app's own icons and the standard actions': as `ui icon` lists them.
        let icons = if pages { self.command(&["ui", "icon"]) } else { Value::Null };
        out.insert("icons".into(), if icons["ok"] == json!(true) { icons } else { Value::Null });
        // The kit's own tokens, to try a look on before the pages are on.
        out.insert("kit_tokens".into(), crate::ui::effective(&crate::ui::Tokens::default()));
        Value::Object(out)
    }

    fn tool(&self, name: &str, body: &[u8]) -> Response {
        let input: Map<String, Value> = if body.is_empty() {
            Map::new()
        } else {
            match serde_json::from_slice::<Value>(body) {
                Ok(Value::Object(input)) => input,
                _ => return Response::refused(400, "The arguments are a JSON object."),
            }
        };
        let _turn = self.turn.lock();
        // Starting a project is the one thing the console does that an agent's tools do not.
        let ran = if name == "apply" && self.has_project() {
            // Under a `dev` that migrates, the migration follows here too, so `apply` does not ask for it.
            let vars: &[(&str, &str)] = if self.migrate { &[(crate::dev::MIGRATES, "1")] } else { &[] };
            mcp::run_with(Some(&self.root), &self.apply_args(&input), &[], vars)
        } else if name == "init" {
            let mut args = vec!["init".to_string()];
            if let Some(app) = input.get("name").and_then(Value::as_str) {
                args.extend(["--name".to_string(), app.to_string()]);
            }
            if let Some(lang) = input.get("lang").and_then(Value::as_str) {
                args.extend(["--lang".to_string(), lang.to_string()]);
            }
            mcp::run_command(Some(&self.root), &args)
        } else if !self.has_project() {
            Err("There is no project here yet.".to_string())
        } else {
            mcp::run(Some(&self.root), name, &input)
        };
        match ran {
            Ok(ran) => {
                let data = serde_json::from_str::<Value>(&ran.out).ok();
                let said = if ran.err.is_empty() { ran.out } else { ran.err };
                if name == "apply" && self.app.is_some() {
                    self.applied_here(ran.ok, data.as_ref(), &said);
                }
                // Under `dev` the database follows, as it does after `dev`'s own applies.
                let migrated = (name == "apply" && ran.ok && self.migrate).then(|| self.migrated());
                let mut answer = json!({ "ok": ran.ok, "data": data, "text": said });
                if let Some(migrated) = migrated {
                    answer["migrated"] = migrated;
                }
                Response::json(200, &answer)
            }
            Err(message) => Response::json(200, &json!({ "ok": false, "data": null, "text": message })),
        }
    }

    /// `apply`, with the consents ticked in Review and, under `dev`, those
    /// `dev` gives. `force` is the console's own: Review offers it for
    /// generated files edited by hand, as the command line's refusal does,
    /// and an agent's `apply` tool has no such argument.
    fn apply_args(&self, input: &Map<String, Value>) -> Vec<String> {
        const FLAGS: [(&str, &str); 5] = [
            ("allow_destructive", "--allow-destructive"),
            ("allow_breaking", "--allow-breaking"),
            ("allow_stubs", "--allow-stubs"),
            ("no_app", "--no-app"),
            ("force", "--force"),
        ];
        let mut args = vec!["apply".to_string()];
        for (key, flag) in FLAGS {
            if input.get(key) == Some(&Value::Bool(true)) || self.allows.contains(&key) {
                args.push(flag.to_string());
            }
        }
        args
    }

    /// An apply made from Review under `dev`: the page and the terminal are
    /// told how it ended, as they are of `dev`'s own.
    fn applied_here(&self, ok: bool, data: Option<&Value>, said: &str) {
        let text = match data {
            Some(data) if ok => {
                let s = &data["summary"];
                // As `apply` counts them: the first says what is counted.
                let done: Vec<String> = [("create", "created"), ("update", "updated"), ("delete", "deleted")]
                    .iter()
                    .map(|(key, word)| (s[*key].as_u64().unwrap_or(0), word))
                    .filter(|(n, _)| *n > 0)
                    .enumerate()
                    .map(|(i, (n, word))| if i > 0 { format!("{n} {word}") } else if n == 1 { format!("1 file {word}") } else { format!("{n} files {word}") })
                    .collect();
                format!("Applied from the console's Review: {}.", if done.is_empty() { "nothing to do".to_string() } else { done.join(", ") })
            }
            Some(data) => format!("The console's Review asked to apply, and it was refused, so nothing was changed: {}.", refusal(data)),
            None => said.to_string(),
        };
        crate::dev::say("apply", &text);
        if let Ok(mut applies) = self.applies.lock() {
            applies.ended(Applied { ok, text, rev: revision(&self.root), by: "console" });
        }
    }

    /// Bring the running app's database up to date with what was just
    /// applied, as `dev` does after its own applies: what the migrator says
    /// is printed in `dev`'s terminal, and how it ended is kept for the page,
    /// which shows a migration that failed until one succeeds.
    fn migrated(&self) -> Value {
        let ran = std::process::Command::new("php")
            .args(["artisan", "migrate", "--force"])
            .current_dir(&self.root)
            .stdin(std::process::Stdio::null())
            .output();
        let (ok, said) = match ran {
            Ok(out) => (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))),
            Err(e) => (false, format!("cannot start php: {e}")),
        };
        for line in said.trim_end().lines() {
            crate::dev::say("db", line);
        }
        if !ok {
            for line in crate::dev::migration_failed(Some("")) {
                crate::dev::say("db", &line);
            }
        }
        let text = if ok { String::new() } else { trimmed(&said) };
        if let Ok(mut applies) = self.applies.lock() {
            applies.migrated(Migrated { ok, text: text.clone(), by: "console" });
        }
        json!({ "ok": ok, "text": if ok { said.trim().to_string() } else { text } })
    }

    /// Review's "Migrate again", under `dev`: `php artisan migrate`, once the
    /// cause of a failed migration is put right.
    fn migrate_again(&self) -> Response {
        if self.app.is_none() || !self.migrate {
            return Response::refused(405, "Only `highlevel dev` migrates the database from the console.");
        }
        let _turn = self.turn.lock();
        crate::dev::say("db", "Migrating again, as the console's Review asked.");
        let migrated = self.migrated();
        Response::json(200, &json!({ "ok": migrated["ok"], "data": null, "text": migrated["text"] }))
    }

    /// Several entry files written together, so that entries that name each
    /// other can arrive at once. The body maps each file to its content, or to
    /// null to delete it.
    fn write(&self, body: &[u8]) -> Response {
        if !matches!(serde_json::from_slice::<Value>(body), Ok(Value::Object(_))) {
            return Response::refused(400, "The files are a JSON object: each path with its content.");
        }
        let _turn = self.turn.lock();
        match mcp::run_with_input(Some(&self.root), &["write".to_string()], body) {
            Ok(ran) => {
                let data = serde_json::from_str::<Value>(&ran.out).ok();
                let said = if ran.err.is_empty() { ran.out } else { ran.err };
                Response::json(200, &json!({ "ok": ran.ok, "data": data, "text": said }))
            }
            Err(message) => Response::json(200, &json!({ "ok": false, "data": null, "text": message })),
        }
    }

    fn agent(&self, request: &Request) -> Response {
        let body = || serde_json::from_slice::<Value>(&request.body).unwrap_or(Value::Null);
        let text = |key: &str| body().get(key).and_then(Value::as_str).unwrap_or("").to_string();
        let done = |result: Result<(), String>| match result {
            Ok(()) => Response::json(200, &json!({ "ok": true })),
            Err(message) => Response::json(200, &json!({ "ok": false, "text": message })),
        };
        match (request.method.as_str(), &request.path["/api/agent".len()..]) {
            ("GET", "") => Response::json(200, &self.agent.status()),
            ("GET", "/events") => {
                let after = request.query.split('&').find_map(|pair| pair.strip_prefix("after=")).and_then(|n| n.parse().ok()).unwrap_or(0);
                Response::json(200, &self.agent.events(after))
            }
            ("POST", "/send") if !self.has_project() => done(Err("There is no project here yet. Start one first.".to_string())),
            ("POST", "/send") => done(self.agent.send(&text("prompt"))),
            ("POST", "/stop") => {
                self.agent.stop();
                done(Ok(()))
            }
            ("POST", "/reset") => {
                self.agent.reset();
                done(Ok(()))
            }
            ("POST", "/login") => done(self.agent.login()),
            ("POST", "/login/answer") => done(self.agent.login_answer(&text("text"))),
            ("POST", "/login/cancel") => {
                self.agent.login_cancel();
                done(Ok(()))
            }
            _ => Response::refused(405, "That is not something the console does."),
        }
    }

    /// "Make the app": start `highlevel new` here, follow it, stop it.
    fn make(&self, request: &Request) -> Response {
        match (request.method.as_str(), &request.path["/api/make".len()..]) {
            ("GET", "") => {
                let after = request.query.split('&').find_map(|pair| pair.strip_prefix("after=")).and_then(|n| n.parse().ok()).unwrap_or(0);
                Response::json(200, &self.make.status(after))
            }
            ("POST", "") => {
                if self.app.is_some() {
                    return Response::json(200, &json!({ "ok": false, "text": "The app is here already: `highlevel dev` runs it." }));
                }
                if self.agent.running() {
                    return Response::json(200, &json!({ "ok": false, "text": "The agent is at work. Stop it, or wait for it to finish, then make the app." }));
                }
                let body = serde_json::from_slice::<Value>(&request.body).unwrap_or(Value::Null);
                match self.make.start(body.get("admin").and_then(Value::as_str)) {
                    Ok(()) => Response::json(200, &json!({ "ok": true })),
                    Err(message) => Response::json(200, &json!({ "ok": false, "text": message })),
                }
            }
            ("POST", "/stop") => {
                self.make.stop();
                Response::json(200, &json!({ "ok": true }))
            }
            _ => Response::refused(405, "That is not something the console does."),
        }
    }

    /// lucide-react's icons, as the app has it installed, else as Highlevel
    /// holds them: every name, with the names of the app's own icons beside
    /// them, or the lines of those asked for (`?names=ShoppingBag,Sparkles`),
    /// and the app's own among them taken apart to be drawn as the pages
    /// draw them. One of its own that the app could not keep is not drawn.
    fn lucide(&self, query: &str) -> Response {
        let asked: Vec<String> = query
            .split('&')
            .filter_map(|pair| pair.strip_prefix("names="))
            .flat_map(|names| names.split(',').map(|n| n.trim().to_string()).collect::<Vec<_>>())
            .filter(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric()))
            .take(200)
            .collect();
        let installed = crate::icons::installed(&self.root);
        if asked.is_empty() {
            let names: Vec<String> = match installed {
                Some(names) => names.into_iter().collect(),
                None => crate::icons::lucide_names().map(String::from).collect(),
            };
            let own: Vec<String> = crate::icons::own(&self.root).into_keys().collect();
            return Response::json(200, &json!({ "names": names, "own": own }));
        }
        let names: Vec<&str> = asked.iter().map(String::as_str).collect();
        let icons: std::collections::BTreeMap<String, String> = match installed {
            Some(_) => crate::brand::lucide_icons(&self.root, &names),
            None => names.iter().filter_map(|n| Some((n.to_string(), crate::icons::lucide_shapes(n)?))).collect(),
        };
        let own: Map<String, Value> = crate::icons::own(&self.root)
            .into_iter()
            .filter(|(name, svg)| asked.contains(name) && crate::icons::own_problem(svg).is_none())
            .filter_map(|(name, svg)| {
                let parts = crate::icons::own_parts(&svg)?;
                let paint: Map<String, Value> = parts.paint.into_iter().map(|(k, v)| (k, json!(v))).collect();
                Some((name, json!({ "viewBox": parts.view_box, "paint": paint, "body": parts.body })))
            })
            .collect();
        Response::json(200, &json!({ "icons": icons, "own": own }))
    }

    /// An image of the brand's, as SVG text, to be drawn in the previews.
    fn brand_image(&self, name: &str) -> Response {
        if !crate::brand::image_name_ok(name) {
            return Response::refused(404, "Not found.");
        }
        match crate::brand::images(&self.root).remove(name) {
            Some(svg) => Response::json(200, &json!({ "svg": svg })),
            None => Response::refused(404, "Not found."),
        }
    }

    fn answer(&self, request: &Request) -> Response {
        // A page on another site that points a name at this address is not the console.
        if !self.hosts.contains(&request.host) {
            return Response::refused(403, "This address is not the console's.");
        }
        let api = request.path.starts_with("/api/");
        if api && request.token != self.token {
            return Response::refused(403, "This request did not come from the console's page.");
        }
        // While `new` makes the app, nothing else changes the folder.
        let changes = matches!(request.path.as_str(), "/api/write" | "/api/migrate" | "/api/agent/send") || request.path.starts_with("/api/tool/");
        if request.method == "POST" && changes && self.make.running() {
            return Response::refused(409, "The app is being made: the console changes nothing until `highlevel new` is done.");
        }
        match (request.method.as_str(), request.path.as_str()) {
            ("GET", "/") => Response::text(200, "text/html; charset=utf-8", &INDEX.replace("__TOKEN__", &self.token)),
            ("GET", path) if SCRIPTS.iter().any(|(name, _)| *name == path) => {
                let script = SCRIPTS.iter().find(|(name, _)| *name == path).map(|(_, text)| *text).unwrap_or("");
                Response::text(200, "text/javascript; charset=utf-8", script)
            }
            ("GET", "/console.css") => Response::text(200, "text/css; charset=utf-8", STYLE),
            ("GET", "/api/state") => Response::json(200, &self.state()),
            ("GET", "/api/rev") => {
                let rev = if self.has_project() { revision(&self.root) } else { String::new() };
                let dev = self.applies.lock().map(|a| a.seq).unwrap_or(0);
                Response::json(200, &json!({ "rev": rev, "project": self.has_project(), "dev": dev }))
            }
            ("GET", "/api/lucide") => self.lucide(&request.query),
            ("GET", path) if path.starts_with("/api/brand/") => self.brand_image(&path["/api/brand/".len()..]),
            ("POST", "/api/write") => self.write(&request.body),
            ("POST", "/api/migrate") => self.migrate_again(),
            ("POST", path) if path.starts_with("/api/tool/") => self.tool(&path["/api/tool/".len()..], &request.body),
            (_, path) if path == "/api/agent" || path.starts_with("/api/agent/") => self.agent(request),
            (_, path) if path == "/api/make" || path.starts_with("/api/make/") => self.make(request),
            (_, path) if api || path == "/" => Response::refused(405, "That is not something the console does."),
            _ => Response::refused(404, "Not found."),
        }
    }
}

fn open_browser(url: &str) {
    let (program, args): (&str, Vec<&str>) = if cfg!(target_os = "macos") {
        ("open", vec![url])
    } else if cfg!(windows) {
        ("cmd", vec!["/C", "start", "", url])
    } else {
        ("xdg-open", vec![url])
    };
    let _ = std::process::Command::new(program)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
}

/// A console that is listening and not yet answering.
pub struct Console {
    listener: TcpListener,
    server: Arc<Server>,
    pub url: String,
}

pub fn bind(root: &Path, opts: &Options) -> Result<Console, String> {
    let listener = TcpListener::bind((opts.host.as_str(), opts.port)).map_err(|e| format!("cannot listen on {}:{}: {e}", opts.host, opts.port))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let shown = if opts.host.contains(':') { format!("[{}]", opts.host) } else { opts.host.clone() };
    let mut hosts = vec![format!("{}:{port}", shown.to_ascii_lowercase())];
    if ["127.0.0.1", "::1", "localhost", "0.0.0.0"].contains(&opts.host.as_str()) {
        hosts.extend([format!("127.0.0.1:{port}"), format!("localhost:{port}"), format!("[::1]:{port}")]);
    }
    let server = Arc::new(Server {
        root: root.to_path_buf(),
        token: new_token(),
        hosts,
        turn: Mutex::new(()),
        app: opts.app.clone(),
        migrate: opts.migrate,
        allows: opts.allows.clone(),
        applies: Arc::new(Mutex::new(Applies::default())),
        agent: Agent::new(root),
        make: crate::make::Make::new(root),
    });
    let url = format!("http://{shown}:{port}/");
    if opts.open {
        open_browser(&url);
    }
    Ok(Console { listener, server, url })
}

impl Console {
    /// How the applies stand, for `dev` to say how its own go.
    pub fn applies(&self) -> Arc<Mutex<Applies>> {
        self.server.applies.clone()
    }

    /// Answer requests until the program ends.
    pub fn run(&self) {
        for stream in self.listener.incoming() {
            let Ok(stream) = stream else { continue };
            let server = self.server.clone();
            std::thread::spawn(move || {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
                match read_request(&stream) {
                    Some(Ok(request)) => send(&stream, &server.answer(&request)),
                    Some(Err(response)) => send(&stream, &response),
                    None => {}
                }
            });
        }
    }

    /// Stop what the console started: an agent at work, a sign-in left open.
    pub fn shutdown(&self) {
        self.server.agent.shutdown();
        self.server.make.shutdown();
    }
}

/// The console on its own, without the app running beside it.
pub fn serve(root: &Path, opts: &Options) -> Result<(), String> {
    let console = Arc::new(bind(root, opts).map_err(|e| format!("{e}. Pass --port to use another port, or --port 0 for any free one."))?);
    // Whoever started the console may stop reading what it prints; it serves on regardless.
    {
        use std::io::Write;
        let _ = writeln!(std::io::stdout(), "Highlevel console: {}\nPress Ctrl-C to stop.", console.url);
    }
    let _ = std::io::stdout().flush();
    {
        let console = console.clone();
        let _ = ctrlc::set_handler(move || {
            console.shutdown();
            std::process::exit(130);
        });
    }
    console.run();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server() -> Server {
        Server {
            root: std::env::temp_dir().join("highlevel-console-none"),
            token: "secret".into(),
            hosts: vec!["127.0.0.1:7878".into(), "localhost:7878".into()],
            turn: Mutex::new(()),
            app: None,
            migrate: false,
            allows: Vec::new(),
            applies: Arc::new(Mutex::new(Applies::default())),
            agent: Agent::new(Path::new(".")),
            make: crate::make::Make::new(Path::new(".")),
        }
    }

    #[test]
    fn an_apply_from_review_under_dev_gives_the_consents_dev_gives() {
        let mut s = server();
        s.allows = vec!["allow_stubs", "allow_breaking"];
        let input = json!({ "force": true, "allow_breaking": false, "no_app": "yes" });
        assert_eq!(s.apply_args(input.as_object().unwrap()), ["apply", "--allow-breaking", "--allow-stubs", "--force"]);
        let mut applies = Applies::default();
        applies.started();
        applies.started();
        assert_eq!(applies.json(&s.allows)["seq"], json!(1));
        applies.ended(Applied { ok: false, text: "error: refused".into(), rev: "r".into(), by: "dev" });
        let shown = applies.json(&s.allows);
        assert_eq!((shown["applying"].clone(), shown["seq"].clone(), shown["last"]["ok"].clone()), (json!(false), json!(2), json!(false)));
        // What the terminal and the page are told, in words rather than the refusal's code.
        let refused = json!({ "error": "destructive changes", "schema": [
            { "text": "drop column orders.gift", "destructive": true },
            { "text": "add column orders.note", "destructive": false },
        ] });
        assert_eq!(refusal(&refused), "this would lose data: drop column orders.gift");
        let refused = json!({ "error": "escaped files", "files": [{ "path": "app/A.php", "action": "conflict" }, { "path": "app/B.php", "action": "update" }] });
        assert_eq!(refusal(&refused), "files changed by hand, or not written by Highlevel, stand in the way: app/A.php");
    }

    #[test]
    fn a_failed_migration_is_kept_as_what_failed_and_why() {
        let said = "\n   INFO  Running migrations.  \n\n  2026_01_01_000002_highlevel_batch_2 .............. 3.41ms FAIL\n\n   Illuminate\\Database\\QueryException \n\n  SQLSTATE[HY000]: General error: 1 duplicate column name: gift\n\n  at vendor/laravel/framework/src/Illuminate/Database/Connection.php:825\n    821▕     $this->getName(), $query,\n  ➜ 825▕     throw new QueryException(\n\n      +9 vendor frames \n  10  database/migrations/2026_01_01_000002_highlevel_batch_2.php:14\n";
        assert_eq!(
            trimmed(said),
            "2026_01_01_000002_highlevel_batch_2 3.41ms FAIL\nIlluminate\\Database\\QueryException\nSQLSTATE[HY000]: General error: 1 duplicate column name: gift"
        );
        // Without the terminal's colours; a message that starts with "at" is a message.
        assert_eq!(trimmed("\x1b[41;1m ParseError \x1b[49;22m\n\n  at least one table is needed\n"), "ParseError\nat least one table is needed");
        let long = (0..20).map(|n| format!("line {n}")).collect::<Vec<_>>().join("\n");
        assert_eq!(trimmed(&long).lines().count(), 13);
        // The page is told how the migration ended, and that something changed.
        let mut applies = Applies::default();
        applies.migrated(Migrated { ok: false, text: "SQLSTATE".into(), by: "dev" });
        let shown = applies.json(&[]);
        assert_eq!((shown["migration"].clone(), shown["seq"].clone()), (json!({ "ok": false, "text": "SQLSTATE", "by": "dev" }), json!(1)));
    }

    #[test]
    fn the_revision_sees_a_generated_file_edited_by_hand() {
        let root = std::env::temp_dir().join(format!("highlevel-console-rev-{}", std::process::id()));
        std::fs::create_dir_all(root.join("highlevel/state")).unwrap();
        std::fs::create_dir_all(root.join("app")).unwrap();
        let files = r#"{"tool_version": "0", "lang": "php", "files": {"app/A.php": {"hash": "a"}, "app/B.php": {"hash": "b", "owned": true}}}"#;
        std::fs::write(root.join("highlevel/state/files.json"), files).unwrap();
        std::fs::write(root.join("app/A.php"), "<?php\n").unwrap();
        std::fs::write(root.join("app/B.php"), "<?php\n").unwrap();
        let before = revision(&root);
        // A file of yours is yours to change.
        std::fs::write(root.join("app/B.php"), "<?php\n// mine\n").unwrap();
        assert_eq!(revision(&root), before);
        std::fs::write(root.join("app/A.php"), "<?php\n// by hand\n").unwrap();
        assert_ne!(revision(&root), before);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_brand_is_read_for_the_previews() {
        let mut s = server();
        let root = std::env::temp_dir().join(format!("highlevel-console-brand-{}", std::process::id()));
        let icons = root.join("node_modules/lucide-react/dist/esm/icons");
        std::fs::create_dir_all(&icons).unwrap();
        std::fs::create_dir_all(root.join("highlevel/brand")).unwrap();
        std::fs::write(icons.join("shopping-bag.js"), "const __iconNode = [[\"path\", { d: \"M6 2 3 6\", key: \"a\" }]];\n").unwrap();
        std::fs::write(root.join("highlevel/brand/mark.svg"), "<svg xmlns=\"http://www.w3.org/2000/svg\"/>").unwrap();
        s.root = root.clone();
        let read = |path: &str, query: &str| {
            let mut r = request("GET", path, "localhost:7878", "secret");
            r.query = query.into();
            let answer = s.answer(&r);
            (answer.status, serde_json::from_slice::<Value>(&answer.body).unwrap_or(Value::Null))
        };
        assert_eq!(read("/api/lucide", "").1["names"], json!(["ShoppingBag"]));
        assert_eq!(read("/api/lucide", "names=ShoppingBag,Nope").1["icons"], json!({ "ShoppingBag": "<path d=\"M6 2 3 6\"/>" }));
        // The app's own icons are drawn from their parts, as the pages draw them; one it could not keep is not.
        std::fs::create_dir_all(root.join("highlevel/icons")).unwrap();
        let ledger = "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\" fill=\"currentColor\">\n<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\"/>\n</svg>\n";
        std::fs::write(root.join("highlevel/icons/Ledger.svg"), ledger).unwrap();
        std::fs::write(root.join("highlevel/icons/Styled.svg"), "<svg xmlns=\"http://www.w3.org/2000/svg\"><style>body{}</style></svg>").unwrap();
        assert_eq!(read("/api/lucide", "").1["own"], json!(["Ledger", "Styled"]));
        let drawn = read("/api/lucide", "names=ShoppingBag,Ledger,Styled").1;
        assert_eq!(drawn["own"], json!({ "Ledger": { "viewBox": "0 0 24 24", "paint": { "fill": "currentColor" }, "body": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\"/>" } }));
        assert_eq!(drawn["icons"].as_object().map(|o| o.len()), Some(1));
        assert!(read("/api/brand/mark.svg", "").1["svg"].as_str().unwrap().starts_with("<svg"));
        assert_eq!(read("/api/brand/..%2Fui.json", "").0, 404);
        assert_eq!(read("/api/brand/other.svg", "").0, 404);
        let _ = std::fs::remove_dir_all(root);
    }

    fn request(method: &str, path: &str, host: &str, token: &str) -> Request {
        Request { method: method.into(), path: path.into(), query: String::new(), host: host.into(), token: token.into(), body: Vec::new() }
    }

    #[test]
    fn only_the_consoles_own_page_reaches_the_api() {
        let s = server();
        // The page itself is served to anyone who asks this address for it.
        let page = s.answer(&request("GET", "/", "127.0.0.1:7878", ""));
        assert_eq!(page.status, 200);
        assert!(String::from_utf8_lossy(&page.body).contains("secret"));
        // The API asks for the token the page carries.
        assert_eq!(s.answer(&request("GET", "/api/state", "127.0.0.1:7878", "")).status, 403);
        assert_eq!(s.answer(&request("POST", "/api/tool/apply", "127.0.0.1:7878", "guess")).status, 403);
        assert_eq!(s.answer(&request("GET", "/api/state", "127.0.0.1:7878", "secret")).status, 200);
        // Another name pointed at this address is refused, page and all.
        assert_eq!(s.answer(&request("GET", "/", "evil.example:7878", "")).status, 403);
        assert_eq!(s.answer(&request("GET", "/api/state", "evil.example:7878", "secret")).status, 403);
        assert_eq!(s.answer(&request("GET", "/nothing", "localhost:7878", "")).status, 404);
    }

    #[test]
    fn a_folder_without_a_project_is_where_the_wizard_starts() {
        let s = server();
        let state: Value = serde_json::from_slice(&s.answer(&request("GET", "/api/state", "localhost:7878", "secret")).body).unwrap();
        assert_eq!(state["project"], false);
        // Nor is it any language's app yet: the wizard ends with the commands that make one.
        assert_eq!(state["made"], serde_json::json!({"php": false, "go": false, "rust": false}));
        // Nothing but starting a project works until there is one.
        let refused: Value = serde_json::from_slice(&s.tool("check", b"").body).unwrap();
        assert_eq!(refused["ok"], false);
        assert_eq!(refused["text"], "There is no project here yet.");
    }
}
