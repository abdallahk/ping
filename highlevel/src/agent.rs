//! The console's agent: a coding agent that works on the app through
//! Highlevel's own operations.
//!
//! Highlevel does not talk to a model itself and holds no key or sign-in. It
//! runs a coding agent installed on this computer, without its screen, and
//! gives it Highlevel's MCP server as its tools: Claude Code, OpenCode or
//! Grok Build, which the person chooses. Each is signed in the way its owner
//! signed it in, and signing in is the agent's own, started from the console
//! where it can be.

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard};

/// Names another program to run as Claude Code: a full path, or a stand-in under test.
pub const PROGRAM: &str = "HIGHLEVEL_CLAUDE";

/// The coding agents the console can run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Harness {
    Claude,
    OpenCode,
    Grok,
}

impl Harness {
    pub fn key(self) -> &'static str {
        match self {
            Harness::Claude => "claude",
            Harness::OpenCode => "opencode",
            Harness::Grok => "grok",
        }
    }

    /// The agent a key names; the default, Claude Code, for none.
    pub fn from_key(key: &str) -> Result<Harness, String> {
        match key {
            "" | "claude" => Ok(Harness::Claude),
            "opencode" => Ok(Harness::OpenCode),
            "grok" => Ok(Harness::Grok),
            "cursor" => Err("Cursor's command line is now Grok Build: choose grok.".to_string()),
            other => Err(format!("`{other}` is not an agent the console runs: claude, opencode or grok.")),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Harness::Claude => "Claude Code",
            Harness::OpenCode => "OpenCode",
            Harness::Grok => "Grok Build",
        }
    }

    /// The variable that names another program to run as this agent.
    pub fn variable(self) -> &'static str {
        match self {
            Harness::Claude => PROGRAM,
            Harness::OpenCode => "HIGHLEVEL_OPENCODE",
            Harness::Grok => "HIGHLEVEL_GROK",
        }
    }

    /// The program to run: the one its variable names, or its own name.
    pub fn program(self) -> String {
        std::env::var(self.variable()).ok().filter(|p| !p.is_empty()).unwrap_or_else(|| self.key().to_string())
    }

    /// Its version, if it is installed here and answers.
    pub fn version(self) -> Option<String> {
        let mut command = Command::new(self.program());
        command.arg("--version").env("PATH", crate::setup::path());
        let out = crate::setup::finished(command, crate::setup::ASKED)?;
        let said = String::from_utf8_lossy(&out.stdout);
        out.status.success().then(|| said.lines().next().unwrap_or("").trim().to_string())
    }
}

/// What the agent is told about where it is, on top of what Claude Code tells it.
const GUIDE: &str = "You are working on an app built with Highlevel, from Highlevel's console. \
The app is described by JSON entries under highlevel/; the code around them is generated from those entries. \
Change the app only through the highlevel tools (check, status, plan, add_*, remove, rename, change_field, write, apply and the others). \
Never edit generated code. The person's own code is in the classes that are theirs (each generated model, policy, request and resource is a base under app/Highlevel/Generated that their class at the usual path extends), in custom components (resources/js/components/custom/) and in the bodies of native functions; of those, you write only the bodies, in highlevel/native/. \
Never eject a file unless the person asked for it. \
The entry reference is highlevel/skills/spec.md; read it before writing an entry with the write tool. \
After a change, run check. Run plan and tell the person what apply would do; run apply only when they asked for the change to be applied. \
Never pass allow_destructive or allow_breaking unless the person said so in this conversation. \
Answer briefly and plainly: the person sees every tool call you make beside your answer.";

/// The longest a tool's result is shown at.
const SHOWN: usize = 4000;

/// The project's own files as a run of the agent found them: everything
/// under highlevel/ but what Highlevel keeps for itself, by path.
pub type Files = std::collections::BTreeMap<String, String>;

/// The files of a project the agent may change, as they are now.
pub fn files(root: &Path) -> Files {
    fn walk(root: &Path, dir: &Path, out: &mut Files) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if path.is_dir() {
                if !matches!(name.as_str(), "state" | ".cache" | "skills") {
                    walk(root, &path, out);
                }
            } else if entry.metadata().is_ok_and(|m| m.len() <= 1024 * 1024) {
                if let (Ok(text), Ok(at)) = (std::fs::read_to_string(&path), path.strip_prefix(root)) {
                    out.insert(at.to_string_lossy().replace('\\', "/"), text);
                }
            }
        }
    }
    let mut out = Files::new();
    walk(root, &root.join(crate::project::DIR), &mut out);
    out
}

/// What a run changed: each file it added, changed or removed, as it was and as it is.
pub fn changed(before: &Files, after: &Files) -> Vec<Value> {
    let mut out = Vec::new();
    for path in before.keys().chain(after.keys().filter(|p| !before.contains_key(*p))) {
        let (was, now) = (before.get(path), after.get(path));
        if was == now {
            continue;
        }
        let status = match (was, now) {
            (None, Some(_)) => "added",
            (Some(_), None) => "removed",
            _ => "changed",
        };
        out.push(json!({ "path": path, "status": status, "before": was, "after": now }));
    }
    out
}

#[derive(Default)]
struct Inner {
    events: Vec<Value>,
    /// What the agent is writing now, before its message is whole.
    partial: String,
    /// Each run's files as they were before it, and as it left them, by run.
    runs: std::collections::BTreeMap<u64, (Files, Files)>,
    /// The conversation so far, as the agent names it, to carry on from.
    session: Option<String>,
    /// The agent the conversation is with.
    harness: Option<Harness>,
    child: Option<Child>,
    /// Counts the runs, so that the end of an old one is not taken for the end of this one.
    run: u64,
    finished: bool,
    login: Option<Child>,
    login_input: Option<ChildStdin>,
    login_text: String,
    login_ok: Option<bool>,
    /// The files attached in this conversation, kept outside the project.
    attached: crate::attach::Attachments,
}

pub struct Agent {
    root: PathBuf,
    inner: Mutex<Inner>,
}

fn program() -> String {
    std::env::var(PROGRAM).ok().filter(|p| !p.is_empty()).unwrap_or_else(|| "claude".to_string())
}

/// One line of an agent's output as the events the console shows, and the
/// conversation it names, if it names one.
fn events_for(harness: Harness, line: &str) -> (Vec<Value>, Option<String>) {
    match harness {
        Harness::Claude => events_of(line),
        Harness::OpenCode => opencode_events_of(line),
        // A conversation over ACP: see `converse`.
        Harness::Grok => (Vec::new(), None),
    }
}

/// A group of its own for what the agent starts, so that stopping it stops
/// the tools it started too.
fn grouped(command: &mut Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(not(unix))]
    let _ = command;
}

fn end(child: &mut Child) {
    #[cfg(unix)]
    if let Ok(group) = i32::try_from(child.id()) {
        // SAFETY: `kill` takes plain integers and has no memory effects here. The
        // target is the process group this program created for the child.
        unsafe {
            libc::kill(-group, libc::SIGTERM);
        }
    }
    crate::make::end_tree(child);
}

fn clip(text: &str) -> String {
    if text.len() <= SHOWN {
        return text.to_string();
    }
    let mut end = SHOWN;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n… ({} more characters)", &text[..end], text.len() - end)
}

/// The text of a tool result, which is a string or a list of blocks.
fn said(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(blocks) => blocks.iter().filter_map(|b| b.get("text").and_then(Value::as_str)).collect::<Vec<_>>().join("\n"),
        _ => String::new(),
    }
}

/// How Claude Code is signed in, in words.
fn method(auth: &Value) -> String {
    let how = auth.get("authMethod").and_then(Value::as_str).unwrap_or("");
    let provider = auth.get("apiProvider").and_then(Value::as_str).unwrap_or("firstParty");
    if provider != "firstParty" {
        return said!("through {provider}", provider = provider);
    }
    match how {
        "claude.ai" => said!("with a Claude subscription").to_string(),
        "oauth_token" => said!("with a Claude sign-in token").to_string(),
        "api_key" | "apiKey" | "console" => said!("with an API key").to_string(),
        "" => String::new(),
        other => said!("with {method}", method = other.replace('_', " ")),
    }
}

/// One line of Claude Code's `stream-json` output as the events the console shows.
/// The second value is the session the line names, if it names one.
pub fn events_of(line: &str) -> (Vec<Value>, Option<String>) {
    let Ok(message) = serde_json::from_str::<Value>(line) else { return (Vec::new(), None) };
    let session = message.get("session_id").and_then(Value::as_str).map(str::to_string);
    let blocks = || message.pointer("/message/content").and_then(Value::as_array).cloned().unwrap_or_default();
    let mut out = Vec::new();
    match message.get("type").and_then(Value::as_str) {
        Some("system") if message.get("subtype").and_then(Value::as_str) == Some("init") => {
            let tools = message.get("tools").and_then(Value::as_array).map(|t| t.iter().filter(|n| n.as_str().is_some_and(|n| n.starts_with("mcp__highlevel__"))).count());
            let server = message
                .get("mcp_servers")
                .and_then(Value::as_array)
                .and_then(|s| s.iter().find(|s| s.get("name").and_then(Value::as_str) == Some("highlevel")))
                .and_then(|s| s.get("status").and_then(Value::as_str))
                .unwrap_or("unknown");
            out.push(json!({ "kind": "start", "model": message.get("model"), "tools": tools.unwrap_or(0), "server": server }));
        }
        Some("stream_event") => {
            let event = message.get("event").unwrap_or(&Value::Null);
            if event.get("type").and_then(Value::as_str) == Some("content_block_delta") && event.pointer("/delta/type").and_then(Value::as_str) == Some("text_delta") {
                if let Some(text) = event.pointer("/delta/text").and_then(Value::as_str) {
                    out.push(json!({ "kind": "delta", "text": text }));
                }
            }
        }
        Some("assistant") => {
            for block in blocks() {
                match block.get("type").and_then(Value::as_str) {
                    Some("text") => {
                        let text = block.get("text").and_then(Value::as_str).unwrap_or("");
                        if !text.trim().is_empty() {
                            out.push(json!({ "kind": "text", "text": text }));
                        }
                    }
                    Some("tool_use") => {
                        let name = block.get("name").and_then(Value::as_str).unwrap_or("");
                        out.push(json!({
                            "kind": "tool",
                            "id": block.get("id"),
                            "name": name.strip_prefix("mcp__highlevel__").unwrap_or(name),
                            "ours": name.starts_with("mcp__highlevel__"),
                            "input": block.get("input"),
                        }));
                    }
                    _ => {}
                }
            }
        }
        Some("user") => {
            for block in blocks() {
                if block.get("type").and_then(Value::as_str) == Some("tool_result") {
                    out.push(json!({
                        "kind": "result",
                        "id": block.get("tool_use_id"),
                        "ok": block.get("is_error").and_then(Value::as_bool) != Some(true),
                        "text": clip(&said(block.get("content").unwrap_or(&Value::Null))),
                    }));
                }
            }
        }
        Some("result") => {
            let failed = message.get("is_error").and_then(Value::as_bool) == Some(true);
            out.push(json!({
                "kind": "done",
                "ok": !failed,
                "text": if failed { message.get("result").and_then(Value::as_str).unwrap_or("The agent stopped with an error.") } else { "" },
                "cost": message.get("total_cost_usd"),
                "turns": message.get("num_turns"),
                "ms": message.get("duration_ms"),
            }));
        }
        _ => {}
    }
    (out, session)
}

/// One line of `opencode run --format json` as the events the console shows.
/// Each line names its session. A tool's call and its result come as one
/// line, once the call is done; a step's cost comes as `cost`, for the run's
/// end to add up. OpenCode prints no line of its own when the run ends.
pub fn opencode_events_of(line: &str) -> (Vec<Value>, Option<String>) {
    let Ok(message) = serde_json::from_str::<Value>(line) else { return (Vec::new(), None) };
    let session = message.get("sessionID").and_then(Value::as_str).map(str::to_string);
    let part = message.get("part").unwrap_or(&Value::Null);
    let mut out = Vec::new();
    match message.get("type").and_then(Value::as_str) {
        Some("text") => {
            let text = part.get("text").and_then(Value::as_str).unwrap_or("");
            if !text.trim().is_empty() {
                out.push(json!({ "kind": "text", "text": text }));
            }
        }
        Some("tool_use") => {
            let name = part.get("tool").and_then(Value::as_str).unwrap_or("");
            let id = part.get("id").or_else(|| part.get("partID")).cloned().unwrap_or(Value::Null);
            let state = part.get("state").unwrap_or(&Value::Null);
            let ok = state.get("status").and_then(Value::as_str) == Some("completed");
            let said = if ok { state.get("output") } else { state.get("error") };
            let text = match said {
                Some(Value::String(text)) => text.clone(),
                Some(other) if !other.is_null() => other.to_string(),
                _ => String::new(),
            };
            // Highlevel's tools by their own names; OpenCode's as Claude Code names its own.
            let named = match name.strip_prefix("highlevel_") {
                Some(ours) => ours.to_string(),
                None => name.chars().take(1).flat_map(char::to_uppercase).chain(name.chars().skip(1)).collect(),
            };
            out.push(json!({
                "kind": "tool",
                "id": id,
                "name": named,
                "ours": name.starts_with("highlevel_"),
                "input": state.get("input"),
            }));
            out.push(json!({ "kind": "result", "id": id, "ok": ok, "text": clip(&text) }));
        }
        Some("step_finish") => out.push(json!({ "kind": "cost", "cost": part.get("cost").and_then(Value::as_f64).unwrap_or(0.0) })),
        Some("error") => {
            let text = message.pointer("/error/message").and_then(Value::as_str).unwrap_or("OpenCode stopped with an error.");
            out.push(json!({ "kind": "done", "ok": false, "text": clip(text) }));
        }
        _ => {}
    }
    (out, session)
}

/// How OpenCode is signed in: the providers `opencode auth list` names.
fn opencode_signed_in(listed: &Value) -> Option<String> {
    let names: Vec<&str> = listed.as_array()?.iter().filter_map(|i| i.get("name").or_else(|| i.get("id")).and_then(Value::as_str)).collect();
    (!names.is_empty()).then(|| said!("to {providers}", providers = names.join(", ")))
}

/// What OpenCode is told for the console's runs, and for no other: Highlevel's
/// tools, and Claude Code's limits in OpenCode's words. No shell and no web;
/// it edits only the bodies of native functions, under highlevel/native/.
/// The last rule that matches wins, and `*` matches across folders.
fn opencode_config(exe: &Path, root: &Path) -> Value {
    let rule = |action: &str, resource: &str, effect: &str| json!({ "action": action, "resource": resource, "effect": effect });
    json!({
        "mcp": { "servers": { "highlevel": { "type": "local", "command": [exe, "-C", root, "mcp", "--no-deploy"] } } },
        "permissions": [
            rule("*", "*", "allow"),
            rule("shell", "*", "deny"),
            rule("webfetch", "*", "deny"),
            rule("websearch", "*", "deny"),
            rule("edit", "*", "deny"),
            rule("edit", "*highlevel/native/*", "allow"),
        ],
    })
}

/// Whether Claude Code is installed, and how it is signed in.
fn claude_status() -> Value {
    let program = program();
    let Some(version) = Harness::Claude.version() else { return json!({ "installed": false, "program": program }) };
    let mut asked = Command::new(&program);
    asked.args(["auth", "status", "--json"]).env("PATH", crate::setup::path());
    let auth = crate::setup::finished(asked, crate::setup::ASKED).and_then(|o| serde_json::from_slice::<Value>(&o.stdout).ok()).unwrap_or(Value::Null);
    json!({
        "installed": true,
        "program": program,
        "version": version,
        "signed_in": auth.get("loggedIn").and_then(Value::as_bool).unwrap_or(false),
        "method": method(&auth),
    })
}

/// Whether OpenCode is installed, and the providers it is signed in to.
fn opencode_status() -> Value {
    let program = Harness::OpenCode.program();
    let Some(version) = Harness::OpenCode.version() else { return json!({ "installed": false, "program": program }) };
    let listed = crate::setup::output(&program, &["auth", "list", "--format", "json"], &[]).and_then(|t| serde_json::from_str::<Value>(&t).ok()).unwrap_or(Value::Null);
    let method = opencode_signed_in(&listed);
    json!({ "installed": true, "program": program, "version": version, "signed_in": method.is_some(), "method": method.unwrap_or_default() })
}

/// Grok Build's own folder: its settings and its sign-in.
fn grok_home() -> Option<PathBuf> {
    if let Some(home) = std::env::var_os("GROK_HOME").filter(|h| !h.is_empty()) {
        return Some(PathBuf::from(home));
    }
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).filter(|h| !h.is_empty()).map(|h| PathBuf::from(h).join(".grok"))
}

/// Whether Grok Build is installed, and how it is signed in: with what
/// `grok login` kept, or with an xAI API key. Whether a key is set, never the key.
fn grok_status() -> Value {
    let program = Harness::Grok.program();
    let Some(version) = Harness::Grok.version() else { return json!({ "installed": false, "program": program }) };
    let login = grok_home().is_some_and(|home| home.join("auth.json").is_file());
    let key = std::env::var_os("XAI_API_KEY").is_some_and(|k| !k.is_empty());
    let method = if login { said!("with its own sign-in") } else if key { said!("with XAI_API_KEY") } else { "" };
    json!({ "installed": true, "program": program, "version": version, "signed_in": login || key, "method": method })
}

/// The longest the agent's last words may follow the end of its turn.
const TRAILING: std::time::Duration = std::time::Duration::from_millis(300);

/// One run of a conversation with Grok Build over ACP: sign in, open the
/// session or take up the last one, ask, and answer each permission request
/// as the run goes. Each line's events go to `take`, with the session once
/// it is open; `take` says false once the run is no longer the console's.
fn converse(out: impl Read + Send + 'static, mut input: ChildStdin, asked: &str, resume: Option<String>, exe: &Path, root: &Path, attached: Option<&Path>, mut take: impl FnMut(Vec<Value>, Option<String>) -> bool) {
    use crate::acp;
    // The lines as they come, so that the end of a turn can wait a moment for its last words.
    let (lines, read) = std::sync::mpsc::channel::<String>();
    std::thread::spawn(move || {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if lines.send(line).is_err() {
                return;
            }
        }
    });
    let mut send = |line: String| {
        let _ = input.write_all(line.as_bytes()).and_then(|_| input.write_all(b"\n")).and_then(|_| input.flush());
    };
    let started = std::time::Instant::now();
    let servers = acp::servers(exe, root);
    let (initialize, authenticate, take_up, load, open, ask) = (1, 2, 3, 4, 5, 6);
    send(acp::request(initialize, "initialize", acp::initialize()));
    let mut turn = acp::Turn::default();
    let mut session: Option<String> = None;
    let mut can_load = false;
    // While a session is loaded, its past comes again as updates: the console has it already.
    let mut replaying = false;
    let mut done: Option<Value> = None;
    let mut until: Option<std::time::Instant> = None;
    loop {
        let line = match until {
            None => read.recv().ok(),
            Some(at) => read.recv_timeout(at.saturating_duration_since(std::time::Instant::now())).ok(),
        };
        let Some(line) = line else { break };
        let Ok(message) = serde_json::from_str::<Value>(&line) else { continue };
        let method = message.get("method").and_then(Value::as_str);
        let id = message.get("id").cloned();
        let mut events = Vec::new();
        match (method, id) {
            (Some("session/update"), _) => {
                if !replaying {
                    events = turn.update(message.pointer("/params/update").unwrap_or(&Value::Null), clip);
                }
            }
            (Some("session/request_permission"), Some(id)) => {
                let params = message.get("params").unwrap_or(&Value::Null);
                let (answer, refused) = acp::decide(params, root, attached);
                if let Some(why) = refused {
                    turn.refuse(params.get("toolCall").unwrap_or(&Value::Null), why);
                }
                send(acp::response(&id, answer));
            }
            (Some(_), Some(id)) => send(acp::refusal(&id, "Highlevel's console does not offer this.")),
            (Some(_), None) => {}
            (None, Some(id)) => {
                let failed = message.pointer("/error/message").and_then(Value::as_str).map(str::to_string);
                let result = message.get("result").cloned().unwrap_or(Value::Null);
                let open_session = |send: &mut dyn FnMut(String)| match &resume {
                    Some(id) => send(acp::request(take_up, "session/resume", acp::session(root, &servers, Some(id), None))),
                    None => send(acp::request(open, "session/new", acp::session(root, &servers, None, Some(GUIDE)))),
                };
                match id.as_u64() {
                    Some(n) if n == initialize => match failed {
                        Some(why) => done = Some(json!({ "kind": "done", "ok": false, "text": format!("Grok Build did not start: {why}") })),
                        None => {
                            can_load = result.pointer("/agentCapabilities/loadSession").and_then(Value::as_bool) == Some(true);
                            let key = std::env::var_os("XAI_API_KEY").is_some_and(|k| !k.is_empty());
                            match acp::sign_in(&result, key) {
                                Ok(Some(way)) => send(acp::request(authenticate, "authenticate", json!({ "methodId": way, "_meta": { "headless": true } }))),
                                Ok(None) => open_session(&mut send),
                                Err(why) => done = Some(json!({ "kind": "done", "ok": false, "text": why })),
                            }
                        }
                    },
                    Some(n) if n == authenticate => match failed {
                        Some(why) => done = Some(json!({ "kind": "done", "ok": false, "text": format!("Grok Build did not sign in: {why}. Run `grok login` in a terminal, or start Highlevel with XAI_API_KEY set.") })),
                        None => open_session(&mut send),
                    },
                    // A session taken up where it was left; else loaded, its past
                    // passed over; else a new one, the conversation starting afresh.
                    Some(n) if n == take_up => match (failed, &resume) {
                        (None, Some(id)) => {
                            session = Some(id.clone());
                            send(acp::request(ask, "session/prompt", acp::prompt(id, asked)));
                        }
                        (_, Some(id)) if can_load => {
                            replaying = true;
                            send(acp::request(load, "session/load", acp::session(root, &servers, Some(id), None)));
                        }
                        _ => send(acp::request(open, "session/new", acp::session(root, &servers, None, Some(GUIDE)))),
                    },
                    Some(n) if n == load => {
                        replaying = false;
                        match (failed, &resume) {
                            (None, Some(id)) => {
                                session = Some(id.clone());
                                send(acp::request(ask, "session/prompt", acp::prompt(id, asked)));
                            }
                            _ => send(acp::request(open, "session/new", acp::session(root, &servers, None, Some(GUIDE)))),
                        }
                    }
                    Some(n) if n == open => match (failed, result.get("sessionId").and_then(Value::as_str)) {
                        (None, Some(id)) => {
                            session = Some(id.to_string());
                            send(acp::request(ask, "session/prompt", acp::prompt(id, asked)));
                        }
                        (failed, _) => done = Some(json!({ "kind": "done", "ok": false, "text": format!("Grok Build did not open a session: {}", failed.unwrap_or_else(|| "it gave no session".to_string())) })),
                    },
                    Some(n) if n == ask => {
                        let ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                        done = Some(match failed {
                            Some(why) => json!({ "kind": "done", "ok": false, "text": clip(&why) }),
                            None => acp::ended(&result, turn.tools, ms),
                        });
                        // Its last words may come just after: wait a moment for them.
                        until = Some(std::time::Instant::now() + TRAILING);
                    }
                    _ => {}
                }
                if done.is_some() && until.is_none() {
                    break;
                }
            }
            (None, None) => {}
        }
        if !take(events, session.clone()) {
            return;
        }
    }
    let mut events = turn.flush();
    events.extend(done);
    take(events, session);
}

impl Agent {
    pub fn new(root: &Path) -> Arc<Agent> {
        Arc::new(Agent { root: root.to_path_buf(), inner: Mutex::new(Inner::default()) })
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Which agents can be connected, and whether each is installed and signed in.
    pub fn status(&self) -> Value {
        let claude = std::thread::spawn(claude_status);
        let opencode = std::thread::spawn(opencode_status);
        let grok = std::thread::spawn(grok_status);
        let claude = claude.join().unwrap_or_else(|_| json!({ "installed": false }));
        let opencode = opencode.join().unwrap_or_else(|_| json!({ "installed": false }));
        let grok = grok.join().unwrap_or_else(|_| json!({ "installed": false }));
        let inner = self.inner();
        json!({
            "agents": { "claude": claude, "opencode": opencode, "grok": grok },
            "claude": claude,
            // Whether a key is set, never the key.
            "api_key": std::env::var_os("ANTHROPIC_API_KEY").is_some_and(|k| !k.is_empty()),
            "running": inner.child.is_some(),
            "conversation": inner.session.is_some() || !inner.events.is_empty(),
            "harness": inner.harness.map(Harness::key),
            "attach": crate::attach::rules(),
        })
    }

    /// Whether the agent is at work.
    pub fn running(&self) -> bool {
        self.inner().child.is_some()
    }

    /// The events from `after` on, and what is running.
    pub fn events(&self, after: usize) -> Value {
        let inner = self.inner();
        let from = after.min(inner.events.len());
        json!({
            "events": inner.events[from..],
            "next": inner.events.len(),
            "running": inner.child.is_some(),
            "partial": inner.partial,
            "login": {
                "running": inner.login.is_some(),
                "text": inner.login_text,
                "ok": inner.login_ok,
            },
        })
    }

    /// The files a run found and left, to show what it changed and to take it back.
    pub fn run_files(&self, run: u64) -> Option<(Files, Files)> {
        self.inner().runs.get(&run).cloned()
    }

    /// Say that a run's changes were taken back.
    pub fn undone(&self, run: u64) {
        let mut inner = self.inner();
        inner.runs.remove(&run);
        inner.events.push(json!({ "kind": "undone", "run": run }));
    }

    /// Give the agent something to do. Its answer arrives as events.
    /// `context` is what the person is looking at in the console: the agent
    /// is told it, and the conversation shows it beside what was asked. A
    /// conversation is with one agent: asking another starts the next anew.
    pub fn send(self: &Arc<Self>, prompt: &str, context: &str, harness: Harness, attachments: &[u64]) -> Result<(), String> {
        let prompt = prompt.trim();
        let context = context.trim();
        if prompt.is_empty() {
            return Err("Say what the agent should do.".to_string());
        }
        let mut inner = self.inner();
        if inner.child.is_some() {
            return Err("The agent is still working. Stop it, or wait for it to finish.".to_string());
        }
        if inner.harness.is_some_and(|h| h != harness) {
            inner.session = None;
            inner.events.push(json!({ "kind": "switched", "name": harness.name() }));
        }
        inner.harness = Some(harness);
        // The files as they are before the agent starts, to say what it changed.
        let before = files(&self.root);
        let exe = std::env::current_exe().map_err(|e| format!("cannot find highlevel itself: {e}"))?;
        let root = self.root.canonicalize().unwrap_or_else(|_| self.root.clone());
        let mut asked = if context.is_empty() { prompt.to_string() } else { format!("{prompt}\n\n(In Highlevel's console, the person is looking at {context}.)") };
        let attached = inner.attached.named(attachments)?;
        if !attached.is_empty() {
            asked.push_str("\n\nAttached to this message, to read with your Read tool:");
            for file in &attached {
                asked.push_str(&format!("\n- {} ({}, {})", file.path.display(), file.kind, crate::attach::size_words(file.size)));
            }
        }
        let attached: Vec<Value> = attached.iter().map(|file| file.summary()).collect();
        let kept_in = inner.attached.kept_in().map(Path::to_path_buf);
        let program = harness.program();
        let mut command = Command::new(&program);
        command.current_dir(&self.root).env("PATH", crate::setup::path());
        let asked = match harness {
            Harness::Claude => {
                let servers = json!({ "mcpServers": { "highlevel": { "command": exe, "args": ["-C", root, "mcp", "--no-deploy"] } } });
                command
                    .args(["-p", "--output-format", "stream-json", "--verbose", "--include-partial-messages"])
                    // Highlevel's tools and no other server's.
                    .args(["--strict-mcp-config", "--mcp-config", &servers.to_string()])
                    // Of Claude Code's own tools: reading, and writing files. No shell.
                    .args(["--tools", "Read,Glob,Grep,Edit,Write"])
                    // Nobody is at a terminal to be asked: what is not allowed here is refused.
                    .args(["--permission-mode", "dontAsk"])
                    .args(["--append-system-prompt", GUIDE]);
                let mut allowed = vec!["mcp__highlevel".to_string(), "Edit(highlevel/native/**)".to_string(), "Write(highlevel/native/**)".to_string()];
                // The attached files' folder: read, and nothing more.
                if let Some(folder) = &kept_in {
                    command.arg("--add-dir").arg(folder);
                    if cfg!(unix) {
                        allowed.push(format!("Read(/{}/**)", folder.display()));
                    }
                }
                command.arg("--allowedTools").args(allowed);
                if let Some(session) = &inner.session {
                    command.args(["--resume", session]);
                }
                asked
            }
            Harness::OpenCode => {
                // A server of the run's own, which reads the run's settings: a
                // shared one, started before, would not.
                command.args(["run", "--format", "json", "--standalone"]).env("OPENCODE_CONFIG_CONTENT", opencode_config(&exe, &root).to_string());
                match &inner.session {
                    Some(session) => {
                        command.args(["--session", session]);
                        asked
                    }
                    // OpenCode takes no brief of its own: the conversation starts with it.
                    None => format!("{GUIDE}\n\n{asked}"),
                }
            }
            Harness::Grok => {
                // A conversation over ACP, with no leader process shared with
                // a terminal's Grok, and none of what Grok would add on its own:
                // another tool's servers, web requests, helpers, or memories.
                command
                    .args(["agent", "--no-leader", "stdio"])
                    .env("GROK_DISABLE_AUTOUPDATER", "1")
                    .env("GROK_CLAUDE_MCPS_ENABLED", "0")
                    .env("GROK_CURSOR_MCPS_ENABLED", "0")
                    .env("GROK_WEB_FETCH", "0")
                    .env("GROK_SUBAGENTS", "0")
                    .env("GROK_MEMORY", "0");
                asked
            }
        };
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        grouped(&mut command);
        let mut child = command.spawn().map_err(|e| format!("cannot start `{program}`: {e}. Is {} installed?", harness.name()))?;
        // Grok Build is asked over its input as the conversation goes; the others read the request and start.
        let input = child.stdin.take().and_then(|mut stdin| match harness {
            Harness::Grok => Some(stdin),
            _ => {
                let _ = stdin.write_all(asked.as_bytes());
                None
            }
        });
        let resume = inner.session.clone();
        let (out, err) = (child.stdout.take(), child.stderr.take());
        inner.run += 1;
        inner.finished = false;
        inner.partial.clear();
        let run = inner.run;
        inner.events.push(json!({ "kind": "user", "text": prompt, "context": if context.is_empty() { Value::Null } else { json!(context) }, "attachments": attached, "run": run }));
        inner.child = Some(child);
        drop(inner);

        let errors = Arc::new(Mutex::new(String::new()));
        if let Some(err) = err {
            let errors = errors.clone();
            std::thread::spawn(move || {
                let mut text = String::new();
                let _ = BufReader::new(err).read_to_string(&mut text);
                *errors.lock().unwrap_or_else(|e| e.into_inner()) = text;
            });
        }
        let agent = self.clone();
        let started = std::time::Instant::now();
        std::thread::spawn(move || {
            // What OpenCode's steps cost, and how many there were: it says each, and no total.
            let (mut cost, mut steps) = (0.0, 0u64);
            // A line's events, into the conversation; false once the run is no longer the console's.
            let mut take = |events: Vec<Value>, session: Option<String>| {
                let mut inner = agent.inner();
                if inner.run != run {
                    return false;
                }
                if session.is_some() {
                    inner.session = session;
                }
                inner.finished |= events.iter().any(|e| e["kind"] == "done");
                for event in events {
                    match event["kind"].as_str() {
                        Some("delta") => inner.partial.push_str(event["text"].as_str().unwrap_or("")),
                        Some("cost") => {
                            cost += event["cost"].as_f64().unwrap_or(0.0);
                            steps += 1;
                        }
                        Some(_) => {
                            // A whole message, or a tool at work: what was being written is in it, or done.
                            inner.partial.clear();
                            inner.events.push(event);
                        }
                        None => {}
                    }
                }
                true
            };
            match (out, input) {
                (Some(out), Some(input)) => converse(out, input, &asked, resume, &exe, &root, kept_in.as_deref(), &mut take),
                (Some(out), None) => {
                    for line in BufReader::new(out).lines().map_while(Result::ok) {
                        let (events, session) = events_for(harness, &line);
                        if !take(events, session) {
                            return;
                        }
                    }
                }
                _ => {}
            }
            let mut inner = agent.inner();
            if inner.run != run {
                return;
            }
            inner.partial.clear();
            // What the run changed, to be shown and, while nothing else has changed those files, taken back.
            let after = files(&agent.root);
            let changes = changed(&before, &after);
            if !changes.is_empty() {
                inner.events.push(json!({ "kind": "changes", "run": run, "files": changes }));
                inner.runs.insert(run, (before, after));
            }
            let status = inner.child.take().and_then(|mut child| {
                // Grok Build stays for the next request: this run's is over.
                if harness == Harness::Grok {
                    end(&mut child);
                }
                child.wait().ok()
            });
            if !inner.finished {
                let ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                if harness == Harness::OpenCode && status.is_some_and(|s| s.success()) {
                    // OpenCode's run ends with no line of its own: ending well is its answer.
                    inner.events.push(json!({ "kind": "done", "ok": true, "text": "", "cost": cost, "turns": steps, "ms": ms }));
                    return;
                }
                // Stopped, or ended without saying how.
                std::thread::sleep(std::time::Duration::from_millis(50));
                let errors = errors.lock().unwrap_or_else(|e| e.into_inner()).trim().to_string();
                let text = match status {
                    Some(s) if s.success() => "The agent ended without an answer.".to_string(),
                    _ if errors.is_empty() => "The agent was stopped.".to_string(),
                    _ => clip(&errors),
                };
                inner.events.push(json!({ "kind": "done", "ok": false, "text": text }));
            }
        });
        Ok(())
    }

    /// Stop the agent where it is. What it already changed stays changed.
    pub fn stop(&self) {
        if let Some(child) = self.inner().child.as_mut() {
            end(child);
        }
    }

    /// Stop, and start the next conversation from nothing.
    pub fn reset(&self) {
        let mut inner = self.inner();
        if let Some(mut child) = inner.child.take() {
            end(&mut child);
            let _ = child.wait();
        }
        inner.run += 1;
        inner.events.clear();
        inner.partial.clear();
        inner.runs.clear();
        inner.session = None;
        inner.harness = None;
        inner.attached.clear();
    }

    /// Keep a file for the agent to read with the next request.
    pub fn attach(&self, name: &str, bytes: &[u8]) -> Result<Value, String> {
        self.inner().attached.add(name, bytes)
    }

    /// Start Claude Code's own sign-in. It opens the browser itself; what it
    /// prints, the address to visit included, is shown in the console.
    /// OpenCode's asks which provider, and Grok Build's waits at a terminal,
    /// and the console has no terminal to ask in.
    pub fn login(self: &Arc<Self>, harness: Harness) -> Result<(), String> {
        if harness == Harness::OpenCode {
            return Err("OpenCode signs in from a terminal: run `opencode auth login` and choose a provider, or start Highlevel with a provider's key set, such as ANTHROPIC_API_KEY.".to_string());
        }
        if harness == Harness::Grok {
            return Err("Grok Build signs in from a terminal: run `grok login`, or start Highlevel with XAI_API_KEY set.".to_string());
        }
        let mut inner = self.inner();
        if inner.login.is_some() {
            return Ok(());
        }
        let mut command = Command::new(program());
        command.args(["auth", "login", "--claudeai"]).env("PATH", crate::setup::path()).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        grouped(&mut command);
        let mut child = command
            .spawn()
            .map_err(|e| format!("cannot start `{} auth login`: {e}. Is Claude Code installed?", program()))?;
        inner.login_input = child.stdin.take();
        inner.login_text.clear();
        inner.login_ok = None;
        let streams: Vec<Box<dyn Read + Send>> = [child.stdout.take().map(|s| Box::new(s) as Box<dyn Read + Send>), child.stderr.take().map(|s| Box::new(s) as Box<dyn Read + Send>)]
            .into_iter()
            .flatten()
            .collect();
        inner.login = Some(child);
        drop(inner);

        let mut readers = Vec::new();
        for mut stream in streams {
            let agent = self.clone();
            // By the piece, not by the line: the last thing printed is a prompt without a line end.
            readers.push(std::thread::spawn(move || {
                let mut piece = [0u8; 1024];
                while let Ok(n) = stream.read(&mut piece) {
                    if n == 0 {
                        break;
                    }
                    agent.inner().login_text.push_str(&String::from_utf8_lossy(&piece[..n]));
                }
            }));
        }
        let agent = self.clone();
        std::thread::spawn(move || {
            for reader in readers {
                let _ = reader.join();
            }
            let mut inner = agent.inner();
            let status = inner.login.take().and_then(|mut child| child.wait().ok());
            inner.login_input = None;
            inner.login_ok = Some(status.is_some_and(|s| s.success()));
        });
        Ok(())
    }

    /// Pass on a code the sign-in asked to have pasted.
    pub fn login_answer(&self, text: &str) -> Result<(), String> {
        let mut inner = self.inner();
        let Some(input) = inner.login_input.as_mut() else { return Err("No sign-in is waiting for a code.".to_string()) };
        input.write_all(format!("{}\n", text.trim()).as_bytes()).and_then(|_| input.flush()).map_err(|e| format!("cannot pass the code on: {e}"))
    }

    pub fn login_cancel(&self) {
        let mut inner = self.inner();
        inner.login_input = None;
        if let Some(child) = inner.login.as_mut() {
            end(child);
        }
    }

    /// Stop everything this started. Called when the console ends.
    pub fn shutdown(&self) {
        self.stop();
        self.login_cancel();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_codes_output_becomes_what_the_console_shows() {
        let (start, session) = events_of(
            r#"{"type":"system","subtype":"init","session_id":"abc","model":"claude-x","tools":["Read","mcp__highlevel__check","mcp__highlevel__apply"],"mcp_servers":[{"name":"highlevel","status":"connected"}]}"#,
        );
        assert_eq!(session.as_deref(), Some("abc"));
        assert_eq!(start[0]["kind"], "start");
        assert_eq!(start[0]["tools"], 2);
        assert_eq!(start[0]["server"], "connected");

        let (said, _) = events_of(
            r#"{"type":"assistant","message":{"content":[{"type":"thinking","thinking":"…"},{"type":"text","text":"Adding it."},{"type":"tool_use","id":"t1","name":"mcp__highlevel__add_field","input":{"model":"Order","field":"note:text"}}]}}"#,
        );
        assert_eq!(said.len(), 2);
        assert_eq!(said[0], json!({ "kind": "text", "text": "Adding it." }));
        assert_eq!(said[1]["name"], "add_field");
        assert_eq!(said[1]["ours"], true);
        assert_eq!(said[1]["input"]["model"], "Order");

        let (result, _) = events_of(r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","is_error":true,"content":[{"type":"text","text":"unknown model"}]}]}}"#);
        assert_eq!(result[0], json!({ "kind": "result", "id": "t1", "ok": false, "text": "unknown model" }));

        let (done, session) = events_of(r#"{"type":"result","subtype":"success","is_error":false,"result":"Done.","session_id":"abc","total_cost_usd":0.01,"num_turns":3,"duration_ms":1200}"#);
        assert_eq!(done[0]["kind"], "done");
        assert_eq!(done[0]["ok"], true);
        assert_eq!(session.as_deref(), Some("abc"));

        assert!(events_of("not json").0.is_empty());
        assert!(events_of(r#"{"type":"stream_event"}"#).0.is_empty());
    }

    #[test]
    fn opencode_s_output_becomes_what_the_console_shows() {
        let (said, session) = opencode_events_of(r#"{"type":"text","timestamp":1,"sessionID":"ses_1","part":{"type":"text","text":"Adding it."}}"#);
        assert_eq!(session.as_deref(), Some("ses_1"));
        assert_eq!(said, vec![json!({ "kind": "text", "text": "Adding it." })]);

        let (used, _) = opencode_events_of(
            r#"{"type":"tool_use","sessionID":"ses_1","part":{"id":"prt_1","tool":"highlevel_add_field","state":{"status":"completed","input":{"model":"Order","field":"note:text"},"output":"Added note."}}}"#,
        );
        assert_eq!(used[0]["kind"], "tool");
        assert_eq!(used[0]["name"], "add_field");
        assert_eq!(used[0]["ours"], true);
        assert_eq!(used[0]["input"]["model"], "Order");
        assert_eq!(used[1], json!({ "kind": "result", "id": "prt_1", "ok": true, "text": "Added note." }));

        // OpenCode's own tools by the names Claude Code gives its own.
        let (read, _) = opencode_events_of(r#"{"type":"tool_use","part":{"id":"prt_2","tool":"read","state":{"status":"error","input":{"filePath":"x"},"error":"no such file"}}}"#);
        assert_eq!(read[0]["name"], "Read");
        assert_eq!(read[0]["ours"], false);
        assert_eq!(read[1], json!({ "kind": "result", "id": "prt_2", "ok": false, "text": "no such file" }));

        let (step, _) = opencode_events_of(r#"{"type":"step_finish","part":{"cost":0.25,"reason":"stop","tokens":{}}}"#);
        assert_eq!(step, vec![json!({ "kind": "cost", "cost": 0.25 })]);

        let (failed, _) = opencode_events_of(r#"{"type":"error","error":{"type":"ProviderAuthError","message":"No provider is signed in."}}"#);
        assert_eq!(failed, vec![json!({ "kind": "done", "ok": false, "text": "No provider is signed in." })]);

        assert!(opencode_events_of(r#"{"type":"step_start","part":{}}"#).0.is_empty());
        assert!(opencode_events_of(r#"{"type":"text","part":{"text":"  "}}"#).0.is_empty());
        assert!(opencode_events_of("not json").0.is_empty());
    }

    #[test]
    fn opencode_is_held_to_what_claude_code_is_held_to() {
        let config = opencode_config(Path::new("/bin/highlevel"), Path::new("/work/shop"));
        assert_eq!(config["mcp"]["servers"]["highlevel"]["command"], json!(["/bin/highlevel", "-C", "/work/shop", "mcp", "--no-deploy"]));
        // The last rule that matches is the one that holds, as OpenCode reads them.
        let effect = |action: &str, resource: &str| {
            let matches = |pattern: &str| {
                let parts: Vec<&str> = pattern.split('*').collect();
                let mut at = 0;
                parts.iter().enumerate().all(|(i, part)| {
                    if i == 0 {
                        at = part.len();
                        resource.starts_with(part)
                    } else if i == parts.len() - 1 {
                        resource.len() >= at + part.len() && resource.ends_with(part)
                    } else if let Some(found) = resource[at..].find(part) {
                        at += found + part.len();
                        true
                    } else {
                        false
                    }
                })
            };
            config["permissions"].as_array().unwrap().iter().filter(|r| (r["action"] == action || r["action"] == "*") && matches(r["resource"].as_str().unwrap())).last().map(|r| r["effect"].clone())
        };
        assert_eq!(effect("shell", "rm -rf ."), Some(json!("deny")));
        assert_eq!(effect("webfetch", "https://example.com"), Some(json!("deny")));
        assert_eq!(effect("edit", "app/Models/Order.php"), Some(json!("deny")));
        assert_eq!(effect("edit", "/work/shop/highlevel/native/sales/total.php"), Some(json!("allow")));
        assert_eq!(effect("read", "app/Models/Order.php"), Some(json!("allow")));
    }

    #[test]
    fn a_conversation_is_with_one_of_the_agents_the_console_runs() {
        assert_eq!(Harness::from_key(""), Ok(Harness::Claude));
        assert_eq!(Harness::from_key("opencode"), Ok(Harness::OpenCode));
        assert!(Harness::from_key("cursor").unwrap_err().contains("Grok Build"));
        assert_eq!(Harness::from_key("grok"), Ok(Harness::Grok));
        assert!(Harness::from_key("gpt").unwrap_err().contains("claude, opencode or grok"));
        assert_eq!(Harness::OpenCode.name(), "OpenCode");
        assert_eq!((Harness::Grok.name(), Harness::Grok.variable()), ("Grok Build", "HIGHLEVEL_GROK"));
    }

    #[test]
    fn what_the_agent_is_writing_comes_as_it_is_written() {
        let (delta, _) = events_of(r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Add"}}}"#);
        assert_eq!(delta, vec![json!({ "kind": "delta", "text": "Add" })]);
        let (other, _) = events_of(r#"{"type":"stream_event","event":{"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"{"}}}"#);
        assert!(other.is_empty());
    }

    #[test]
    fn a_run_s_changes_are_each_file_it_added_changed_or_removed() {
        let before: Files = [("highlevel/a.json".to_string(), "1".to_string()), ("highlevel/b.json".to_string(), "2".to_string())].into();
        let after: Files = [("highlevel/a.json".to_string(), "1".to_string()), ("highlevel/b.json".to_string(), "3".to_string()), ("highlevel/c.json".to_string(), "4".to_string())].into();
        let changes = changed(&before, &after);
        assert_eq!(changes.len(), 2);
        assert_eq!(changes[0], json!({ "path": "highlevel/b.json", "status": "changed", "before": "2", "after": "3" }));
        assert_eq!(changes[1], json!({ "path": "highlevel/c.json", "status": "added", "before": null, "after": "4" }));
        assert_eq!(changed(&after, &before)[1]["status"], "removed");
    }

    #[test]
    fn a_long_result_is_cut_where_a_character_ends() {
        let long = "é".repeat(SHOWN);
        let shown = clip(&long);
        assert!(shown.starts_with('é') && shown.contains("more characters"));
        assert_eq!(clip("short"), "short");
    }
}
