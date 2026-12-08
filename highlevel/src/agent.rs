//! The console's agent: a coding agent that works on the app through
//! Highlevel's own operations.
//!
//! Highlevel does not talk to a model itself and holds no key or sign-in. It
//! runs the Claude Code that is installed on this computer, without its
//! screen, and gives it Highlevel's MCP server as its tools. Claude Code is
//! signed in the way its owner signed it in: a Claude subscription, or an API
//! key in the environment. Signing in is Claude Code's own `auth login`,
//! started from the console.

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard};

/// Names another program to run as Claude Code: a full path, or a stand-in under test.
pub const PROGRAM: &str = "HIGHLEVEL_CLAUDE";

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
    /// The conversation so far, as Claude Code names it, to carry on from.
    session: Option<String>,
    child: Option<Child>,
    /// Counts the runs, so that the end of an old one is not taken for the end of this one.
    run: u64,
    finished: bool,
    login: Option<Child>,
    login_input: Option<ChildStdin>,
    login_text: String,
    login_ok: Option<bool>,
}

pub struct Agent {
    root: PathBuf,
    inner: Mutex<Inner>,
}

fn program() -> String {
    std::env::var(PROGRAM).ok().filter(|p| !p.is_empty()).unwrap_or_else(|| "claude".to_string())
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
    let _ = child.kill();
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
        return format!("through {provider}");
    }
    match how {
        "claude.ai" => "with a Claude subscription".to_string(),
        "oauth_token" => "with a Claude sign-in token".to_string(),
        "api_key" | "apiKey" | "console" => "with an API key".to_string(),
        "" => String::new(),
        other => format!("with {}", other.replace('_', " ")),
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

impl Agent {
    pub fn new(root: &Path) -> Arc<Agent> {
        Arc::new(Agent { root: root.to_path_buf(), inner: Mutex::new(Inner::default()) })
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Which agents can be connected, and whether Claude Code is installed and signed in.
    pub fn status(&self) -> Value {
        let program = program();
        let version = Command::new(&program).arg("--version").env("PATH", crate::setup::path()).stdin(Stdio::null()).output();
        let mut claude = json!({ "installed": false, "program": program });
        if let Ok(out) = version {
            if out.status.success() {
                let auth = Command::new(&program)
                    .args(["auth", "status", "--json"])
                    .env("PATH", crate::setup::path())
                    .stdin(Stdio::null())
                    .output()
                    .ok()
                    .and_then(|o| serde_json::from_slice::<Value>(&o.stdout).ok())
                    .unwrap_or(Value::Null);
                claude = json!({
                    "installed": true,
                    "program": program,
                    "version": String::from_utf8_lossy(&out.stdout).trim(),
                    "signed_in": auth.get("loggedIn").and_then(Value::as_bool).unwrap_or(false),
                    "method": method(&auth),
                });
            }
        }
        let inner = self.inner();
        json!({
            "claude": claude,
            // Whether a key is set, never the key.
            "api_key": std::env::var_os("ANTHROPIC_API_KEY").is_some_and(|k| !k.is_empty()),
            "openai": { "available": false },
            "running": inner.child.is_some(),
            "conversation": inner.session.is_some() || !inner.events.is_empty(),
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
    /// is told it, and the conversation shows it beside what was asked.
    pub fn send(self: &Arc<Self>, prompt: &str, context: &str) -> Result<(), String> {
        let prompt = prompt.trim();
        let context = context.trim();
        if prompt.is_empty() {
            return Err("Say what the agent should do.".to_string());
        }
        let mut inner = self.inner();
        if inner.child.is_some() {
            return Err("The agent is still working. Stop it, or wait for it to finish.".to_string());
        }
        // The files as they are before the agent starts, to say what it changed.
        let before = files(&self.root);
        let exe = std::env::current_exe().map_err(|e| format!("cannot find highlevel itself: {e}"))?;
        let root = self.root.canonicalize().unwrap_or_else(|_| self.root.clone());
        let servers = json!({ "mcpServers": { "highlevel": { "command": exe, "args": ["-C", root, "mcp"] } } });
        let mut command = Command::new(program());
        command
            .current_dir(&self.root)
            .env("PATH", crate::setup::path())
            .args(["-p", "--output-format", "stream-json", "--verbose", "--include-partial-messages"])
            // Highlevel's tools and no other server's.
            .args(["--strict-mcp-config", "--mcp-config", &servers.to_string()])
            // Of Claude Code's own tools: reading, and writing files. No shell.
            .args(["--tools", "Read,Glob,Grep,Edit,Write"])
            // Nobody is at a terminal to be asked: what is not allowed here is refused.
            .args(["--permission-mode", "dontAsk"])
            .args(["--allowedTools", "mcp__highlevel", "Edit(highlevel/native/**)", "Write(highlevel/native/**)"])
            .args(["--append-system-prompt", GUIDE]);
        if let Some(session) = &inner.session {
            command.args(["--resume", session]);
        }
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        grouped(&mut command);
        let mut child = command.spawn().map_err(|e| format!("cannot start `{}`: {e}. Is Claude Code installed?", program()))?;
        let asked = if context.is_empty() { prompt.to_string() } else { format!("{prompt}\n\n(In Highlevel's console, the person is looking at {context}.)") };
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(asked.as_bytes());
        }
        let (out, err) = (child.stdout.take(), child.stderr.take());
        inner.run += 1;
        inner.finished = false;
        inner.partial.clear();
        let run = inner.run;
        inner.events.push(json!({ "kind": "user", "text": prompt, "context": if context.is_empty() { Value::Null } else { json!(context) }, "run": run }));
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
        std::thread::spawn(move || {
            if let Some(out) = out {
                for line in BufReader::new(out).lines().map_while(Result::ok) {
                    let (events, session) = events_of(&line);
                    let mut inner = agent.inner();
                    if inner.run != run {
                        return;
                    }
                    if session.is_some() {
                        inner.session = session;
                    }
                    inner.finished |= events.iter().any(|e| e["kind"] == "done");
                    for event in events {
                        match event["kind"].as_str() {
                            Some("delta") => inner.partial.push_str(event["text"].as_str().unwrap_or("")),
                            Some(_) => {
                                // A whole message, or a tool at work: what was being written is in it, or done.
                                inner.partial.clear();
                                inner.events.push(event);
                            }
                            None => {}
                        }
                    }
                }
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
            let status = inner.child.take().and_then(|mut child| child.wait().ok());
            if !inner.finished {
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
    }

    /// Start Claude Code's own sign-in. It opens the browser itself; what it
    /// prints, the address to visit included, is shown in the console.
    pub fn login(self: &Arc<Self>) -> Result<(), String> {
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
