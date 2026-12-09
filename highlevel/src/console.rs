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
const SCRIPTS: [(&str, &str); 22] = [
    ("/console.js", include_str!("console/console.js")),
    ("/marks.js", include_str!("console/marks.js")),
    ("/sound.js", include_str!("console/sound.js")),
    ("/field.js", include_str!("console/field.js")),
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
    ("/studio.js", include_str!("console/studio.js")),
    ("/agent.js", include_str!("console/agent.js")),
    ("/models.js", include_str!("console/models.js")),
    ("/workspace.js", include_str!("console/workspace.js")),
    ("/deploy.js", include_str!("console/deploy.js")),
    ("/git.js", include_str!("console/git.js")),
    ("/modules.js", include_str!("console/modules.js")),
];
/// The languages the console speaks: English, then the others, each with
/// what it says in place of the English, written by sentence.
pub const LANGUAGES: [&str; 10] = ["en", "zh", "hi", "es", "ar", "fr", "bn", "pt", "ru", "id"];
const CATALOGUES: [(&str, &str); 9] = [
    ("zh", include_str!("console/i18n/zh.json")),
    ("hi", include_str!("console/i18n/hi.json")),
    ("es", include_str!("console/i18n/es.json")),
    ("ar", include_str!("console/i18n/ar.json")),
    ("fr", include_str!("console/i18n/fr.json")),
    ("bn", include_str!("console/i18n/bn.json")),
    ("pt", include_str!("console/i18n/pt.json")),
    ("ru", include_str!("console/i18n/ru.json")),
    ("id", include_str!("console/i18n/id.json")),
];
const I18N: &str = include_str!("console/i18n.js");
const STYLE: &str = include_str!("console/console.css");
const STUDIO_STYLE: &str = include_str!("console/studio.css");

/// The icons the console draws its own controls with: lucide's, read once
/// as the page loads, so that none waits for a request.
const UI_ICONS: [&str; 120] = [
    "CircleStop", "House", "Database", "Workflow", "Route", "Waypoints", "Palette", "SquareFunction", "Settings", "Sparkles", "Search", "Command", "Network",
    "Table2", "KeyRound", "Link", "Shield", "Webhook", "PanelRightClose", "PanelRightOpen", "History", "Undo2", "Play", "Zap", "Plus",
    "ChevronRight", "ChevronDown", "ChevronsUpDown", "X", "ArrowUp", "Square", "AtSign", "Sun", "Moon", "Monitor", "FileJson", "Bell",
    "PanelsTopLeft", "AppWindow", "Rocket", "Check", "TriangleAlert", "CircleAlert", "CircleCheck", "Info", "Copy", "ExternalLink", "Layers",
    "Braces", "Calendar", "Clock", "Terminal", "Mail", "Lock", "Folder", "FolderOpen", "FolderPlus", "Server", "LoaderCircle", "RefreshCw",
    "GitBranch", "Code", "Globe", "BookOpen", "Keyboard", "Box", "Activity", "Download", "Cloud", "Trash2", "Pencil", "ArrowRight", "ArrowLeft", "ListChecks", "CornerDownLeft",
    "LayoutGrid", "Blocks", "Volume2", "VolumeX", "ArrowLeftRight", "Paperclip", "FileText", "Image", "FileCode",
    "CloudUpload", "GitCommitHorizontal", "LogIn", "CircleX", "ScrollText", "MapPin", "ArrowDown",
    "CreditCard", "MessageSquare", "Megaphone", "ShieldCheck", "NotebookPen", "Coins", "Users", "Puzzle", "Plug", "SlidersHorizontal", "Receipt", "MessagesSquare", "LifeBuoy", "CalendarClock", "Heart", "Languages",
    "Settings2", "Flag", "Repeat", "Wallet", "MessageSquareText", "Star", "TicketPercent", "CalendarCheck", "UserPlus", "ListTodo", "Vote", "CalendarPlus", "Landmark",
];

fn icons_script() -> String {
    let icons: Map<String, Value> = UI_ICONS.iter().filter_map(|name| Some((name.to_string(), json!(crate::icons::lucide_shapes(name)?)))).collect();
    format!("// lucide's icons, under the ISC licence, as the console draws its own controls with them.\nconst UI_ICONS = {};\n", Value::Object(icons))
}

/// The page's own files: its scripts and its sheets.
fn asset(path: &str) -> Option<Response> {
    if path == "/icons.js" {
        return Some(Response::text(200, "text/javascript; charset=utf-8", &icons_script()));
    }
    if path == "/i18n.js" {
        return Some(Response::text(200, "text/javascript; charset=utf-8", I18N));
    }
    if let Some(lang) = path.strip_prefix("/i18n/").and_then(|p| p.strip_suffix(".js")) {
        let lang = LANGUAGES.iter().find(|l| **l == lang)?;
        return Some(Response::text(200, "text/javascript; charset=utf-8", &format!("I18N.use({});\n", catalogue(lang))));
    }
    if let Some((_, script)) = SCRIPTS.iter().find(|(name, _)| *name == path) {
        return Some(Response::text(200, "text/javascript; charset=utf-8", script));
    }
    match path {
        "/console.css" => Some(Response::text(200, "text/css; charset=utf-8", STYLE)),
        "/studio.css" => Some(Response::text(200, "text/css; charset=utf-8", STUDIO_STYLE)),
        _ => None,
    }
}

/// What a language says in place of the English: `{}` for English itself.
fn catalogue(lang: &str) -> Value {
    let text = CATALOGUES.iter().find(|(l, _)| *l == lang).map_or("{}", |(_, text)| text);
    serde_json::from_str(text).unwrap_or_else(|_| json!({}))
}

/// The language the page is served in: the one picked in the console, kept
/// in the `highlevel-lang` cookie, or else the first of the browser's own
/// languages the console speaks, or else English. Chinese written in its
/// traditional characters is not taken for the simplified the console
/// speaks: that reader is served their next language, and may pick it.
fn language(cookie: &str, accept: &str) -> &'static str {
    let known = |tag: &str| {
        let tag = tag.trim().to_ascii_lowercase().replace('_', "-");
        let traditional = ["zh-tw", "zh-hk", "zh-mo", "zh-hant"].iter().any(|t| tag == *t || tag.starts_with(&format!("{t}-")));
        let primary = tag.split('-').next().unwrap_or_default().to_string();
        LANGUAGES.iter().copied().find(|l| *l == primary && !traditional)
    };
    let picked = cookie.split(';').filter_map(|c| c.trim().strip_prefix("highlevel-lang=")).find_map(|v| LANGUAGES.iter().copied().find(|l| *l == v.trim()));
    if let Some(lang) = picked {
        return lang;
    }
    let mut wanted: Vec<(f32, usize, &str)> = accept
        .split(',')
        .enumerate()
        .filter_map(|(i, part)| {
            let mut bits = part.split(';');
            let tag = bits.next()?.trim();
            let q = bits.find_map(|b| b.trim().strip_prefix("q=")).map_or(Some(1.0), |q| q.trim().parse::<f32>().ok())?;
            (q > 0.0 && !tag.is_empty() && tag != "*").then_some((q, i, tag))
        })
        .collect();
    wanted.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    wanted.iter().find_map(|(_, _, tag)| known(tag)).unwrap_or("en")
}

/// The page, in its language, with its token, and whether it may ask the
/// internet for anything: `HIGHLEVEL_OFFLINE=1` or `DO_NOT_TRACK=1` says it may not.
fn page(token: &str, lang: &str) -> String {
    let set = |name: &str| std::env::var(name).is_ok_and(|v| !v.is_empty() && v != "0");
    let offline = set("HIGHLEVEL_OFFLINE") || set("DO_NOT_TRACK");
    let reading = catalogue(lang)["Reading the app…"].as_str().unwrap_or("Reading the app…").replace('<', "&lt;");
    INDEX
        .replace("__TOKEN__", token)
        .replace("__OFFLINE__", if offline { "1" } else { "" })
        .replace("__LANG__", lang)
        .replace("__DIR__", if lang == "ar" { "rtl" } else { "ltr" })
        .replace("Reading the app…", &reading)
}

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
    /// Serve a work directory of projects rather than one project: only
    /// `highlevel dev` outside any project asks for this.
    pub workspace: bool,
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
    /// Deploys, an application made on Laravel Cloud, and signing in to it.
    deploys: Arc<crate::deploy::Deploys>,
    /// One change to the repository at a time: a commit, a push, a switch.
    git: Mutex<()>,
}

struct Request {
    method: String,
    path: String,
    query: String,
    host: String,
    token: String,
    /// The language the page is served in, from the request's cookie and
    /// the browser's languages.
    lang: &'static str,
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
    let (mut cookie, mut accept) = (String::new(), String::new());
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
            "cookie" => cookie = value.trim().to_string(),
            "accept-language" => accept = value.trim().to_string(),
            _ => {}
        }
    }
    // A file for the agent may weigh what its kind allows; it is checked once read.
    let most = if path.ends_with("/api/agent/attach") { crate::attach::MOST_BYTES } else { MAX_BODY };
    if length > most {
        return Some(Err(Response::refused(413, "The request is too large.")));
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).ok()?;
    let lang = language(&cookie, &accept);
    Some(Ok(Request { method, path: path.to_string(), query: query.to_string(), host, token, lang, body }))
}

fn send(mut stream: &TcpStream, response: &Response) {
    let head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'self'; connect-src 'self' https://api.github.com; style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-ancestors 'none'; base-uri 'none'; form-action 'none'\r\nConnection: close\r\n\r\n",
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
    fn new(root: &Path, token: &str, hosts: &[String], app: Option<String>, migrate: bool, allows: Vec<&'static str>) -> Server {
        Server {
            root: root.to_path_buf(),
            token: token.to_string(),
            hosts: hosts.to_vec(),
            turn: Mutex::new(()),
            app,
            migrate,
            allows,
            applies: Arc::new(Mutex::new(Applies::default())),
            agent: Agent::new(root),
            make: crate::make::Make::new(root),
            deploys: crate::deploy::Deploys::new(root),
            git: Mutex::new(()),
        }
    }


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
        let unfinished = crate::create::unfinished(&self.root);
        let base = json!({
            "version": env!("CARGO_PKG_VERSION"),
            "root": folder.display().to_string(),
            "folder": name,
            "laravel": self.root.join("artisan").exists(),
            // Which language's app the folder already is, as `apply` looks for each.
            // A `new` stopped part-way leaves these files, and the app is not made.
            "made": {
                "php": unfinished.is_none() && self.root.join("artisan").exists(),
                "go": unfinished.is_none() && self.root.join("go.mod").exists(),
                "rust": unfinished.is_none() && std::fs::read_to_string(self.root.join("Cargo.toml")).is_ok_and(|t| t.contains("laravel-rust")),
            },
            // How far a `new` that did not finish got: making it again carries on from there.
            "unfinished": unfinished.as_ref().map(|u| json!({ "done": u.done, "total": u.total, "next": u.next })),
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
        let (ok, said) = crate::dev::migrate_once(&self.root);
        for line in said.trim_end().lines() {
            crate::dev::say("db", line);
        }
        if !ok {
            for line in crate::dev::migration_failed(&self.root, Some("")) {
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

    /// A module's setting given its value in the app's `.env`, which is kept
    /// out of git: the key a service gives, typed into the Modules section.
    /// Only a name a module reads, never a value read back.
    fn set_env(&self, body: &[u8]) -> Response {
        let said = |ok: bool, text: String| Response::json(200, &json!({ "ok": ok, "text": text }));
        let input: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
        let (Some(name), Some(value)) = (input["name"].as_str(), input["value"].as_str()) else {
            return Response::refused(400, "Give the setting's `name` and its `value`.");
        };
        if !crate::modules::reads(name) {
            return said(false, format!("`{name}` is not a setting a module reads, so the console does not write it. Set it in .env yourself."));
        }
        if value.contains(['\n', '\r']) {
            return said(false, format!("A value for `{name}` is one line."));
        }
        let _turn = self.turn.lock();
        let path = self.root.join(".env");
        let Ok(text) = std::fs::read_to_string(&path) else {
            return said(false, "There is no .env yet. Run `cp .env.example .env` first, as `highlevel doctor` says.".into());
        };
        // A .env that git keeps would carry the key to everyone who has the repository.
        let tracked = std::process::Command::new("git")
            .args(["ls-files", "--error-unmatch", ".env"])
            .current_dir(&self.root)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if tracked {
            return said(false, "This .env is committed to git, so a key written to it would go wherever the repository goes. Take it out of git first (`git rm --cached .env`, and add `.env` to .gitignore).".into());
        }
        let line = format!("{name}={}", env_quoted(value));
        let mut found = false;
        let mut lines: Vec<String> = text
            .lines()
            .map(|l| {
                let named = l.trim_start().strip_prefix(name).is_some_and(|rest| rest.trim_start().starts_with('='));
                if named && !found {
                    found = true;
                    line.clone()
                } else {
                    l.to_string()
                }
            })
            .collect();
        if !found {
            lines.push(line);
        }
        let mut out = lines.join("\n");
        out.push('\n');
        if let Err(e) = std::fs::write(&path, out) {
            return said(false, format!("The console could not write .env: {e}."));
        }
        let text = if value.is_empty() { format!("`{name}` is empty in .env now.") } else { format!("`{name}` is saved in .env.") };
        said(true, text)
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

    /// Take back what one run of the agent changed: each file as it was
    /// before the run. Refused, with nothing changed, when the agent is at
    /// work or any of those files has changed since the run left it.
    fn undo(&self, run: u64) -> Response {
        let refused = |text: &str| Response::json(200, &json!({ "ok": false, "text": text }));
        if self.agent.running() {
            return refused("The agent is at work. Stop it, or wait for it to finish, then undo.");
        }
        let Some((before, after)) = self.agent.run_files(run) else { return refused("There is nothing of that run to undo.") };
        let _turn = self.turn.lock();
        let now = crate::agent::files(&self.root);
        let touched: Vec<String> = crate::agent::changed(&before, &after).iter().filter_map(|c| c["path"].as_str().map(str::to_string)).collect();
        if let Some(moved) = touched.iter().find(|p| now.get(*p) != after.get(*p)) {
            return refused(&format!("{moved} has changed since the agent left it, so its changes are not taken back. Undo what changed it first, or change it back by hand."));
        }
        for path in &touched {
            let at = self.root.join(path);
            let done = match before.get(path) {
                Some(text) => at.parent().map(std::fs::create_dir_all).unwrap_or(Ok(())).and_then(|_| std::fs::write(&at, text)),
                None => std::fs::remove_file(&at),
            };
            if let Err(e) = done {
                return refused(&format!("{path} could not be written back: {e}. The other files may be taken back already."));
            }
        }
        self.agent.undone(run);
        Response::json(200, &json!({ "ok": true, "files": touched.len() }))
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
            ("POST", "/send") => {
                let attachments: Vec<u64> = body().get("attachments").and_then(Value::as_array).map(|ids| ids.iter().filter_map(Value::as_u64).collect()).unwrap_or_default();
                done(crate::agent::Harness::from_key(&text("harness")).and_then(|harness| self.agent.send(&text("prompt"), &text("context"), harness, &attachments)))
            }
            ("POST", "/attach") => {
                let name = request.query.split('&').find_map(|pair| pair.strip_prefix("name=")).map(crate::brand::percent_decoded).unwrap_or_default();
                match self.agent.attach(&name, &request.body) {
                    Ok(file) => Response::json(200, &json!({ "ok": true, "file": file })),
                    Err(message) => Response::json(200, &json!({ "ok": false, "text": message })),
                }
            }
            ("POST", "/undo") => self.undo(body().get("run").and_then(Value::as_u64).unwrap_or(0)),
            ("POST", "/stop") => {
                self.agent.stop();
                done(Ok(()))
            }
            ("POST", "/reset") => {
                self.agent.reset();
                done(Ok(()))
            }
            ("POST", "/login") => done(crate::agent::Harness::from_key(&text("harness")).and_then(|harness| self.agent.login(harness))),
            ("POST", "/login/answer") => done(self.agent.login_answer(&text("text"))),
            ("POST", "/login/cancel") => {
                self.agent.login_cancel();
                done(Ok(()))
            }
            _ => Response::refused(405, "That is not something the console does."),
        }
    }

    /// The API as a file to take elsewhere: its OpenAPI document, or a
    /// Postman collection made from it. The same as `highlevel openapi`
    /// prints, `--postman` for the collection.
    fn export(&self, query: &str) -> Response {
        let value = |key: &str| query.split('&').find_map(|pair| pair.strip_prefix(&format!("{key}="))).map(crate::brand::percent_decoded).unwrap_or_default();
        let mut args = vec!["openapi".to_string()];
        let api = value("api");
        if !api.is_empty() {
            args.extend(["--api".to_string(), api]);
        }
        match value("as").as_str() {
            "postman" => args.push("--postman".to_string()),
            "" | "openapi" => {}
            other => return Response::refused(400, &format!("`{other}` is not a way the API is exported: openapi or postman.")),
        }
        match mcp::run_command(Some(&self.root), &args) {
            Ok(ran) if ran.ok => Response { status: 200, kind: "application/json; charset=utf-8", body: ran.out.into_bytes() },
            Ok(ran) => {
                let said: Value = serde_json::from_str(&ran.out).unwrap_or(Value::Null);
                let message = said["error"].as_str().or_else(|| said["message"].as_str()).map(str::to_string).unwrap_or_else(|| ran.err.trim().to_string());
                Response::refused(409, if message.is_empty() { "The API could not be exported." } else { &message })
            }
            Err(message) => Response::refused(500, &message),
        }
    }

    /// Deployments: where the app stands for one, what Laravel Cloud holds of
    /// it, a deployment's logs, and the runs that deploy it, make it on
    /// Cloud, or sign in.
    fn deploy(&self, request: &Request) -> Response {
        use crate::deploy;
        let query = |key: &str| request.query.split('&').find_map(|pair| pair.strip_prefix(key).and_then(|v| v.strip_prefix('='))).map(crate::brand::percent_decoded).unwrap_or_default();
        let done = |result: Result<(), String>| match result {
            Ok(()) => Response::json(200, &json!({ "ok": true })),
            Err(message) => Response::json(200, &json!({ "ok": false, "text": message })),
        };
        match (request.method.as_str(), &request.path["/api/deploy".len()..]) {
            ("GET", "") => Response::json(200, &deploy::local(&self.root, is_app(&self.root))),
            ("GET", "/cloud") => Response::json(200, &deploy::remote(&self.root)),
            ("GET", "/record") => match deploy::recorded(&self.root, &query("id")) {
                Ok(record) => Response::json(200, &json!({ "ok": true, "record": record })),
                Err(refusal) => Response::json(200, &json!({ "ok": false, "text": refusal.message })),
            },
            // As it is kept now, for a deploy still under way: no question to Cloud.
            ("GET", "/kept") => match deploy::record(&self.root, &query("id")) {
                Some(record) => Response::json(200, &json!({ "ok": true, "record": record })),
                None => Response::json(200, &json!({ "ok": false, "text": "No record of that deployment is kept here yet." })),
            },
            ("GET", "/run") => Response::json(200, &self.deploys.log(query("after").parse().unwrap_or(0))),
            ("POST", "/run") => {
                let body = serde_json::from_slice::<Value>(&request.body).unwrap_or(Value::Null);
                let text = |key: &str| body.get(key).and_then(Value::as_str).unwrap_or("").to_string();
                let what = text("what");
                if what == "auth" {
                    return done(self.deploys.start("auth", vec!["auth".to_string()], None));
                }
                let git = deploy::git_state(&self.root);
                if let Some((_, why)) = deploy::blocked(is_app(&self.root), &deploy::found(), &git) {
                    return done(Err(why));
                }
                if !matches!(what.as_str(), "deploy" | "ship") {
                    return done(Err("That is not something Deployments does.".to_string()));
                }
                // A Go or Rust app reaches only the databases its build has a driver for: said before Cloud is asked.
                if what == "ship" && deploy::DATABASES.iter().any(|(key, _)| *key == text("database")) {
                    if let Some(why) = deploy::unusable(&deploy::build_of(&self.root), &text("database")) {
                        return done(Err(why));
                    }
                }
                // Which application is this app's is settled here, as `highlevel deploy` settles it.
                let remote = deploy::remote(&self.root);
                if remote["ok"] != true || remote["signed_in"] != true {
                    return done(Err(remote["message"].as_str().unwrap_or("This computer is not signed in to Laravel Cloud.").to_string()));
                }
                done(match (what.as_str(), remote["application"]["id"].as_str(), remote["environment"]["name"].as_str()) {
                    ("deploy", Some(application), Some(environment)) => deploy::deploy_args(application, environment).and_then(|args| self.deploys.start("deploy", args, Some(remote.clone()))),
                    ("deploy", _, _) => Err(format!("Nothing on Laravel Cloud deploys {} yet: make its application first.", git.repository.as_deref().unwrap_or("this repository"))),
                    (_, Some(_), _) => Err(format!("{} is on Laravel Cloud already, as {}.", git.repository.as_deref().unwrap_or("This repository"), remote["application"]["name"].as_str().unwrap_or("an application"))),
                    _ => deploy::ship_args(&text("name"), &text("region"), &text("database"), &git.prefix).and_then(|args| self.deploys.start("ship", args, None)),
                })
            }
            ("POST", "/stop") => {
                self.deploys.stop();
                Response::json(200, &json!({ "ok": true }))
            }
            _ => Response::refused(405, "That is not something the console does."),
        }
    }

    /// Git: the repository the app is in, what has changed, its history and
    /// branches; and the page's commits, pushes, pulls, switches and reverts,
    /// one at a time.
    fn git(&self, request: &Request) -> Response {
        let query = |key: &str| request.query.split('&').find_map(|pair| pair.strip_prefix(key).and_then(|v| v.strip_prefix('='))).map(crate::brand::percent_decoded).unwrap_or_default();
        match (request.method.as_str(), &request.path["/api/git".len()..]) {
            ("GET", "") => Response::json(200, &crate::git::status(&self.root)),
            ("GET", "/diff") => Response::json(200, &crate::git::changed(&self.root, &query("path"))),
            ("GET", "/log") => Response::json(200, &crate::git::log(&self.root, query("skip").parse().unwrap_or(0))),
            ("GET", "/commit") => Response::json(200, &crate::git::shown(&self.root, &query("hash"))),
            ("POST", path) if path.starts_with('/') => {
                let body = serde_json::from_slice::<Value>(&request.body).unwrap_or(Value::Null);
                let Ok(_one) = self.git.try_lock() else {
                    return Response::json(200, &json!({ "ok": false, "text": "Git is busy with something else from this page: wait for it to finish." }));
                };
                match crate::git::act(&self.root, &path[1..], &body) {
                    Ok(text) => Response::json(200, &json!({ "ok": true, "text": text })),
                    Err(text) => Response::json(200, &json!({ "ok": false, "text": text })),
                }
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
        let changes = matches!(request.path.as_str(), "/api/write" | "/api/migrate" | "/api/env" | "/api/agent/send" | "/api/agent/undo") || request.path.strip_prefix("/api/tool/").is_some_and(|name| !mcp::reads(name)) || request.path.starts_with("/api/git/");
        if request.method == "POST" && changes && self.make.running() {
            return Response::refused(409, "The app is being made: the console changes nothing until `highlevel new` is done.");
        }
        match (request.method.as_str(), request.path.as_str()) {
            ("GET", "/") => Response::text(200, "text/html; charset=utf-8", &page(&self.token, request.lang)),
            ("GET", path) if asset(path).is_some() => asset(path).unwrap_or_else(|| Response::refused(404, "Not found.")),
            ("GET", "/api/state") => Response::json(200, &self.state()),
            ("GET", "/api/rev") => {
                let rev = if self.has_project() { revision(&self.root) } else { String::new() };
                let dev = self.applies.lock().map(|a| a.seq).unwrap_or(0);
                Response::json(200, &json!({ "rev": rev, "project": self.has_project(), "dev": dev }))
            }
            ("GET", "/api/lucide") => self.lucide(&request.query),
            ("GET", path) if path.starts_with("/api/brand/") => self.brand_image(&path["/api/brand/".len()..]),
            ("GET", "/api/export") => self.export(&request.query),
            ("POST", "/api/write") => self.write(&request.body),
            ("POST", "/api/migrate") => self.migrate_again(),
            ("POST", "/api/env") => self.set_env(&request.body),
            ("POST", path) if path.starts_with("/api/tool/") => self.tool(&path["/api/tool/".len()..], &request.body),
            (_, path) if path == "/api/agent" || path.starts_with("/api/agent/") => self.agent(request),
            (_, path) if path == "/api/make" || path.starts_with("/api/make/") => self.make(request),
            (_, path) if path == "/api/deploy" || path.starts_with("/api/deploy/") => self.deploy(request),
            (_, path) if path == "/api/git" || path.starts_with("/api/git/") => self.git(request),
            (_, path) if api || path == "/" => Response::refused(405, "That is not something the console does."),
            _ => Response::refused(404, "Not found."),
        }
    }
}

fn open_browser(url: &str) {
    // On Linux, the desktop's own opener; under WSL, Windows' browser; else GNOME's.
    let tried: Vec<(&str, Vec<&str>)> = if cfg!(target_os = "macos") {
        vec![("open", vec![url])]
    } else if cfg!(windows) {
        vec![("cmd", vec!["/C", "start", "", url])]
    } else {
        vec![("xdg-open", vec![url]), ("wslview", vec![url]), ("cmd.exe", vec!["/C", "start", "", url]), ("gio", vec!["open", url])]
    };
    let opened = tried.iter().any(|(program, args)| {
        std::process::Command::new(program)
            .args(args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .is_ok()
    });
    if !opened {
        use std::io::Write;
        let _ = writeln!(std::io::stdout(), "No program to open a browser with was found here (xdg-open): open {url} in yours.");
    }
}

/// What the console serves: one project, or a work directory of them.
enum Mode {
    /// The folder is a project, or an app to start one in: the console as `dev` serves it.
    Project(Arc<Server>),
    /// A work directory: each folder in it with entries is a project, opened
    /// at `/p/<folder>/`, and new ones are made in it.
    Workspace { root: PathBuf, projects: Mutex<std::collections::BTreeMap<String, Arc<Server>>> },
}

/// The console's front door: the page, Setup, the work directory's
/// projects, and each project's own requests passed on to it.
struct Hub {
    token: String,
    hosts: Vec<String>,
    setup: Arc<crate::setup::Setup>,
    mode: Mode,
}

/// A folder name a project can have: its app's name, as `init` writes it.
fn project_name(text: &str) -> Option<String> {
    let name = crate::wizard::app_name(text);
    // A folder named highlevel/ beside the others would read as the work directory's own entries.
    (!name.is_empty() && name.starts_with(|c: char| c.is_ascii_alphabetic()) && name.len() <= 64 && name != DIR).then_some(name)
}

/// Whether a folder is an app of some language already, entries or not.
pub(crate) fn is_app(root: &Path) -> bool {
    root.join("artisan").exists() || root.join("go.mod").exists() || std::fs::read_to_string(root.join("Cargo.toml")).is_ok_and(|t| t.contains("laravel-rust"))
}

/// A project in a work directory, as its card shows it.
fn summary(dir: &Path, folder: &str) -> Option<Value> {
    let app: Value = serde_json::from_str(&std::fs::read_to_string(dir.join(DIR).join("app.json")).ok()?).ok()?;
    let mut kinds: std::collections::BTreeMap<String, u64> = std::collections::BTreeMap::new();
    let mut newest = 0u64;
    fn walk(dir: &Path, kinds: &mut std::collections::BTreeMap<String, u64>, schema: &mut Vec<Value>, newest: &mut u64) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if path.is_dir() {
                if !matches!(name.as_str(), "state" | ".cache" | "skills") {
                    walk(&path, kinds, schema, newest);
                }
                continue;
            }
            if let Some(at) = entry.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()) {
                *newest = (*newest).max(at.as_secs());
            }
            if !name.ends_with(".json") {
                continue;
            }
            let Ok(value) = std::fs::read_to_string(&path).map(|t| serde_json::from_str::<Value>(&t).unwrap_or(Value::Null)) else { continue };
            let list = match value {
                Value::Array(items) => items,
                one => vec![one],
            };
            for item in list {
                if let Some(kind) = item.get("kind").and_then(Value::as_str) {
                    *kinds.entry(kind.to_string()).or_default() += 1;
                }
                // Each model and the models it belongs to: enough to sketch the schema on the project's card.
                if let (Some("model"), Some(name)) = (item.get("kind").and_then(Value::as_str), item.get("name").and_then(Value::as_str)) {
                    let to: Vec<&str> = item.get("fields").and_then(Value::as_array).into_iter().flatten()
                        .filter(|f| f.get("type").and_then(Value::as_str) == Some("belongs_to"))
                        .filter_map(|f| f.get("model").and_then(Value::as_str))
                        .collect();
                    schema.push(json!({ "name": name, "to": to }));
                }
            }
        }
    }
    let mut schema = Vec::new();
    walk(&dir.join(DIR), &mut kinds, &mut schema, &mut newest);
    schema.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    let lang = app.pointer("/targets/0").and_then(Value::as_str).unwrap_or("php").to_string();
    let unfinished = crate::create::unfinished(dir);
    let made = unfinished.is_none()
        && match lang.as_str() {
            "go" => dir.join("go.mod").exists(),
            "rust" => std::fs::read_to_string(dir.join("Cargo.toml")).is_ok_and(|t| t.contains("laravel-rust")),
            _ => dir.join("artisan").exists(),
        };
    Some(json!({
        "folder": folder,
        "name": app.get("name").and_then(Value::as_str).unwrap_or(folder),
        "lang": lang,
        "database": app.pointer("/connections/default").and_then(Value::as_str).unwrap_or("sqlite"),
        "made": made,
        "unfinished": unfinished.map(|u| json!({ "done": u.done, "total": u.total, "next": u.next })),
        "pages": dir.join(DIR).join("ui.json").is_file(),
        "kinds": kinds,
        "schema": schema,
        "modified": newest,
    }))
}

impl Hub {
    fn workspace(&self) -> Option<&Path> {
        match &self.mode {
            Mode::Workspace { root, .. } => Some(root),
            Mode::Project(_) => None,
        }
    }

    /// A project of the work directory, by its folder, with its own agent and "Make the app".
    fn project(&self, folder: &str) -> Option<Arc<Server>> {
        let Mode::Workspace { root, projects } = &self.mode else { return None };
        if folder.is_empty() || folder.starts_with('.') || folder.contains(['/', '\\']) || folder.contains("..") {
            return None;
        }
        let dir = root.join(folder);
        if !dir.join(DIR).join("app.json").is_file() {
            return None;
        }
        let mut open = projects.lock().unwrap_or_else(|e| e.into_inner());
        Some(open.entry(folder.to_string()).or_insert_with(|| Arc::new(Server::new(&dir, &self.token, &self.hosts, None, false, Vec::new()))).clone())
    }

    fn servers(&self) -> Vec<Arc<Server>> {
        match &self.mode {
            Mode::Project(server) => vec![server.clone()],
            Mode::Workspace { projects, .. } => projects.lock().map(|p| p.values().cloned().collect()).unwrap_or_default(),
        }
    }

    /// The work directory's projects, newest first.
    fn projects(&self) -> Vec<Value> {
        let Some(root) = self.workspace() else { return Vec::new() };
        let mut out: Vec<Value> = std::fs::read_dir(root)
            .map(|entries| {
                entries
                    .flatten()
                    .filter(|e| e.path().is_dir())
                    .filter_map(|e| {
                        let folder = e.file_name().to_string_lossy().to_string();
                        if folder.starts_with('.') {
                            return None;
                        }
                        summary(&e.path(), &folder)
                    })
                    .collect()
            })
            .unwrap_or_default();
        let open = match &self.mode {
            Mode::Workspace { projects, .. } => projects.lock().map(|p| p.clone()).unwrap_or_default(),
            Mode::Project(_) => Default::default(),
        };
        for project in &mut out {
            let server = project["folder"].as_str().and_then(|f| open.get(f));
            project["making"] = json!(server.is_some_and(|s| s.make.running()));
            project["agent"] = json!(server.is_some_and(|s| s.agent.running()));
        }
        out.sort_by(|a, b| b["modified"].as_u64().cmp(&a["modified"].as_u64()).then(a["folder"].as_str().cmp(&b["folder"].as_str())));
        out
    }

    fn hub(&self) -> Value {
        match &self.mode {
            Mode::Project(server) => {
                let folder = server.root.canonicalize().unwrap_or_else(|_| server.root.clone());
                json!({ "mode": "project", "version": env!("CARGO_PKG_VERSION"), "root": folder.display().to_string() })
            }
            Mode::Workspace { root, .. } => {
                let folder = root.canonicalize().unwrap_or_else(|_| root.clone());
                json!({
                    "mode": "workspace",
                    "version": env!("CARGO_PKG_VERSION"),
                    "root": folder.display().to_string(),
                    "folder": folder.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
                    "projects": self.projects(),
                })
            }
        }
    }

    /// A new project in the work directory: its folder, its entries as `init`
    /// writes them from the answers, and then, if asked, its app made around them.
    fn create(&self, body: &[u8]) -> Response {
        let Some(root) = self.workspace() else { return Response::json(200, &json!({ "ok": false, "text": "This console is a project's: new projects are made in a work directory." })) };
        let body = serde_json::from_slice::<Value>(body).unwrap_or(Value::Null);
        let text = |key: &str| body.get(key).and_then(Value::as_str).unwrap_or("").trim().to_string();
        let refused = |text: String| Response::json(200, &json!({ "ok": false, "text": text }));
        let asked = text("name");
        let Some(name) = project_name(&asked) else {
            let why = if crate::wizard::app_name(&asked) == DIR {
                "it would be a folder named highlevel/, which is where a project keeps its entries. Call it something else".to_string()
            } else {
                "it begins with a letter (a to z), then letters, digits and spaces. Its folder and the app's code are named after it".to_string()
            };
            return refused(format!("`{asked}` is not a name a project can have: {why}."));
        };
        let lang = match text("lang").as_str() {
            "" => "php".to_string(),
            l if ["php", "go", "rust"].contains(&l) => l.to_string(),
            other => return refused(format!("`{other}` is not a language Highlevel makes apps in: php, go or rust.")),
        };
        let database = match text("database").as_str() {
            "" => "sqlite".to_string(),
            d if crate::check::DB_DRIVERS.contains(&d) => d.to_string(),
            other => return refused(format!("`{other}` is not a database Laravel knows: {}.", crate::check::DB_DRIVERS.join(", "))),
        };
        let admin = text("admin");
        if !admin.is_empty() && !crate::dry::users::is_email(&admin) {
            return refused(format!("`{admin}` is not an email address."));
        }
        let dir = root.join(&name);
        if dir.exists() && std::fs::read_dir(&dir).map(|mut d| d.next().is_some()).unwrap_or(true) {
            return refused(format!("There is a folder named {name} here already. Give the project another name."));
        }
        let made_folder = !dir.exists();
        if let Err(e) = std::fs::create_dir_all(&dir) {
            return refused(format!("Cannot make the folder {name}: {e}."));
        }
        let mut args = vec!["init".to_string(), "--name".into(), name.clone(), "--lang".into(), lang, "--database".into(), database];
        if body.get("pages").and_then(Value::as_bool).unwrap_or(true) {
            args.push("--pages".into());
        }
        let inited = mcp::run_command(Some(&dir), &args);
        let ok = matches!(&inited, Ok(ran) if ran.ok);
        if !ok {
            let why = match inited {
                Ok(ran) => serde_json::from_str::<Value>(&ran.out).ok().and_then(|v| v.get("error").and_then(Value::as_str).map(str::to_string)).unwrap_or(if ran.err.is_empty() { ran.out } else { ran.err }),
                Err(e) => e,
            };
            if made_folder {
                let _ = std::fs::remove_dir_all(&dir);
            }
            return refused(format!("The project was not made: {}", why.trim().trim_start_matches("error: ")));
        }
        let Some(server) = self.project(&name) else { return refused("The project was made, and cannot be opened.".to_string()) };
        let make = body.get("make").and_then(Value::as_bool).unwrap_or(false);
        let making = make && server.make.start(Some(&admin)).is_ok();
        Response::json(200, &json!({ "ok": true, "folder": name, "making": making }))
    }

    fn setup(&self, request: &Request) -> Response {
        let body = serde_json::from_slice::<Value>(&request.body).unwrap_or(Value::Null);
        match (request.method.as_str(), &request.path["/api/setup".len()..]) {
            ("GET", "") => Response::json(200, &crate::setup::tools()),
            ("GET", "/log") => {
                let after = request.query.split('&').find_map(|pair| pair.strip_prefix("after=")).and_then(|n| n.parse().ok()).unwrap_or(0);
                Response::json(200, &self.setup.log(after))
            }
            ("POST", "/install") => match self.setup.install(body.get("tool").and_then(Value::as_str).unwrap_or("")) {
                Ok(()) => Response::json(200, &json!({ "ok": true })),
                Err(message) => Response::json(200, &json!({ "ok": false, "text": message })),
            },
            ("POST", "/stop") => {
                self.setup.stop();
                Response::json(200, &json!({ "ok": true }))
            }
            _ => Response::refused(405, "That is not something the console does."),
        }
    }

    fn answer(&self, request: &Request) -> Response {
        if !self.hosts.contains(&request.host) {
            return Response::refused(403, "This address is not the console's.");
        }
        let api = request.path.starts_with("/api/") || request.path.starts_with("/p/");
        if api && request.token != self.token {
            return Response::refused(403, "This request did not come from the console's page.");
        }
        match (request.method.as_str(), request.path.as_str()) {
            ("GET", "/api/hub") => return Response::json(200, &self.hub()),
            (_, path) if path == "/api/setup" || path.starts_with("/api/setup/") => return self.setup(request),
            ("POST", "/api/projects") => return self.create(&request.body),
            _ => {}
        }
        match &self.mode {
            Mode::Project(server) => server.answer(request),
            Mode::Workspace { .. } => {
                if let Some(rest) = request.path.strip_prefix("/p/") {
                    let (folder, path) = rest.split_once('/').unwrap_or((rest, ""));
                    let Some(server) = self.project(folder) else { return Response::refused(404, "There is no such project in this work directory.") };
                    let passed = Request { method: request.method.clone(), path: format!("/{path}"), query: request.query.clone(), host: request.host.clone(), token: request.token.clone(), lang: request.lang, body: request.body.clone() };
                    return server.answer(&passed);
                }
                match (request.method.as_str(), request.path.as_str()) {
                    ("GET", "/") => Response::text(200, "text/html; charset=utf-8", &page(&self.token, request.lang)),
                    ("GET", path) if asset(path).is_some() => asset(path).unwrap_or_else(|| Response::refused(404, "Not found.")),
                    (_, path) if path.starts_with("/api/") => Response::refused(404, "Open a project first: this console serves a work directory."),
                    _ => Response::refused(404, "Not found."),
                }
            }
        }
    }
}

/// A console that is listening and not yet answering.
pub struct Console {
    listener: TcpListener,
    hub: Arc<Hub>,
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
    let token = new_token();
    // A work directory only when asked for and the folder is not itself a project.
    let project = !opts.workspace || opts.app.is_some() || root.join(DIR).join("app.json").is_file() || is_app(root);
    let mode = if project {
        Mode::Project(Arc::new(Server::new(root, &token, &hosts, opts.app.clone(), opts.migrate, opts.allows.clone())))
    } else {
        Mode::Workspace { root: root.to_path_buf(), projects: Mutex::new(Default::default()) }
    };
    let hub = Arc::new(Hub { token, hosts, setup: crate::setup::Setup::new(), mode });
    let url = format!("http://{shown}:{port}/");
    if opts.open {
        open_browser(&url);
    }
    Ok(Console { listener, hub, url })
}

impl Console {
    /// How the applies stand, for `dev` to say how its own go.
    pub fn applies(&self) -> Arc<Mutex<Applies>> {
        match &self.hub.mode {
            Mode::Project(server) => server.applies.clone(),
            Mode::Workspace { .. } => Arc::new(Mutex::new(Applies::default())),
        }
    }

    /// Answer requests until the program ends.
    pub fn run(&self) {
        for stream in self.listener.incoming() {
            let Ok(stream) = stream else { continue };
            let hub = self.hub.clone();
            std::thread::spawn(move || {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
                let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
                match read_request(&stream) {
                    Some(Ok(request)) => send(&stream, &hub.answer(&request)),
                    Some(Err(response)) => send(&stream, &response),
                    None => {}
                }
            });
        }
    }

    /// Stop what the console started: agents at work, a sign-in left open,
    /// an app being made, an install.
    pub fn shutdown(&self) {
        for server in self.hub.servers() {
            server.agent.shutdown();
            server.make.shutdown();
            server.deploys.stop();
        }
        self.hub.setup.stop();
    }
}

/// The console's port unless another is asked for.
pub const PORT: u16 = 7878;

/// The console, listening: on the port asked for, or, where that is the
/// usual one and another console has it (a work directory's, while one of
/// its projects runs under `dev`), on a free one. Gives what to say of it.
pub fn bind_free(root: &Path, opts: &Options) -> Result<(Console, Option<String>), String> {
    let taken = opts.port == PORT && matches!(TcpListener::bind((opts.host.as_str(), PORT)), Err(e) if e.kind() == std::io::ErrorKind::AddrInUse);
    if !taken {
        return bind(root, opts).map(|c| (c, None));
    }
    let free = Options { host: opts.host.clone(), port: 0, open: opts.open, app: opts.app.clone(), migrate: opts.migrate, allows: opts.allows.clone(), workspace: opts.workspace };
    let console = bind(root, &free)?;
    let note = format!("Port {PORT} is taken (by another Highlevel console, perhaps a work directory's), so this console is at {}.", console.url);
    Ok((console, Some(note)))
}

/// The console on its own, without the app running beside it.
pub fn serve(root: &Path, opts: &Options) -> Result<(), String> {
    serve_asking(root, opts, false)
}

/// The same, and with `ask`, asked at the terminal whether to open it in the browser.
pub fn serve_asking(root: &Path, opts: &Options, ask: bool) -> Result<(), String> {
    // `dev`, in a work directory, names the console's port --console-port, as it does for a project.
    let flag = if opts.workspace { "--console-port" } else { "--port" };
    let (console, note) = bind_free(root, opts).map_err(|e| format!("{e}. Pass {flag} to use another port, or {flag} 0 for any free one."))?;
    let console = Arc::new(console);
    // Whoever started the console may stop reading what it prints; it serves on regardless.
    {
        use std::io::Write;
        let mut out = std::io::stdout();
        if let Mode::Workspace { root, .. } = &console.hub.mode {
            let shown = root.canonicalize().unwrap_or_else(|_| root.clone());
            let _ = writeln!(out, "Highlevel {}\n\nYour projects are kept in {}.", env!("CARGO_PKG_VERSION"), shown.display());
        }
        if let Some(note) = note {
            let _ = writeln!(out, "{note}");
        }
        let _ = writeln!(out, "Highlevel console: {}\nPress Ctrl-C to stop.", console.url);
        let _ = out.flush();
    }
    {
        let console = console.clone();
        let _ = ctrlc::set_handler(move || {
            console.shutdown();
            std::process::exit(130);
        });
    }
    if ask {
        let serving = console.clone();
        let server = std::thread::spawn(move || serving.run());
        let stdin = std::io::stdin();
        let mut input = stdin.lock();
        let mut out = anstream::stdout();
        let open = crate::wizard::Ask::new(&mut input, &mut out).at_terminal().yes("\nOpen it in your browser?", true).unwrap_or(false);
        if open {
            open_browser(&console.url);
        }
        let _ = server.join();
        return Ok(());
    }
    console.run();
    Ok(())
}

/// A value as .env takes it: bare when it is plain, else in double quotes.
fn env_quoted(value: &str) -> String {
    if value.chars().all(|c| c.is_ascii_alphanumeric() || "_-.:/+@=,".contains(c)) {
        value.to_string()
    } else {
        format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\"").replace('$', "\\$"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every icon a console script draws by name is one the page is sent,
    /// and lucide has it: one left out shows as an empty gap.
    #[test]
    fn the_console_ships_every_icon_it_draws() {
        for (file, script) in SCRIPTS {
            for part in script.split("Icon('").skip(1) {
                let Some((name, _)) = part.split_once('\'') else { continue };
                if !name.chars().next().is_some_and(|c| c.is_ascii_uppercase()) || script.contains(&format!("ShellIcon('{name}'")) {
                    continue;
                }
                assert!(UI_ICONS.contains(&name), "{file} draws the icon {name}, which UI_ICONS leaves out");
            }
        }
        for name in UI_ICONS {
            assert!(crate::icons::lucide_shapes(name).is_some(), "lucide has no icon {name}");
        }
    }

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
            deploys: crate::deploy::Deploys::new(Path::new(".")),
            git: Mutex::new(()),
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

    #[test]
    fn the_page_is_served_in_the_language_picked_or_else_the_browsers() {
        // The picker's cookie first, whatever the browser asks for.
        assert_eq!(language("theme=dark; highlevel-lang=ar", "fr-FR,fr;q=0.9"), "ar");
        // A cookie naming no language the console speaks is passed over.
        assert_eq!(language("highlevel-lang=xx", "es-MX,es;q=0.8"), "es");
        // The browser's languages by weight, then order; regions are dropped.
        assert_eq!(language("", "de-DE,de;q=0.9,pt-BR;q=0.8,en;q=0.7"), "pt");
        assert_eq!(language("", "en;q=0.5, ru;q=0.9"), "ru");
        assert_eq!(language("", "id_ID"), "id");
        assert_eq!(language("", "zh-CN,zh;q=0.9"), "zh");
        // Traditional Chinese is not served as simplified: the next language is.
        assert_eq!(language("", "zh-TW,zh-Hant;q=0.9,ja;q=0.8,en;q=0.5"), "en");
        assert_eq!(language("", "zh-Hant-HK,hi;q=0.6"), "hi");
        // Nothing usable, a refused language, or none at all: English.
        assert_eq!(language("", "ja,ko;q=0.9"), "en");
        assert_eq!(language("", "fr;q=0,*"), "en");
        assert_eq!(language("", ""), "en");
    }

    #[test]
    fn the_page_names_its_language_and_loads_its_words_first() {
        let arabic = page("secret", "ar");
        assert!(arabic.contains(r#"<html lang="ar" dir="rtl">"#));
        let words = arabic.find(r#"<script src="/i18n/ar.js">"#).unwrap();
        assert!(arabic.find(r#"<script src="/i18n.js">"#).unwrap() < words);
        assert!(words < arabic.find(r#"<script src="/console.js">"#).unwrap());
        assert!(page("secret", "fr").contains(r#"<html lang="fr" dir="ltr">"#));
        assert!(page("secret", "en").contains("Reading the app…"));
        for lang in LANGUAGES {
            let script = asset(&format!("/i18n/{lang}.js")).unwrap();
            assert!(String::from_utf8_lossy(&script.body).starts_with("I18N.use({"));
        }
        assert!(asset("/i18n/xx.js").is_none());
        assert!(asset("/i18n/../console.js").is_none());
    }

    fn request(method: &str, path: &str, host: &str, token: &str) -> Request {
        Request { method: method.into(), path: path.into(), query: String::new(), host: host.into(), token: token.into(), lang: "en", body: Vec::new() }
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
    fn a_modules_setting_is_written_to_env_and_never_read_back() {
        let mut s = server();
        let root = std::env::temp_dir().join(format!("highlevel-console-env-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        s.root = root.clone();
        let set = |name: &str, value: &str| {
            let mut r = request("POST", "/api/env", "localhost:7878", "secret");
            r.body = serde_json::to_vec(&json!({ "name": name, "value": value })).unwrap();
            answered(s.answer(&r)).1
        };
        // With no .env yet, none is made: it is made from .env.example, with the app's key.
        let none = set("STRIPE_SECRET", "sk_test_1");
        assert_eq!(none["ok"], false);
        assert!(none["text"].as_str().unwrap().contains("cp .env.example .env"), "{none}");
        std::fs::write(root.join(".env"), "APP_NAME=Shop\nSTRIPE_SECRET=\n# STRIPE_SECRET=old\n").unwrap();
        // A name no module reads is not the console's to write.
        let other = set("APP_KEY", "base64:x");
        assert_eq!(other["ok"], false);
        assert!(other["text"].as_str().unwrap().contains("not a setting a module reads"), "{other}");
        assert_eq!(set("STRIPE_SECRET", "two\nlines")["ok"], false);
        // The line that sets it is given the value; one that is not there is added.
        let saved = set("STRIPE_SECRET", "sk_test_51Mx");
        assert_eq!(saved["ok"], true, "{saved}");
        assert!(!saved.to_string().contains("sk_test_51Mx"), "the value is not said back: {saved}");
        assert_eq!(set("SLACK_WEBHOOK_URL", "https://hooks.slack.com/services/T0/B0/x")["ok"], true);
        assert_eq!(set("TWILIO_FROM", "My \"Shop\" $1")["ok"], true);
        assert_eq!(
            std::fs::read_to_string(root.join(".env")).unwrap(),
            "APP_NAME=Shop\nSTRIPE_SECRET=sk_test_51Mx\n# STRIPE_SECRET=old\nSLACK_WEBHOOK_URL=https://hooks.slack.com/services/T0/B0/x\nTWILIO_FROM=\"My \\\"Shop\\\" \\$1\"\n"
        );
        // A .env that git keeps is not written to.
        let git = |args: &[&str]| std::process::Command::new("git").args(args).current_dir(&root).output().map(|o| o.status.success()).unwrap_or(false);
        if git(&["init", "-q"]) && git(&["add", ".env"]) {
            let kept = set("STRIPE_SECRET", "sk_test_2");
            assert_eq!(kept["ok"], false);
            assert!(kept["text"].as_str().unwrap().contains("committed to git"), "{kept}");
        }
        let _ = std::fs::remove_dir_all(root);
    }

    fn hub(root: &Path) -> Hub {
        let hosts = vec!["127.0.0.1:7878".to_string(), "localhost:7878".to_string()];
        Hub { token: "secret".into(), hosts, setup: crate::setup::Setup::new(), mode: Mode::Workspace { root: root.to_path_buf(), projects: Mutex::new(Default::default()) } }
    }

    fn answered(response: Response) -> (u16, Value) {
        (response.status, serde_json::from_slice(&response.body).unwrap_or(Value::Null))
    }

    #[test]
    fn a_work_directory_lists_its_projects_and_opens_each_on_its_own() {
        let root = std::env::temp_dir().join(format!("highlevel-console-hub-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (folder, app) in [
            ("shop", r#"{"name": "Shop", "targets": ["go"], "connections": {"default": "pgsql"}}"#),
            ("blog", r#"{"name": "Blog"}"#),
        ] {
            std::fs::create_dir_all(root.join(folder).join(DIR).join("models")).unwrap();
            std::fs::write(root.join(folder).join(DIR).join("app.json"), app).unwrap();
        }
        std::fs::write(root.join("shop").join(DIR).join("models/Order.json"), r#"{"kind": "model", "name": "Order"}"#).unwrap();
        std::fs::write(root.join("shop").join(DIR).join("ui.json"), r#"{"kind": "ui"}"#).unwrap();
        // A folder without entries, and a hidden one, are not projects.
        std::fs::create_dir_all(root.join("notes")).unwrap();
        std::fs::create_dir_all(root.join(".trash").join(DIR)).unwrap();
        std::fs::write(root.join(".trash").join(DIR).join("app.json"), "{}").unwrap();
        let h = hub(&root);
        let (status, listed) = answered(h.answer(&request("GET", "/api/hub", "localhost:7878", "secret")));
        assert_eq!((status, listed["mode"].clone()), (200, json!("workspace")));
        let mut folders: Vec<&str> = listed["projects"].as_array().unwrap().iter().filter_map(|p| p["folder"].as_str()).collect();
        folders.sort();
        assert_eq!(folders, ["blog", "shop"]);
        let shop = listed["projects"].as_array().unwrap().iter().find(|p| p["folder"] == "shop").unwrap();
        assert_eq!((shop["name"].clone(), shop["lang"].clone(), shop["database"].clone()), (json!("Shop"), json!("go"), json!("pgsql")));
        assert_eq!((shop["made"].clone(), shop["pages"].clone(), shop["kinds"]["model"].clone()), (json!(false), json!(true), json!(1)));
        let blog = listed["projects"].as_array().unwrap().iter().find(|p| p["folder"] == "blog").unwrap();
        assert_eq!((blog["lang"].clone(), blog["database"].clone(), blog["pages"].clone()), (json!("php"), json!("sqlite"), json!(false)));
        // The work directory's own page and its API ask what a project's do.
        assert_eq!(h.answer(&request("GET", "/", "localhost:7878", "")).status, 200);
        assert_eq!(h.answer(&request("GET", "/api/hub", "localhost:7878", "")).status, 403);
        assert_eq!(h.answer(&request("GET", "/api/hub", "evil.example:7878", "secret")).status, 403);
        assert_eq!(h.answer(&request("GET", "/p/shop/api/state", "localhost:7878", "")).status, 403);
        assert_eq!(h.answer(&request("GET", "/p/shop/api/state", "evil.example:7878", "secret")).status, 403);
        // A project is reached by its folder, and only a project.
        let (status, state) = answered(h.answer(&request("GET", "/p/shop/api/state", "localhost:7878", "secret")));
        assert_eq!((status, state["project"].clone()), (200, json!(true)));
        for folder in ["notes", "nothing", ".trash", "..", "shop%2F..", ""] {
            assert_eq!(h.answer(&request("GET", &format!("/p/{folder}/api/state"), "localhost:7878", "secret")).status, 404, "{folder}");
        }
        // Each is its own: a project's API is not the work directory's.
        assert_eq!(h.answer(&request("GET", "/api/state", "localhost:7878", "secret")).status, 404);
        assert!(h.servers().iter().all(|s| s.root.ends_with("shop")));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_new_project_is_refused_in_words_before_anything_is_made() {
        let root = std::env::temp_dir().join(format!("highlevel-console-new-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("taken")).unwrap();
        std::fs::write(root.join("taken/README.md"), "mine").unwrap();
        let h = hub(&root);
        let create = |body: Value| {
            let mut r = request("POST", "/api/projects", "localhost:7878", "secret");
            r.body = body.to_string().into_bytes();
            answered(h.answer(&r)).1
        };
        let said = |body: Value| create(body)["text"].as_str().unwrap_or("").to_string();
        assert!(said(json!({ "name": "9lives" })).contains("is not a name a project can have"));
        assert!(said(json!({ "name": "" })).contains("is not a name a project can have"));
        assert!(said(json!({ "name": "shop", "lang": "ruby" })).contains("`ruby` is not a language"));
        assert!(said(json!({ "name": "shop", "database": "oracle" })).contains("`oracle` is not a database"));
        assert!(said(json!({ "name": "shop", "admin": "not-an-email" })).contains("is not an email address"));
        assert!(said(json!({ "name": "taken" })).contains("There is a folder named taken here already"));
        assert_eq!(create(json!({ "name": "shop", "lang": "ruby" }))["ok"], false);
        // Nothing was made for any of them, and the folder that was there is as it was.
        let mut left: Vec<String> = std::fs::read_dir(&root).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        left.sort();
        assert_eq!(left, ["taken"]);
        assert_eq!(std::fs::read_to_string(root.join("taken/README.md")).unwrap(), "mine");
        // A project's console makes no projects.
        let one = Hub { token: "secret".into(), hosts: vec!["localhost:7878".into()], setup: crate::setup::Setup::new(), mode: Mode::Project(Arc::new(server())) };
        let mut r = request("POST", "/api/projects", "localhost:7878", "secret");
        r.body = br#"{"name": "shop"}"#.to_vec();
        assert!(answered(one.answer(&r)).1["text"].as_str().unwrap().contains("new projects are made in a work directory"));
        assert_eq!(answered(one.answer(&request("GET", "/api/hub", "localhost:7878", "secret"))).1["mode"], "project");
        let _ = std::fs::remove_dir_all(&root);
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
