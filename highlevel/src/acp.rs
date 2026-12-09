//! Grok Build, as the console runs it: over the Agent Client Protocol
//! (ACP, <https://agentclientprotocol.com>), JSON-RPC on the standard input
//! and output of `grok agent stdio`.
//!
//! The console asks, the agent answers in `session/update` notifications,
//! and before each tool call that is not only a read the agent asks the
//! console with `session/request_permission`. The console answers as Claude
//! Code and OpenCode are held: Highlevel's tools, reading the project and the
//! files attached, and editing the bodies of native functions, under
//! `highlevel/native/`; no command, no web request, no other server's tool. Highlevel's MCP server is handed to each
//! session as it opens, and written nowhere.

use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

/// The server Highlevel's tools come from, by the name Grok gives it.
const SERVER: &str = "highlevel";

/// A request to the agent, as one line.
pub fn request(id: u64, method: &str, params: Value) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }).to_string()
}

/// The answer to a request of the agent's.
pub fn response(id: &Value, result: Value) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string()
}

/// A request of the agent's that the console does not answer.
pub fn refusal(id: &Value, message: &str) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32601, "message": message } }).to_string()
}

/// What the console is: no files and no terminal of its own to lend, so the
/// agent reads and writes with its own tools, and asks before it writes.
pub fn initialize() -> Value {
    json!({
        "protocolVersion": 1,
        "clientCapabilities": { "fs": { "readTextFile": false, "writeTextFile": false }, "terminal": false },
        "clientInfo": { "name": "highlevel", "title": "Highlevel", "version": env!("CARGO_PKG_VERSION") },
    })
}

/// How to sign in, of the ways the agent offers: with `XAI_API_KEY` when
/// it is set, else with what `grok login` kept. None when it asks for none.
pub fn sign_in(initialized: &Value, key_set: bool) -> Result<Option<String>, String> {
    let ways: Vec<&str> = initialized.get("authMethods").and_then(Value::as_array).map(|a| a.iter().filter_map(|m| m.get("id").and_then(Value::as_str)).collect()).unwrap_or_default();
    if ways.is_empty() {
        return Ok(None);
    }
    let way = if key_set && ways.contains(&"xai.api_key") { "xai.api_key" } else { "cached_token" };
    if ways.contains(&way) {
        return Ok(Some(way.to_string()));
    }
    Err("Grok Build is not signed in. Run `grok login` in a terminal, or start Highlevel with XAI_API_KEY set.".to_string())
}

/// Highlevel's tools, for this project, as the session's one server.
pub fn servers(exe: &Path, root: &Path) -> Value {
    json!([{
        "name": SERVER,
        "command": exe,
        "args": ["-C", root, "mcp", "--no-deploy"],
        "env": [],
    }])
}

/// What a session opens with: the project, Highlevel's tools, and Grok's own
/// asking before each tool, whatever Grok was last set to. A new session
/// takes the guide as rules on top of Grok's own.
pub fn session(root: &Path, servers: &Value, resume: Option<&str>, rules: Option<&str>) -> Value {
    let mut meta = json!({ "yoloMode": false, "autoMode": false });
    if let Some(rules) = rules {
        meta["rules"] = json!(rules);
    }
    let mut params = json!({ "cwd": root, "mcpServers": servers, "_meta": meta });
    if let Some(id) = resume {
        params["sessionId"] = json!(id);
    }
    params
}

/// A request, as the agent is given it.
pub fn prompt(session: &str, text: &str) -> Value {
    json!({ "sessionId": session, "prompt": [{ "type": "text", "text": text }] })
}

/// How a turn ended, as the console shows it.
pub fn ended(result: &Value, tools: u64, ms: u64) -> Value {
    let reason = result.get("stopReason").and_then(Value::as_str).unwrap_or("end_turn");
    let text = match reason {
        "end_turn" => "",
        "cancelled" => "The agent was stopped.",
        "refusal" => "Grok Build would not go on with this request.",
        "max_tokens" => "Grok Build stopped: its answer came to the most it may write at once.",
        "max_turn_requests" => "Grok Build stopped at the most steps one request may take.",
        _ => "Grok Build stopped.",
    };
    json!({ "kind": "done", "ok": reason == "end_turn", "text": text, "cost": null, "turns": tools, "ms": ms })
}

/// Highlevel's tool a call is, by its name and what it was given: called by
/// its own name, `mcp__highlevel__check` or `highlevel__check`, or through
/// Grok's tool that calls a server's tool by the server's name.
pub fn ours(call: &Value) -> Option<(String, Value)> {
    let input = call.get("rawInput").cloned().unwrap_or(Value::Null);
    let text = |keys: &[&str]| keys.iter().find_map(|k| input.get(*k).and_then(Value::as_str)).map(str::to_string);
    if text(&["server", "server_name", "serverName", "server_id", "serverId"]).as_deref() == Some(SERVER) {
        if let Some(tool) = text(&["tool", "tool_name", "toolName", "name"]) {
            let args = ["arguments", "args", "input"].iter().find_map(|k| input.get(*k).cloned()).unwrap_or(Value::Null);
            return Some((tool, args));
        }
    }
    let mut names: Vec<&str> = Vec::new();
    names.extend(call.get("title").and_then(Value::as_str));
    if let Some(Value::Object(meta)) = call.get("_meta") {
        for value in meta.values() {
            match value {
                Value::String(s) => names.push(s),
                Value::Object(inner) => names.extend(inner.values().filter_map(Value::as_str)),
                _ => {}
            }
        }
    }
    let prefix = format!("{SERVER}__");
    names.iter().find_map(|name| {
        let at = name.find(&prefix)?;
        // `highlevel__` itself, not the end of another server's name such as `myhighlevel__`.
        let head = &name[..at];
        if !(head.is_empty() || head.ends_with("mcp__") || head.chars().last().is_some_and(|c| !c.is_ascii_alphanumeric() && c != '_')) {
            return None;
        }
        let tool: String = name[at + prefix.len()..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
        (!tool.is_empty()).then(|| (tool, input.clone()))
    })
}

/// The files a call names: where it says it works, and the paths in what it was given.
fn paths(call: &Value) -> Vec<String> {
    let mut out: Vec<String> = call
        .get("locations")
        .and_then(Value::as_array)
        .map(|l| l.iter().filter_map(|l| l.get("path").and_then(Value::as_str).map(str::to_string)).collect())
        .unwrap_or_default();
    if let Some(Value::Object(input)) = call.get("rawInput") {
        for (key, value) in input {
            let key = key.to_ascii_lowercase();
            if !(key.contains("path") || key.contains("file") || matches!(key.as_str(), "target" | "destination" | "source" | "from" | "to")) {
                continue;
            }
            match value {
                Value::String(s) => out.push(s.clone()),
                Value::Array(items) => out.extend(items.iter().filter_map(Value::as_str).map(str::to_string)),
                _ => {}
            }
        }
    }
    out
}

/// A path with its `.` and `..` worked out, as it is written.
fn plain(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// Whether a call may run, and if not, why. It reads in the project and in
/// `attached`, the folder of the files attached to the request, if any.
pub fn allowed(call: &Value, root: &Path, attached: Option<&Path>) -> Result<(), String> {
    if ours(call).is_some() {
        return Ok(());
    }
    let kind = call.get("kind").and_then(Value::as_str).unwrap_or("other");
    match kind {
        "think" => Ok(()),
        "read" | "search" => {
            let inside = |p: &String| {
                let p = plain(&root.join(p));
                p.starts_with(plain(root)) || attached.is_some_and(|a| p.starts_with(plain(a)))
            };
            if paths(call).iter().all(inside) {
                Ok(())
            } else {
                Err("In Highlevel's console the agent reads the project and the files attached to the request, and nothing else.".to_string())
            }
        }
        "edit" | "delete" | "move" => {
            let native = plain(&root.join(crate::project::DIR).join("native"));
            let named = paths(call);
            if !named.is_empty() && named.iter().all(|p| plain(&root.join(p)).starts_with(&native)) {
                Ok(())
            } else {
                Err("In Highlevel's console the agent edits only the bodies of native functions, under highlevel/native/: the app changes through Highlevel's tools.".to_string())
            }
        }
        "execute" => Err("In Highlevel's console the agent runs no commands: the app changes through Highlevel's tools.".to_string()),
        "fetch" => Err("In Highlevel's console the agent makes no web requests.".to_string()),
        _ => {
            let title = call.get("title").and_then(Value::as_str).unwrap_or("This tool");
            Err(format!("{title} is not one of Highlevel's tools, which are the only server's the console's agent uses."))
        }
    }
}

/// The console's answer to a permission request: the option that allows the
/// call once, or the one that refuses it, and why it was refused.
pub fn decide(params: &Value, root: &Path, attached: Option<&Path>) -> (Value, Option<String>) {
    let call = params.get("toolCall").unwrap_or(&Value::Null);
    let options = params.get("options").and_then(Value::as_array).cloned().unwrap_or_default();
    let pick = |kinds: &[&str]| kinds.iter().find_map(|kind| options.iter().find(|o| o.get("kind").and_then(Value::as_str) == Some(*kind))).and_then(|o| o.get("optionId").cloned());
    let (chosen, why) = match allowed(call, root, attached) {
        Ok(()) => (pick(&["allow_once", "allow_always"]), None),
        Err(why) => (pick(&["reject_once", "reject_always"]), Some(why)),
    };
    let outcome = match chosen {
        Some(id) => json!({ "outcome": "selected", "optionId": id }),
        // Nothing to choose that fits: the call does not run.
        None => json!({ "outcome": "cancelled" }),
    };
    (json!({ "outcome": outcome }), why)
}

/// The words a tool's result came back as.
fn said(update: &Value) -> String {
    let mut out = Vec::new();
    for item in update.get("content").and_then(Value::as_array).into_iter().flatten() {
        match item.get("type").and_then(Value::as_str) {
            Some("content") => out.extend(item.pointer("/content/text").and_then(Value::as_str).map(str::to_string)),
            Some("diff") => out.extend(item.get("path").and_then(Value::as_str).map(|p| format!("Edited {p}"))),
            _ => {}
        }
    }
    if out.is_empty() {
        match update.get("rawOutput") {
            Some(Value::String(text)) => out.push(text.clone()),
            Some(Value::Null) | None => {}
            Some(other) => out.push(other.to_string()),
        }
    }
    out.join("\n")
}

/// A turn of the conversation as it streams: what the agent has written
/// since its last whole message, and the tools shown and ended.
#[derive(Default)]
pub struct Turn {
    text: String,
    shown: BTreeSet<String>,
    ended: BTreeSet<String>,
    /// Why the console refused a call, by the call, to show as its result.
    refused: std::collections::BTreeMap<String, String>,
    pub tools: u64,
}

impl Turn {
    /// What has been written since the last whole message, as one.
    pub fn flush(&mut self) -> Vec<Value> {
        let text = std::mem::take(&mut self.text);
        if text.trim().is_empty() { Vec::new() } else { vec![json!({ "kind": "text", "text": text })] }
    }

    /// Keep why a call was refused, to show with it.
    pub fn refuse(&mut self, call: &Value, why: String) {
        if let Some(id) = call.get("toolCallId").and_then(Value::as_str) {
            self.refused.insert(id.to_string(), why);
        }
    }

    /// One `session/update` as the events the console shows.
    pub fn update(&mut self, update: &Value, clip: impl Fn(&str) -> String) -> Vec<Value> {
        let mut out = Vec::new();
        match update.get("sessionUpdate").and_then(Value::as_str) {
            Some("agent_message_chunk") => {
                if let Some(text) = update.pointer("/content/text").and_then(Value::as_str) {
                    self.text.push_str(text);
                    out.push(json!({ "kind": "delta", "text": text }));
                }
            }
            Some(kind @ ("tool_call" | "tool_call_update")) => {
                let Some(id) = update.get("toolCallId").and_then(Value::as_str).map(str::to_string) else { return out };
                if !self.shown.contains(&id) && (kind == "tool_call" || update.get("title").is_some() || update.get("rawInput").is_some()) {
                    out.extend(self.flush());
                    self.shown.insert(id.clone());
                    self.tools += 1;
                    let (name, ours, input) = match ours(update) {
                        Some((name, input)) => (name, true, input),
                        None => (own_name(update), false, update.get("rawInput").cloned().unwrap_or(Value::Null)),
                    };
                    out.push(json!({ "kind": "tool", "id": id, "name": name, "ours": ours, "input": input, "title": update.get("title") }));
                }
                let status = update.get("status").and_then(Value::as_str);
                if matches!(status, Some("completed" | "failed")) && self.shown.contains(&id) && self.ended.insert(id.clone()) {
                    let text = match self.refused.remove(&id) {
                        Some(why) => why,
                        None => said(update),
                    };
                    out.push(json!({ "kind": "result", "id": id, "ok": status == Some("completed"), "text": clip(&text) }));
                }
            }
            _ => {}
        }
        out
    }
}

/// Grok's own tool, named as Claude Code names its own.
fn own_name(call: &Value) -> String {
    match call.get("kind").and_then(Value::as_str).unwrap_or("other") {
        "read" => "Read".to_string(),
        "edit" => "Edit".to_string(),
        "delete" => "Delete".to_string(),
        "move" => "Move".to_string(),
        "search" => "Grep".to_string(),
        "execute" => "Bash".to_string(),
        "fetch" => "WebFetch".to_string(),
        "think" => "Think".to_string(),
        _ => call.get("title").and_then(Value::as_str).unwrap_or("Tool").to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(call: Value) -> (Value, Option<String>) {
        let options = json!([
            { "optionId": "yes", "name": "Allow", "kind": "allow_once" },
            { "optionId": "always", "name": "Always", "kind": "allow_always" },
            { "optionId": "no", "name": "Reject", "kind": "reject_once" },
        ]);
        decide(&json!({ "sessionId": "s", "toolCall": call, "options": options }), Path::new("/work/shop"), Some(Path::new("/tmp/attached")))
    }

    fn chosen(answer: &(Value, Option<String>)) -> &str {
        answer.0.pointer("/outcome/optionId").and_then(Value::as_str).unwrap_or("cancelled")
    }

    #[test]
    fn highlevels_tools_and_reading_are_allowed_once() {
        for call in [
            json!({ "toolCallId": "1", "title": "highlevel__check", "kind": "other" }),
            json!({ "toolCallId": "2", "title": "mcp__highlevel__add_model", "kind": "other" }),
            json!({ "toolCallId": "3", "title": "Call a server's tool", "kind": "other", "rawInput": { "server": "highlevel", "tool": "apply", "arguments": {} } }),
            json!({ "toolCallId": "4", "title": "Read app.json", "kind": "read", "locations": [{ "path": "/work/shop/highlevel/app.json" }] }),
            json!({ "toolCallId": "5", "title": "Search", "kind": "search" }),
            json!({ "toolCallId": "6", "title": "Search", "kind": "search", "rawInput": { "path": "app" } }),
            json!({ "toolCallId": "7", "title": "Read notes.pdf", "kind": "read", "rawInput": { "file_path": "/tmp/attached/notes.pdf" } }),
        ] {
            let answer = asked(call.clone());
            assert_eq!((chosen(&answer), answer.1.as_deref()), ("yes", None), "{call}");
        }
    }

    #[test]
    fn edits_only_of_native_functions() {
        let edit = |path: &str| asked(json!({ "toolCallId": "e", "title": "Edit", "kind": "edit", "locations": [{ "path": path }] }));
        assert_eq!(chosen(&edit("/work/shop/highlevel/native/Discount.php")), "yes");
        assert_eq!(chosen(&edit("highlevel/native/Discount.php")), "yes");
        for path in ["/work/shop/app/Models/User.php", "/work/shop/highlevel/native/../models/User.json", "/work/shop/highlevel/nativeish/x.php", "/elsewhere/highlevel/native/x.php"] {
            let answer = edit(path);
            assert_eq!(chosen(&answer), "no", "{path}");
            assert!(answer.1.unwrap().contains("native functions"));
        }
        // A path in what it was given counts as one it names.
        let moved = asked(json!({ "toolCallId": "m", "title": "Move", "kind": "move", "rawInput": { "from": "/work/shop/highlevel/native/a.php", "to": "/work/shop/routes/web.php" } }));
        assert_eq!(chosen(&moved), "no");
        // An edit that names no file is not known to be inside.
        assert_eq!(chosen(&asked(json!({ "toolCallId": "n", "title": "Edit", "kind": "edit" }))), "no");
    }

    #[test]
    fn no_command_web_request_or_other_servers_tool() {
        let cases = [
            (json!({ "toolCallId": "1", "title": "Run ls", "kind": "execute" }), "runs no commands"),
            (json!({ "toolCallId": "5", "title": "Read", "kind": "read", "locations": [{ "path": "/etc/passwd" }] }), "reads the project"),
            (json!({ "toolCallId": "6", "title": "Search", "kind": "search", "rawInput": { "path": "../other" } }), "reads the project"),
            (json!({ "toolCallId": "2", "title": "Fetch", "kind": "fetch" }), "no web requests"),
            (json!({ "toolCallId": "3", "title": "myhighlevel__check", "kind": "other" }), "not one of Highlevel's tools"),
            (json!({ "toolCallId": "4", "title": "Call a server's tool", "kind": "other", "rawInput": { "server": "github", "tool": "push" } }), "not one of Highlevel's tools"),
        ];
        for (call, why) in cases {
            let answer = asked(call.clone());
            assert_eq!(chosen(&answer), "no", "{call}");
            assert!(answer.1.unwrap().contains(why), "{call}");
        }
        // With no option to refuse it by, the request is cancelled.
        let (answer, _) = decide(&json!({ "toolCall": { "kind": "execute" }, "options": [{ "optionId": "a", "kind": "allow_once" }] }), Path::new("/w"), None);
        assert_eq!(answer, json!({ "outcome": { "outcome": "cancelled" } }));
    }

    #[test]
    fn it_signs_in_with_the_key_when_one_is_set() {
        let offered = json!({ "authMethods": [{ "id": "cached_token" }, { "id": "xai.api_key" }] });
        assert_eq!(sign_in(&offered, true), Ok(Some("xai.api_key".to_string())));
        assert_eq!(sign_in(&offered, false), Ok(Some("cached_token".to_string())));
        assert_eq!(sign_in(&json!({}), false), Ok(None));
        assert!(sign_in(&json!({ "authMethods": [{ "id": "xai.api_key" }] }), false).unwrap_err().contains("grok login"));
    }

    #[test]
    fn a_turn_streams_as_the_console_shows_it() {
        let mut turn = Turn::default();
        let chunk = |t: &str| json!({ "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": t } });
        assert_eq!(turn.update(&chunk("Adding "), str::to_string), vec![json!({ "kind": "delta", "text": "Adding " })]);
        turn.update(&chunk("it."), str::to_string);
        let call = json!({ "sessionUpdate": "tool_call", "toolCallId": "c", "title": "Run rm", "kind": "execute", "rawInput": { "command": "rm" } });
        let shown = turn.update(&call, str::to_string);
        assert_eq!(shown[0], json!({ "kind": "text", "text": "Adding it." }));
        assert_eq!((shown[1]["name"].as_str(), shown[1]["ours"].as_bool()), (Some("Bash"), Some(false)));
        // Shown once, however often it is updated.
        assert!(turn.update(&json!({ "sessionUpdate": "tool_call_update", "toolCallId": "c", "title": "Run rm -rf" }), str::to_string).is_empty());
        turn.refuse(&call, "refused here".to_string());
        let ended = turn.update(&json!({ "sessionUpdate": "tool_call_update", "toolCallId": "c", "status": "failed" }), str::to_string);
        assert_eq!(ended, vec![json!({ "kind": "result", "id": "c", "ok": false, "text": "refused here" })]);
        assert!(turn.update(&json!({ "sessionUpdate": "tool_call_update", "toolCallId": "c", "status": "failed" }), str::to_string).is_empty());
        assert_eq!(turn.tools, 1);
        assert!(turn.flush().is_empty());
    }

    #[test]
    fn a_turn_ends_well_only_at_its_end() {
        assert_eq!(ended(&json!({ "stopReason": "end_turn" }), 2, 10)["ok"], true);
        for reason in ["cancelled", "refusal", "max_tokens", "max_turn_requests", "something_new"] {
            let done = ended(&json!({ "stopReason": reason }), 0, 0);
            assert_eq!(done["ok"], false, "{reason}");
            assert!(!done["text"].as_str().unwrap().is_empty(), "{reason}");
        }
    }
}
