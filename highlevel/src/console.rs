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
    agent: Arc<Agent>,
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
/// entries, the native bodies, or the state after an apply elsewhere.
fn revision(root: &Path) -> String {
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
    seen.sort();
    hash(&seen.join("\n"))[..16].to_string()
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
        out.insert("ui".into(), ui.get("ui").cloned().unwrap_or(Value::Null));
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
        let ran = if name == "init" {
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
                let mut answer = json!({ "ok": ran.ok, "data": data, "text": said });
                if name == "apply" && ran.ok && self.migrate {
                    answer["migrated"] = self.migrated();
                }
                Response::json(200, &answer)
            }
            Err(message) => Response::json(200, &json!({ "ok": false, "data": null, "text": message })),
        }
    }

    /// Bring the running app's database up to date with what was just applied.
    fn migrated(&self) -> Value {
        let ran = std::process::Command::new("php")
            .args(["artisan", "migrate", "--force"])
            .current_dir(&self.root)
            .stdin(std::process::Stdio::null())
            .output();
        match ran {
            Ok(out) => json!({ "ok": out.status.success(), "text": format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)).trim() }),
            Err(e) => json!({ "ok": false, "text": format!("cannot start php: {e}") }),
        }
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

    /// lucide-react's icons, as the app has it installed: every name, or the
    /// lines of those asked for (`?names=ShoppingBag,Sparkles`).
    fn lucide(&self, query: &str) -> Response {
        let asked: Vec<String> = query
            .split('&')
            .filter_map(|pair| pair.strip_prefix("names="))
            .flat_map(|names| names.split(',').map(|n| n.trim().to_string()).collect::<Vec<_>>())
            .filter(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric()))
            .take(200)
            .collect();
        if asked.is_empty() {
            return Response::json(200, &json!({ "names": crate::brand::lucide_names(&self.root) }));
        }
        let names: Vec<&str> = asked.iter().map(String::as_str).collect();
        Response::json(200, &json!({ "icons": crate::brand::lucide_icons(&self.root, &names) }))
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
                Response::json(200, &json!({ "rev": rev, "project": self.has_project() }))
            }
            ("GET", "/api/lucide") => self.lucide(&request.query),
            ("GET", path) if path.starts_with("/api/brand/") => self.brand_image(&path["/api/brand/".len()..]),
            ("POST", "/api/write") => self.write(&request.body),
            ("POST", path) if path.starts_with("/api/tool/") => self.tool(&path["/api/tool/".len()..], &request.body),
            (_, path) if path == "/api/agent" || path.starts_with("/api/agent/") => self.agent(request),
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
        agent: Agent::new(root),
    });
    let url = format!("http://{shown}:{port}/");
    if opts.open {
        open_browser(&url);
    }
    Ok(Console { listener, server, url })
}

impl Console {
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
            agent: Agent::new(Path::new(".")),
        }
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
