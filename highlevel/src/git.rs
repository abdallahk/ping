//! Git, for the console: the repository the app is in, what has changed in
//! it, its history and its branches, and what the page does to it: commit,
//! push, pull, fetch, switch or make a branch, revert a commit, undo one not
//! pushed yet, and put a file back as it was.
//!
//! Nothing here rewrites what others may have: no force push, no hard
//! reset, no rebase. Git never asks for anything here, a password or a
//! passphrase: what it would ask for, it is told it cannot, and the page
//! says to do that once in a terminal.

use serde_json::{json, Value};
use std::collections::HashSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The most changed files listed; the rest are counted.
const LISTED: usize = 3000;
/// The most of a diff read, and the most of its lines shown.
const PATCH_BYTES: usize = 4 << 20;
const SHOWN_LINES: usize = 20_000;
/// The largest new file shown whole.
const SHOWN_FILE: u64 = 1 << 20;
/// Commits listed at a time.
const PAGE: usize = 50;

const HERE: Duration = Duration::from_secs(30);
/// A commit runs the repository's hooks, which may lint or test.
const HOOKS: Duration = Duration::from_secs(300);
const NETWORK: Duration = Duration::from_secs(120);

/// What git did.
#[derive(Debug, Default)]
pub struct Ran {
    pub ok: bool,
    pub out: String,
    pub err: String,
    /// The output was more than was read of it.
    pub cut: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Reach {
    Here,
    /// It talks to a remote, which may want to sign in.
    Network,
}

fn command(root: &Path, args: &[&str], reach: Reach) -> Command {
    let mut c = Command::new("git");
    c.args(["-c", "core.quotepath=false", "-c", "color.ui=false", "-c", "core.pager=cat"])
        .args(args)
        .current_dir(root)
        .env("PATH", crate::setup::path())
        // Git asks no one here: what it would ask for, it fails without.
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_INTERACTIVE", "never")
        .env("GIT_EDITOR", ":")
        .env("GIT_MERGE_AUTOEDIT", "no")
        // A path is a path, not a pattern: `[draft].md` is that file.
        .env("GIT_LITERAL_PATHSPECS", "1")
        // Looking takes no lock a terminal's git could trip on.
        .env("GIT_OPTIONAL_LOCKS", "0");
    if reach == Reach::Network && std::env::var_os("GIT_SSH_COMMAND").is_none() && std::env::var_os("GIT_SSH").is_none() && config(root, "core.sshCommand").is_none() {
        // SSH asks for a key's passphrase on the terminal, not on stdin:
        // without one to ask, it uses the agent's keys, or fails.
        c.env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes");
    }
    c
}

/// Run git in the app's folder: what it says, within `limit` bytes and `time`.
fn run_with(root: &Path, args: &[&str], reach: Reach, input: Option<&[u8]>, limit: usize, time: Duration) -> Ran {
    let mut c = command(root, args, reach);
    c.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = match c.spawn() {
        Ok(child) => child,
        Err(e) => return Ran { err: format!("Git could not be started: {e}. Is it installed?"), ..Ran::default() },
    };
    if let (Some(bytes), Some(mut stdin)) = (input, child.stdin.take()) {
        let bytes = bytes.to_vec();
        std::thread::spawn(move || {
            let _ = stdin.write_all(&bytes);
        });
    }
    let reader = |pipe: Option<Box<dyn Read + Send>>, limit: usize| {
        std::thread::spawn(move || {
            let mut got = Vec::new();
            let mut cut = false;
            if let Some(mut pipe) = pipe {
                let mut buf = [0u8; 65536];
                loop {
                    match pipe.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) if got.len() + n > limit => {
                            got.extend_from_slice(&buf[..limit - got.len()]);
                            cut = true;
                            break;
                        }
                        Ok(n) => got.extend_from_slice(&buf[..n]),
                    }
                }
            }
            (got, cut)
        })
    };
    let out = reader(child.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>), limit);
    let err = reader(child.stderr.take().map(|p| Box::new(p) as Box<dyn Read + Send>), 1 << 20);
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if started.elapsed() < time => std::thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let (out, cut) = out.join().unwrap_or_default();
    let (err, _) = err.join().unwrap_or_default();
    let mut ran = Ran { ok: false, out: String::from_utf8_lossy(&out).to_string(), err: String::from_utf8_lossy(&err).trim().to_string(), cut };
    match status {
        // Read in full, or cut short on purpose: git stops once it is not read.
        Some(status) => ran.ok = status.success() || (cut && !ran.out.is_empty()),
        None if cut => ran.ok = true,
        None => ran.err = format!("Git did not finish within {} seconds, so it was stopped.", time.as_secs()),
    }
    ran
}

fn run(root: &Path, args: &[&str]) -> Ran {
    run_with(root, args, Reach::Here, None, PATCH_BYTES, HERE)
}

/// What git prints, if it ends well.
fn said(root: &Path, args: &[&str]) -> Option<String> {
    let ran = run(root, args);
    ran.ok.then(|| ran.out.trim_end().to_string())
}

fn config(root: &Path, key: &str) -> Option<String> {
    let ran = run_with(root, &["config", "--get", key], Reach::Here, None, 65536, HERE);
    let value = ran.out.trim().to_string();
    (ran.ok && !value.is_empty()).then_some(value)
}

/// Whether git can be run here at all.
pub fn installed() -> bool {
    crate::setup::output("git", &["--version"], &[]).is_some()
}

// ---------------------------------------------------------------- reading the status

/// A changed file, as `git status` has it.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub path: String,
    /// What it was called, if it was renamed or copied.
    pub old: Option<String>,
    pub state: &'static str,
    /// Some of its change is staged, or some is not.
    pub staged: bool,
    pub unstaged: bool,
}

#[derive(Debug, Default, PartialEq)]
pub struct Status {
    /// None on a branch with no commit yet.
    pub oid: Option<String>,
    /// None when no branch is checked out.
    pub branch: Option<String>,
    pub upstream: Option<String>,
    pub ahead: usize,
    pub behind: usize,
    pub changes: Vec<Change>,
}

/// `git status --porcelain=v2 --branch -z`, read.
pub fn parse_status(text: &str) -> Status {
    let mut status = Status::default();
    let mut records = text.split('\0');
    while let Some(record) = records.next() {
        if let Some(header) = record.strip_prefix("# ") {
            let (key, value) = header.split_once(' ').unwrap_or((header, ""));
            match key {
                "branch.oid" if value != "(initial)" => status.oid = Some(value.to_string()),
                "branch.head" if value != "(detached)" => status.branch = Some(value.to_string()),
                "branch.upstream" => status.upstream = Some(value.to_string()),
                "branch.ab" => {
                    for part in value.split_whitespace() {
                        if let Some(n) = part.strip_prefix('+') {
                            status.ahead = n.parse().unwrap_or(0);
                        } else if let Some(n) = part.strip_prefix('-') {
                            status.behind = n.parse().unwrap_or(0);
                        }
                    }
                }
                _ => {}
            }
            continue;
        }
        let kind = record.split(' ').next().unwrap_or("");
        let fields: Vec<&str> = match kind {
            "1" => record.splitn(9, ' ').collect(),
            "2" => record.splitn(10, ' ').collect(),
            "u" => record.splitn(11, ' ').collect(),
            "?" => vec!["?", "??", record.get(2..).unwrap_or("")],
            _ => continue,
        };
        let (Some(xy), Some(path)) = (fields.get(1), fields.last()) else { continue };
        if path.is_empty() {
            continue;
        }
        let (x, y) = (xy.chars().next().unwrap_or('.'), xy.chars().nth(1).unwrap_or('.'));
        let (state, old) = match kind {
            "?" => ("untracked", None),
            "u" => ("conflicted", None),
            "2" => (if fields.get(8).is_some_and(|s| s.starts_with('C')) { "copied" } else { "renamed" }, records.next().map(str::to_string)),
            _ if x == 'A' => ("added", None),
            _ if x == 'D' || y == 'D' => ("deleted", None),
            _ if x == 'T' || y == 'T' => ("typechange", None),
            _ => ("modified", None),
        };
        status.changes.push(Change { path: path.to_string(), old, state, staged: kind != "?" && x != '.', unstaged: kind == "?" || y != '.' });
    }
    status
}

fn git_status(root: &Path) -> Option<Status> {
    let ran = run_with(root, &["status", "--porcelain=v2", "--branch", "-z", "--untracked-files=all"], Reach::Here, None, 64 << 20, HERE);
    ran.ok.then(|| parse_status(&ran.out))
}

/// Where the repository's own folder is, `.git` most often.
fn git_dir(root: &Path) -> Option<PathBuf> {
    said(root, &["rev-parse", "--absolute-git-dir"]).map(PathBuf::from)
}

/// Something begun in a terminal and not finished: a merge, a rebase.
fn under_way(root: &Path) -> Option<&'static str> {
    let dir = git_dir(root)?;
    [("MERGE_HEAD", "merge"), ("REVERT_HEAD", "revert"), ("CHERRY_PICK_HEAD", "cherry-pick"), ("rebase-merge", "rebase"), ("rebase-apply", "rebase"), ("BISECT_LOG", "bisect")]
        .into_iter()
        .find(|(file, _)| dir.join(file).exists())
        .map(|(_, what)| what)
}

/// Where a repository on GitHub, GitLab or Bitbucket is on the web.
fn web(provider: &str, repository: &str) -> String {
    let host = match provider {
        "gitlab" => "gitlab.com",
        "bitbucket" => "bitbucket.org",
        _ => "github.com",
    };
    format!("https://{host}/{repository}")
}

/// The repository as the page shows it: where it is, its branch and how it
/// stands against its remote, what has changed, who commits, its branches.
pub fn status(root: &Path) -> Value {
    if !installed() {
        return json!({ "installed": false, "repo": false });
    }
    if said(root, &["rev-parse", "--is-inside-work-tree"]).as_deref() != Some("true") {
        return json!({ "installed": true, "repo": false, "folder": root.display().to_string(), "default_branch": config(root, "init.defaultBranch").unwrap_or_else(|| "main".to_string()) });
    }
    let Some(st) = git_status(root) else {
        return json!({ "installed": true, "repo": false, "trouble": run(root, &["status"]).err });
    };
    let top = said(root, &["rev-parse", "--show-toplevel"]).unwrap_or_default();
    let remotes: Vec<String> = said(root, &["remote"]).map(|r| r.lines().map(str::to_string).collect()).unwrap_or_default();
    let origin = remotes.iter().any(|r| r == "origin").then(|| said(root, &["remote", "get-url", "origin"])).flatten();
    let (provider, repository) = match origin.as_deref().and_then(crate::deploy::repository_of) {
        Some((provider, repository)) => (Some(provider), Some(repository)),
        None => (None, None),
    };
    let head = st.oid.as_ref().and_then(|_| said(root, &["log", "-1", "--format=%H%x1f%h%x1f%s%x1f%at%x1f%an"])).map(|line| {
        let f: Vec<&str> = line.split('\x1f').collect();
        json!({ "hash": f.first(), "short": f.get(1), "subject": f.get(2), "at": f.get(3).and_then(|t| t.parse::<i64>().ok()), "author": f.get(4) })
    });
    let fetched = git_dir(root).and_then(|dir| std::fs::metadata(dir.join("FETCH_HEAD")).ok()).and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs());
    let total = st.changes.len();
    let files: Vec<Value> = st.changes.iter().take(LISTED).map(|c| json!({ "path": c.path, "old": c.old, "state": c.state, "staged": c.staged, "unstaged": c.unstaged })).collect();
    let (branches, others) = branches(root, st.branch.as_deref());
    json!({
        "installed": true,
        "repo": true,
        "top": top,
        "prefix": said(root, &["rev-parse", "--show-prefix"]).unwrap_or_default(),
        "branch": st.branch,
        "detached": if st.branch.is_none() { st.oid.as_ref().map(|o| o.chars().take(7).collect::<String>()) } else { None },
        "head": head,
        "upstream": st.upstream,
        "ahead": st.ahead,
        "behind": st.behind,
        "remotes": remotes,
        "origin": origin,
        "provider": provider,
        "repository": repository,
        "web": provider.zip(repository.as_deref()).map(|(p, r)| web(p, r)),
        "fetched": fetched,
        "files": files,
        "total": total,
        "identity": { "name": config(root, "user.name"), "email": config(root, "user.email") },
        "under_way": under_way(root),
        "branches": branches,
        "remote_branches": others,
    })
}

/// The local branches, each with how it stands against its upstream, and the
/// branches `origin` has that are not here yet.
fn branches(root: &Path, current: Option<&str>) -> (Vec<Value>, Vec<String>) {
    let local: Vec<Value> = said(root, &["for-each-ref", "--sort=-committerdate", "--format=%(refname:short)%1f%(upstream:short)%1f%(upstream:track,nobracket)%1f%(committerdate:raw)%1f%(contents:subject)", "refs/heads"])
        .unwrap_or_default()
        .lines()
        .take(200)
        .map(|line| {
            let f: Vec<&str> = line.split('\x1f').collect();
            let track = f.get(2).copied().unwrap_or("");
            let count = |word: &str| track.split(", ").find_map(|p| p.strip_prefix(word).and_then(|n| n.trim().parse::<usize>().ok())).unwrap_or(0);
            json!({
                "name": f[0],
                "current": Some(f[0]) == current,
                "upstream": f.get(1).filter(|u| !u.is_empty()),
                "gone": track == "gone",
                "ahead": count("ahead "),
                "behind": count("behind "),
                "at": f.get(3).and_then(|d| d.split_whitespace().next()).and_then(|t| t.parse::<i64>().ok()),
                "subject": f.get(4),
            })
        })
        .collect();
    let have: HashSet<&str> = local.iter().filter_map(|b| b["name"].as_str()).collect();
    let others = said(root, &["for-each-ref", "--format=%(refname:short)", "refs/remotes/origin"])
        .unwrap_or_default()
        .lines()
        .filter_map(|r| r.strip_prefix("origin/"))
        .filter(|name| *name != "HEAD" && !have.contains(name))
        .take(200)
        .map(str::to_string)
        .collect();
    (local, others)
}

// ---------------------------------------------------------------- diffs

/// A line of a diff: `+`, `-`, ` ` or `\`, its number before and after, its text.
pub type Line = (char, Option<u32>, Option<u32>, String);

#[derive(Debug, Default, PartialEq)]
pub struct Hunk {
    /// `@@ -1,3 +1,4 @@`, and what git says the lines are in, a function's name.
    pub at: String,
    pub context: String,
    pub lines: Vec<Line>,
}

#[derive(Debug, Default, PartialEq)]
pub struct FileDiff {
    pub path: String,
    pub old: Option<String>,
    pub state: &'static str,
    pub binary: bool,
    pub added: usize,
    pub removed: usize,
    pub hunks: Vec<Hunk>,
    /// Lines left out, as the diff was long.
    pub cut: bool,
}

impl FileDiff {
    fn value(&self) -> Value {
        json!({
            "path": self.path,
            "old": self.old,
            "state": self.state,
            "binary": self.binary,
            "added": self.added,
            "removed": self.removed,
            "cut": self.cut,
            "hunks": self.hunks.iter().map(|h| json!({
                "at": h.at,
                "context": h.context,
                "lines": h.lines.iter().map(|(kind, old, new, text)| json!([kind.to_string(), old, new, text])).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
        })
    }
}

/// A path as git writes it in a diff: in quotes, with C's escapes, when it
/// has a character that needs one.
fn unquoted(text: &str) -> String {
    let Some(inner) = text.strip_prefix('"').and_then(|t| t.strip_suffix('"')) else { return text.to_string() };
    let mut bytes = Vec::new();
    let mut chars = inner.bytes().peekable();
    while let Some(b) = chars.next() {
        if b != b'\\' {
            bytes.push(b);
            continue;
        }
        match chars.next() {
            Some(b'n') => bytes.push(b'\n'),
            Some(b't') => bytes.push(b'\t'),
            Some(b'r') => bytes.push(b'\r'),
            Some(b'a') => bytes.push(7),
            Some(b'b') => bytes.push(8),
            Some(b'f') => bytes.push(12),
            Some(b'v') => bytes.push(11),
            Some(d @ b'0'..=b'7') => {
                let mut n = u32::from(d - b'0');
                for _ in 0..2 {
                    match chars.peek() {
                        Some(&d @ b'0'..=b'7') => {
                            n = n * 8 + u32::from(d - b'0');
                            chars.next();
                        }
                        _ => break,
                    }
                }
                bytes.push(n as u8);
            }
            Some(other) => bytes.push(other),
            None => {}
        }
    }
    String::from_utf8_lossy(&bytes).to_string()
}

/// `a/x` or `b/x`, as `x`.
fn side(text: &str) -> Option<String> {
    let path = unquoted(text.trim_end_matches('\t'));
    (path != "/dev/null").then(|| path.strip_prefix("a/").or_else(|| path.strip_prefix("b/")).unwrap_or(&path).to_string())
}

/// The path in `diff --git a/x b/x`, for a file with no `---` and `+++`
/// lines to say it: one only binary, or only its mode, changed.
fn header_path(rest: &str) -> String {
    if rest.starts_with('"') {
        if let Some(end) = rest[1..].find("\" ").map(|i| i + 2) {
            return side(rest[end..].trim()).unwrap_or_default();
        }
    }
    let half = rest.len().saturating_sub(5) / 2;
    match (rest.get(2..2 + half), rest.get(half + 5..)) {
        (Some(a), Some(b)) if a == b => a.to_string(),
        _ => rest.rsplit(" b/").next().unwrap_or(rest).to_string(),
    }
}

/// Unified diffs, as `git diff` prints them, file by file and hunk by hunk.
pub fn parse_patch(text: &str, cut: bool) -> Vec<FileDiff> {
    let mut files: Vec<FileDiff> = Vec::new();
    let mut lines: Vec<&str> = text.split('\n').collect();
    // A diff cut short ends in part of a line.
    if cut || lines.last() == Some(&"") {
        lines.pop();
    }
    let (mut old_left, mut new_left) = (0u32, 0u32);
    let (mut old_at, mut new_at) = (0u32, 0u32);
    let mut shown = 0usize;
    let mut minus: Option<String> = None;
    for line in lines {
        let Some(file) = files.last_mut().filter(|_| !line.starts_with("diff --git ")) else {
            if let Some(rest) = line.strip_prefix("diff --git ") {
                files.push(FileDiff { path: header_path(rest), state: "modified", ..FileDiff::default() });
                minus = None;
                (old_left, new_left) = (0, 0);
            }
            continue;
        };
        if old_left > 0 || new_left > 0 || line.starts_with('\\') && !file.hunks.is_empty() {
            let kind = line.chars().next().unwrap_or(' ');
            let text = line.get(1..).unwrap_or("").to_string();
            let numbered = match kind {
                '+' => {
                    new_left = new_left.saturating_sub(1);
                    new_at += 1;
                    file.added += 1;
                    (kind, None, Some(new_at - 1), text)
                }
                '-' => {
                    old_left = old_left.saturating_sub(1);
                    old_at += 1;
                    file.removed += 1;
                    (kind, Some(old_at - 1), None, text)
                }
                '\\' => ('\\', None, None, line.get(2..).unwrap_or("").to_string()),
                _ => {
                    old_left = old_left.saturating_sub(1);
                    new_left = new_left.saturating_sub(1);
                    old_at += 1;
                    new_at += 1;
                    (' ', Some(old_at - 1), Some(new_at - 1), text)
                }
            };
            if shown < SHOWN_LINES {
                if let Some(hunk) = file.hunks.last_mut() {
                    hunk.lines.push(numbered);
                    shown += 1;
                }
            } else {
                file.cut = true;
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("@@ -") {
            let (ranges, context) = rest.split_once(" @@").unwrap_or((rest, ""));
            let mut parts = ranges.split(" +");
            let range = |part: Option<&str>| {
                let part = part.unwrap_or("0");
                let (start, count) = part.split_once(',').unwrap_or((part, "1"));
                (start.parse::<u32>().unwrap_or(0), count.parse::<u32>().unwrap_or(1))
            };
            let ((old_start, old_count), (new_start, new_count)) = (range(parts.next()), range(parts.next()));
            (old_left, new_left, old_at, new_at) = (old_count, new_count, old_start.max(1), new_start.max(1));
            // A side with no lines names the line before where they would be.
            if old_count == 0 {
                old_at = old_start + 1;
            }
            if new_count == 0 {
                new_at = new_start + 1;
            }
            if shown >= SHOWN_LINES {
                file.cut = true;
            } else {
                file.hunks.push(Hunk { at: format!("@@ -{ranges} @@"), context: context.trim().to_string(), lines: Vec::new() });
            }
        } else if line.starts_with("new file mode") {
            file.state = "added";
        } else if line.starts_with("deleted file mode") {
            file.state = "deleted";
        } else if let Some(from) = line.strip_prefix("rename from ").or_else(|| line.strip_prefix("copy from ")) {
            file.old = Some(unquoted(from));
            file.state = if line.starts_with("copy") { "copied" } else { "renamed" };
        } else if let Some(to) = line.strip_prefix("rename to ").or_else(|| line.strip_prefix("copy to ")) {
            file.path = unquoted(to);
        } else if line.starts_with("Binary files ") || line == "GIT binary patch" {
            file.binary = true;
        } else if let Some(from) = line.strip_prefix("--- ") {
            minus = side(from);
        } else if let Some(to) = line.strip_prefix("+++ ") {
            match side(to) {
                Some(path) => file.path = path,
                None => file.path = minus.clone().unwrap_or_else(|| file.path.clone()),
            }
        }
    }
    files
}

/// A new file, not in git yet, as a diff that adds each of its lines.
fn new_file(top: &Path, path: &str) -> FileDiff {
    let mut file = FileDiff { path: path.to_string(), state: "untracked", ..FileDiff::default() };
    let at = top.join(path);
    let Ok(meta) = std::fs::metadata(&at) else { return file };
    if meta.is_dir() || meta.len() > SHOWN_FILE {
        file.cut = true;
        return file;
    }
    let Ok(bytes) = std::fs::read(&at) else { return file };
    if bytes.iter().take(8000).any(|&b| b == 0) {
        file.binary = true;
        return file;
    }
    let text = String::from_utf8_lossy(&bytes);
    let mut lines: Vec<Line> = text.lines().take(SHOWN_LINES).enumerate().map(|(i, l)| ('+', None, Some(i as u32 + 1), l.to_string())).collect();
    file.added = text.lines().count();
    file.cut = file.added > lines.len();
    if !text.is_empty() && !text.ends_with('\n') && !file.cut {
        lines.push(('\\', None, None, "No newline at end of file".to_string()));
    }
    if file.added > 0 {
        file.hunks.push(Hunk { at: format!("@@ -0,0 +1,{} @@", file.added), context: String::new(), lines });
    }
    file
}

const DIFF: [&str; 6] = ["--no-color", "--no-ext-diff", "--no-textconv", "-M", "--src-prefix=a/", "--dst-prefix=b/"];

/// A changed file's diff, against the last commit: what committing it would commit.
pub fn changed(root: &Path, path: &str) -> Value {
    let Some(st) = git_status(root) else { return json!({ "ok": false, "text": "This is not a git repository." }) };
    let Some(change) = st.changes.iter().find(|c| c.path == path) else {
        return json!({ "ok": false, "text": "It has no change any more." });
    };
    let top = PathBuf::from(said(root, &["rev-parse", "--show-toplevel"]).unwrap_or_default());
    let file = if change.state == "untracked" || (st.oid.is_none() && change.state != "deleted") {
        let mut file = new_file(&top, path);
        file.state = change.state;
        file
    } else {
        let mut args: Vec<&str> = vec!["diff", "HEAD"];
        args.extend(DIFF);
        args.extend(["--", path]);
        if let Some(old) = &change.old {
            args.push(old);
        }
        let ran = run_with(&top, &args, Reach::Here, None, PATCH_BYTES, HERE);
        if !ran.ok {
            return json!({ "ok": false, "text": ran.err });
        }
        let mut file = parse_patch(&ran.out, ran.cut).into_iter().next().unwrap_or_else(|| FileDiff { path: path.to_string(), ..FileDiff::default() });
        file.state = change.state;
        file
    };
    json!({ "ok": true, "file": file.value() })
}

// ---------------------------------------------------------------- history

fn is_hash(text: &str) -> bool {
    (4..=64).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_hexdigit())
}

const COMMIT: &str = "%H%x1f%h%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%s%x1f%D";

fn commit_value(line: &str, unpushed: &HashSet<String>) -> Option<Value> {
    let f: Vec<&str> = line.split('\x1f').collect();
    if f.len() < 8 || !is_hash(f[0]) {
        return None;
    }
    let refs: Vec<&str> = f[7].split(", ").map(|r| r.trim_start_matches("HEAD -> ").trim_start_matches("tag: ")).filter(|r| !r.is_empty() && *r != "HEAD" && !r.ends_with("/HEAD")).collect();
    Some(json!({
        "hash": f[0],
        "short": f[1],
        "parents": f[2].split_whitespace().count(),
        "author": f[3],
        "email": f[4],
        "at": f[5].parse::<i64>().ok(),
        "subject": f[6],
        "refs": refs,
        "pushed": !unpushed.contains(f[0]),
    }))
}

/// Commits not on any remote branch.
fn unpushed(root: &Path) -> HashSet<String> {
    said(root, &["rev-list", "-n", "2000", "HEAD", "--not", "--remotes"]).unwrap_or_default().lines().map(str::to_string).collect()
}

/// The branch's commits, newest first, a page at a time.
pub fn log(root: &Path, skip: usize) -> Value {
    if said(root, &["rev-parse", "--verify", "-q", "HEAD"]).is_none() {
        return json!({ "ok": true, "commits": [], "more": false, "remote": false });
    }
    let format = format!("--format={COMMIT}%x1e");
    let (n, skip) = ((PAGE + 1).to_string(), skip.to_string());
    let ran = run(root, &["log", &format, "-n", &n, "--skip", &skip, "HEAD"]);
    if !ran.ok {
        return json!({ "ok": false, "text": ran.err });
    }
    let unpushed = unpushed(root);
    let mut commits: Vec<Value> = ran.out.split('\x1e').filter_map(|r| commit_value(r.trim_start_matches('\n'), &unpushed)).collect();
    let more = commits.len() > PAGE;
    commits.truncate(PAGE);
    let remote = said(root, &["remote"]).is_some_and(|r| !r.trim().is_empty());
    json!({ "ok": true, "commits": commits, "more": more, "remote": remote })
}

/// A commit, its message, and what it changed against its first parent.
pub fn shown(root: &Path, hash: &str) -> Value {
    if !is_hash(hash) {
        return json!({ "ok": false, "text": "That is not a commit's hash." });
    }
    let format = format!("--format={COMMIT}%x1f%b");
    let Some(meta) = said(root, &["show", "-s", &format, hash, "--"]) else {
        return json!({ "ok": false, "text": "There is no such commit here." });
    };
    let Some(mut commit) = commit_value(&meta, &unpushed(root)) else {
        return json!({ "ok": false, "text": "There is no such commit here." });
    };
    let full = commit["hash"].as_str().unwrap_or(hash).to_string();
    commit["body"] = json!(meta.split('\x1f').nth(8).unwrap_or("").trim());
    let parent = said(root, &["rev-parse", &format!("{full}^1")]);
    let mut args: Vec<&str> = match &parent {
        Some(parent) => vec!["diff", parent, &full],
        None => vec!["diff-tree", "-p", "-r", "--root", "--no-commit-id", &full],
    };
    args.extend(DIFF);
    let ran = run(root, &args);
    if !ran.ok {
        return json!({ "ok": false, "text": ran.err });
    }
    commit["head"] = json!(said(root, &["rev-parse", "HEAD"]).as_deref() == Some(full.as_str()));
    let files: Vec<Value> = parse_patch(&ran.out, ran.cut).iter().map(FileDiff::value).collect();
    json!({ "ok": true, "commit": commit, "files": files, "cut": ran.cut })
}

// ---------------------------------------------------------------- doing

/// The last lines of what git said, without its hints.
fn trouble(ran: &Ran) -> String {
    let text = if ran.err.is_empty() { ran.out.trim() } else { ran.err.as_str() };
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("hint:")).collect();
    let said = lines[lines.len().saturating_sub(4)..].join(" ");
    if said.is_empty() { "Git did not say why.".to_string() } else { said }
}

/// Why a push, pull or fetch failed, in words that say what to do.
fn network_trouble(ran: &Ran, what: &str) -> String {
    let all = format!("{}\n{}", ran.err, ran.out);
    let has = |words: &[&str]| words.iter().any(|w| all.contains(w));
    if has(&["terminal prompts disabled", "could not read Username", "could not read Password", "Authentication failed", "Permission denied (publickey", "Host key verification failed", "Invalid username or password"]) {
        return format!("Git could not sign in to the remote, and the console never asks for a password or a passphrase. {what} once in a terminal, where git can ask, or set up a credential helper, `gh auth setup-git`, or an SSH key in your agent; then try again here.");
    }
    if has(&["Could not resolve host", "unable to access", "Connection timed out", "Network is unreachable", "Could not read from remote repository"]) {
        return format!("The remote could not be reached: {}", trouble(ran));
    }
    trouble(ran)
}

fn ok(text: String) -> Result<String, String> {
    Ok(text)
}

fn text<'a>(body: &'a Value, key: &str) -> &'a str {
    body.get(key).and_then(Value::as_str).unwrap_or("")
}

/// Something begun in a terminal stands in the way.
fn not_under_way(root: &Path) -> Result<(), String> {
    match under_way(root) {
        Some(what) => Err(format!("A {what} is under way in this repository. Finish it, or abort it, in a terminal (`git status` says how), then come back.")),
        None => Ok(()),
    }
}

/// Do one of the things the page does. What it says when done, or why not.
pub fn act(root: &Path, action: &str, body: &Value) -> Result<String, String> {
    if !installed() {
        return Err("Git is not installed on this computer.".to_string());
    }
    if action == "init" {
        return init(root);
    }
    if said(root, &["rev-parse", "--is-inside-work-tree"]).as_deref() != Some("true") {
        return Err("This is not a git repository yet.".to_string());
    }
    match action {
        "identity" => identity(root, body),
        "remote" => remote(root, text(body, "url")),
        "commit" => commit(root, body),
        "push" => push(root),
        "pull" => pull(root),
        "fetch" => fetch(root),
        "switch" => switch(root, text(body, "name")),
        "branch" => branch(root, text(body, "name")),
        "revert" => revert(root, text(body, "hash")),
        "undo" => undo(root, text(body, "hash")),
        "discard" => discard(root, body),
        _ => Err("That is not something Git does here.".to_string()),
    }
}

fn init(root: &Path) -> Result<String, String> {
    if said(root, &["rev-parse", "--is-inside-work-tree"]).as_deref() == Some("true") {
        return Err("It is a git repository already.".to_string());
    }
    let ran = run(root, &["init", "-q"]);
    if !ran.ok {
        return Err(trouble(&ran));
    }
    // Git's own first branch is `master` unless the computer says otherwise.
    if config(root, "init.defaultBranch").is_none() {
        let _ = run(root, &["symbolic-ref", "HEAD", "refs/heads/main"]);
    }
    let branch = said(root, &["symbolic-ref", "--short", "HEAD"]).unwrap_or_else(|| "main".to_string());
    ok(format!("This folder is a git repository now, on `{branch}`. Commit the app to start its history."))
}

fn identity(root: &Path, body: &Value) -> Result<String, String> {
    let (name, email) = (text(body, "name").trim(), text(body, "email").trim());
    if name.is_empty() || name.len() > 120 || name.contains(['\n', '\r', '<', '>']) {
        return Err("Give a name to sign commits with: as others should read it.".to_string());
    }
    if !email.contains('@') || email.len() > 200 || email.contains(['\n', '\r', ' ', '<', '>']) {
        return Err("Give an email address to sign commits with.".to_string());
    }
    let every = body.get("global").and_then(Value::as_bool).unwrap_or(false);
    for (key, value) in [("user.name", name), ("user.email", email)] {
        let args: Vec<&str> = if every { vec!["config", "--global", key, value] } else { vec!["config", key, value] };
        let ran = run(root, &args);
        if !ran.ok {
            return Err(trouble(&ran));
        }
    }
    ok(if every { format!("Commits on this computer are signed {name} <{email}>.") } else { format!("Commits in this repository are signed {name} <{email}>.") })
}

fn remote(root: &Path, url: &str) -> Result<String, String> {
    let url = url.trim();
    if url.is_empty() || url.starts_with('-') || url.len() > 500 || url.chars().any(char::is_whitespace) {
        return Err("Give the repository’s address, as its page offers it to clone: `git@github.com:you/app.git` or `https://github.com/you/app.git`.".to_string());
    }
    if said(root, &["remote"]).is_some_and(|r| r.lines().any(|l| l == "origin")) {
        return Err("This repository has an `origin` already. `git remote set-url origin <address>` in a terminal changes it.".to_string());
    }
    let ran = run(root, &["remote", "add", "origin", url]);
    if !ran.ok {
        return Err(trouble(&ran));
    }
    ok(match crate::deploy::repository_of(url) {
        Some((_, repository)) => format!("`origin` is {repository} now. Push to put the app there."),
        None => "`origin` is set. Push to put the app there.".to_string(),
    })
}

/// The paths asked for, each one changed now.
fn chosen(st: &Status, body: &Value) -> Result<Vec<Change>, String> {
    let asked: HashSet<&str> = body.get("paths").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
    let every = body.get("all").and_then(Value::as_bool).unwrap_or(false);
    let picked: Vec<Change> = st.changes.iter().filter(|c| every || asked.contains(c.path.as_str())).cloned().collect();
    if picked.is_empty() {
        return Err(if st.changes.is_empty() { "Nothing has changed since the last commit.".to_string() } else { "None of the files chosen has a change any more.".to_string() });
    }
    if let Some(c) = picked.iter().find(|c| c.state == "conflicted") {
        return Err(format!("`{}` has a conflict to settle first, in an editor or a terminal.", c.path));
    }
    Ok(picked)
}

/// Paths for git on its standard input, each ended with a NUL.
fn pathspec<'a>(paths: impl Iterator<Item = &'a str>) -> Vec<u8> {
    let mut bytes = Vec::new();
    for path in paths {
        bytes.extend_from_slice(path.as_bytes());
        bytes.push(0);
    }
    bytes
}

fn commit(root: &Path, body: &Value) -> Result<String, String> {
    let summary = text(body, "summary").trim();
    if summary.is_empty() {
        return Err("Say what the commit does first, in a line.".to_string());
    }
    if summary.contains('\n') || summary.len() > 300 {
        return Err("The summary is a line: put the rest in the description.".to_string());
    }
    let description = text(body, "description").trim();
    let message = if description.is_empty() { summary.to_string() } else { format!("{summary}\n\n{description}") };
    not_under_way(root)?;
    if config(root, "user.name").is_none() || config(root, "user.email").is_none() {
        return Err("Git does not know who is committing yet: set a name and email first.".to_string());
    }
    let st = git_status(root).ok_or("Git could not read the repository.")?;
    let picked = chosen(&st, body)?;
    let top = PathBuf::from(said(root, &["rev-parse", "--show-toplevel"]).unwrap_or_default());
    let every = picked.len() == st.changes.len();
    let ran = if every {
        let added = run(&top, &["add", "-A"]);
        if !added.ok {
            return Err(trouble(&added));
        }
        run_with(&top, &["commit", "-q", "-m", &message], Reach::Here, None, 1 << 20, HOOKS)
    } else {
        // Only what was chosen: anything else staged stays staged, and out of it.
        let added = run_with(&top, &["add", "-A", "--pathspec-from-file=-", "--pathspec-file-nul"], Reach::Here, Some(&pathspec(picked.iter().map(|c| c.path.as_str()))), 1 << 20, HERE);
        if !added.ok {
            return Err(trouble(&added));
        }
        let all = pathspec(picked.iter().flat_map(|c| std::iter::once(c.path.as_str()).chain(c.old.as_deref())));
        run_with(&top, &["commit", "-q", "-m", &message, "--pathspec-from-file=-", "--pathspec-file-nul"], Reach::Here, Some(&all), 1 << 20, HOOKS)
    };
    if !ran.ok {
        return Err(trouble(&ran));
    }
    let short = said(root, &["log", "-1", "--format=%h"]).unwrap_or_default();
    let branch = st.branch.unwrap_or_else(|| "HEAD".to_string());
    ok(format!("Committed `{short}` to `{branch}`: {}.", plural(picked.len(), "file", "files")))
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn push(root: &Path) -> Result<String, String> {
    let st = git_status(root).ok_or("Git could not read the repository.")?;
    let Some(branch) = st.branch.clone() else { return Err("No branch is checked out: switch to one first.".to_string()) };
    if st.oid.is_none() {
        return Err("There is nothing to push yet: commit first.".to_string());
    }
    let has_origin = said(root, &["remote"]).is_some_and(|r| r.lines().any(|l| l == "origin"));
    let ran = match &st.upstream {
        Some(_) => run_with(root, &["push"], Reach::Network, None, 1 << 20, NETWORK),
        None if has_origin => run_with(root, &["push", "-u", "origin", &branch], Reach::Network, None, 1 << 20, NETWORK),
        None => return Err("This repository has nowhere to push to: add its `origin` first.".to_string()),
    };
    if !ran.ok {
        let all = format!("{}\n{}", ran.err, ran.out);
        if all.contains("[rejected]") || all.contains("non-fast-forward") || all.contains("fetch first") {
            let upstream = st.upstream.unwrap_or_else(|| format!("origin/{branch}"));
            return Err(format!("`{upstream}` has commits this branch does not. Pull them first, then push."));
        }
        return Err(network_trouble(&ran, "Push"));
    }
    ok(match st.upstream {
        Some(upstream) => format!("Pushed `{branch}` to `{upstream}`."),
        None => format!("Pushed `{branch}` to `origin`, which it follows now."),
    })
}

fn pull(root: &Path) -> Result<String, String> {
    not_under_way(root)?;
    let st = git_status(root).ok_or("Git could not read the repository.")?;
    let Some(upstream) = st.upstream else {
        return Err("This branch follows no branch on a remote yet, so there is nothing to pull: push it first.".to_string());
    };
    let before = st.oid.clone();
    let ran = run_with(root, &["pull", "--ff-only", "--no-rebase"], Reach::Network, None, 1 << 20, NETWORK);
    if !ran.ok {
        let all = format!("{}\n{}", ran.err, ran.out);
        if all.contains("Not possible to fast-forward") || all.contains("diverging") || all.contains("Diverging") {
            return Err(format!("This branch and `{upstream}` have each moved on. Pull in a terminal, merging or rebasing as you choose: `git pull --no-rebase` or `git pull --rebase`."));
        }
        if all.contains("would be overwritten") {
            return Err("Some files changed here are changed by what would be pulled too. Commit them first, or put them back, then pull.".to_string());
        }
        return Err(network_trouble(&ran, "Pull"));
    }
    let after = said(root, &["rev-parse", "HEAD"]);
    if before == after {
        return ok(format!("Up to date with `{upstream}` already."));
    }
    let count = match (&before, &after) {
        (Some(b), Some(a)) => said(root, &["rev-list", "--count", &format!("{b}..{a}")]).and_then(|n| n.parse::<usize>().ok()).unwrap_or(0),
        _ => 0,
    };
    ok(format!("Pulled {} from `{upstream}`.", plural(count, "commit", "commits")))
}

fn fetch(root: &Path) -> Result<String, String> {
    if said(root, &["remote"]).is_none_or(|r| r.trim().is_empty()) {
        return Err("This repository has no remote to fetch from yet.".to_string());
    }
    let ran = run_with(root, &["fetch", "--prune"], Reach::Network, None, 1 << 20, NETWORK);
    if !ran.ok {
        return Err(network_trouble(&ran, "Fetch"));
    }
    let st = git_status(root).ok_or("Git could not read the repository.")?;
    ok(match (st.upstream, st.behind) {
        (Some(upstream), 0) => format!("Fetched. `{upstream}` has nothing new."),
        (Some(upstream), n) => format!("Fetched. `{upstream}` has {} to pull.", plural(n, "commit", "commits")),
        (None, _) => "Fetched.".to_string(),
    })
}

fn switch(root: &Path, name: &str) -> Result<String, String> {
    not_under_way(root)?;
    let st = git_status(root).ok_or("Git could not read the repository.")?;
    let (local, others) = branches(root, st.branch.as_deref());
    let here = local.iter().any(|b| b["name"] == name);
    if name.is_empty() || name.starts_with('-') || (!here && !others.iter().any(|o| o == name)) {
        return Err(format!("There is no branch `{name}` here or on `origin`."));
    }
    if st.branch.as_deref() == Some(name) {
        return ok(format!("`{name}` is checked out already."));
    }
    let ran = run(root, &["switch", name]);
    if !ran.ok {
        if ran.err.contains("would be overwritten") {
            return Err(format!("Files changed here would be overwritten by `{name}`'s. Commit them first, or put them back, then switch."));
        }
        return Err(trouble(&ran));
    }
    ok(if here { format!("Switched to `{name}`.") } else { format!("Switched to `{name}`, made here from `origin/{name}`, which it follows.") })
}

fn branch(root: &Path, name: &str) -> Result<String, String> {
    not_under_way(root)?;
    let name = name.trim();
    let good = !name.is_empty() && !name.starts_with('-') && run(root, &["check-ref-format", "--branch", name]).ok;
    if !good {
        return Err(format!("`{name}` cannot be a branch's name: use letters, digits, `-`, `_` and `/`, with no spaces."));
    }
    if said(root, &["rev-parse", "--verify", "-q", &format!("refs/heads/{name}")]).is_some() {
        return Err(format!("There is a branch `{name}` already: switch to it instead."));
    }
    let ran = run(root, &["switch", "-c", name]);
    if !ran.ok {
        return Err(trouble(&ran));
    }
    ok(format!("Made `{name}` and switched to it. What has changed here came along, not committed."))
}

fn revert(root: &Path, hash: &str) -> Result<String, String> {
    not_under_way(root)?;
    if !is_hash(hash) {
        return Err("That is not a commit's hash.".to_string());
    }
    let parents = said(root, &["rev-list", "--parents", "-n", "1", hash]).map(|l| l.split_whitespace().count().saturating_sub(1)).ok_or("There is no such commit here.")?;
    let short: String = hash.chars().take(7).collect();
    if parents == 0 {
        return Err("The first commit is not reverted: it would take away everything.".to_string());
    }
    if parents > 1 {
        return Err(format!("`{short}` is a merge. Revert it in a terminal, saying which side to keep: `git revert -m 1 {short}`."));
    }
    if config(root, "user.name").is_none() || config(root, "user.email").is_none() {
        return Err("Git does not know who is committing yet: set a name and email first.".to_string());
    }
    let ran = run_with(root, &["revert", "--no-edit", hash], Reach::Here, None, 1 << 20, HOOKS);
    if !ran.ok {
        // Half done is not left behind: the repository is as it was.
        let reverting = under_way(root) == Some("revert");
        if reverting {
            let _ = run(root, &["revert", "--abort"]);
            return Err(format!("`{short}` could not be reverted cleanly: what came after it changed the same lines. Nothing was changed. `git revert {short}` in a terminal shows where, to settle by hand."));
        }
        if ran.err.contains("would be overwritten") {
            return Err(format!("Files `{short}` changed have changes here not committed. Commit them first, or put them back, then revert."));
        }
        return Err(trouble(&ran));
    }
    let new = said(root, &["log", "-1", "--format=%h"]).unwrap_or_default();
    ok(format!("Reverted `{short}` with a new commit, `{new}`, which undoes it. Push to send it."))
}

/// The latest commit, not pushed, taken back: its changes are as they were before it.
fn undo(root: &Path, hash: &str) -> Result<String, String> {
    not_under_way(root)?;
    let head = said(root, &["rev-parse", "HEAD"]).ok_or("There is no commit to undo.")?;
    if !is_hash(hash) || head != hash {
        return Err("That is not the latest commit any more.".to_string());
    }
    if !unpushed(root).contains(&head) {
        return Err("It is pushed already, so others may have it: revert it instead, which adds a commit that undoes it.".to_string());
    }
    let parents = said(root, &["rev-list", "--parents", "-n", "1", &head]).map(|l| l.split_whitespace().count().saturating_sub(1)).unwrap_or(0);
    if parents != 1 {
        return Err(if parents == 0 { "The first commit is not undone here.".to_string() } else { "A merge is not undone here.".to_string() });
    }
    let subject = said(root, &["log", "-1", "--format=%s"]).unwrap_or_default();
    let ran = run(root, &["reset", "--soft", "HEAD~1"]);
    if !ran.ok {
        return Err(trouble(&ran));
    }
    ok(format!("Undid “{subject}”. Its changes are back in Changes, as they were before it."))
}

/// Put files back as the last commit has them; a new one is deleted.
fn discard(root: &Path, body: &Value) -> Result<String, String> {
    not_under_way(root)?;
    let st = git_status(root).ok_or("Git could not read the repository.")?;
    let picked = chosen(&st, body)?;
    let top = PathBuf::from(said(root, &["rev-parse", "--show-toplevel"]).unwrap_or_default());
    let mut restore: Vec<&str> = Vec::new();
    let mut unstage: Vec<&str> = Vec::new();
    let mut delete: Vec<&str> = Vec::new();
    for c in &picked {
        match c.state {
            "untracked" => delete.push(&c.path),
            "added" | "copied" => {
                unstage.push(&c.path);
                delete.push(&c.path);
            }
            "renamed" => {
                unstage.push(&c.path);
                delete.push(&c.path);
                if let Some(old) = &c.old {
                    restore.push(old);
                }
            }
            _ if st.oid.is_none() => {
                unstage.push(&c.path);
                delete.push(&c.path);
            }
            _ => restore.push(&c.path),
        }
    }
    if !unstage.is_empty() {
        let ran = run_with(&top, &["rm", "-q", "--cached", "--ignore-unmatch", "-r", "--pathspec-from-file=-", "--pathspec-file-nul"], Reach::Here, Some(&pathspec(unstage.into_iter())), 1 << 20, HERE);
        if !ran.ok {
            return Err(trouble(&ran));
        }
    }
    if !restore.is_empty() {
        let ran = run_with(&top, &["restore", "--source=HEAD", "--staged", "--worktree", "--pathspec-from-file=-", "--pathspec-file-nul"], Reach::Here, Some(&pathspec(restore.into_iter())), 1 << 20, HERE);
        if !ran.ok {
            return Err(trouble(&ran));
        }
    }
    for path in delete {
        let at = top.join(path);
        // Only a file in the repository, as git listed it.
        if at.starts_with(&top) && !path.split(['/', '\\']).any(|p| p == "..") && at.is_file() {
            std::fs::remove_file(&at).map_err(|e| format!("`{path}` could not be deleted: {e}."))?;
        }
    }
    ok(format!("Put back {} as the last commit has {}.", plural(picked.len(), "file", "files"), if picked.len() == 1 { "it" } else { "them" }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_reads_branch_and_every_kind_of_change() {
        let text = [
            "# branch.oid 1f2b6007dfdcdaf747a4354d29fafbcfde8d410e",
            "# branch.head main",
            "# branch.upstream origin/main",
            "# branch.ab +2 -1",
            "1 .M N... 100644 100644 100644 aaa aaa app/Models/Order.php",
            "1 A. N... 000000 100644 100644 000 bbb new file.txt",
            "1 .D N... 100644 100644 000000 ccc ccc gone.txt",
            "2 R. N... 100644 100644 100644 ddd ddd R100 after name.txt",
            "before name.txt",
            "u UU N... 100644 100644 100644 100644 e1 e2 e3 both.txt",
            "? draft [1].md",
            "",
        ]
        .join("\0");
        let st = parse_status(&text);
        assert_eq!(st.oid.as_deref(), Some("1f2b6007dfdcdaf747a4354d29fafbcfde8d410e"));
        assert_eq!((st.branch.as_deref(), st.upstream.as_deref(), st.ahead, st.behind), (Some("main"), Some("origin/main"), 2, 1));
        let got: Vec<(&str, Option<&str>, &str, bool, bool)> = st.changes.iter().map(|c| (c.path.as_str(), c.old.as_deref(), c.state, c.staged, c.unstaged)).collect();
        assert_eq!(
            got,
            vec![
                ("app/Models/Order.php", None, "modified", false, true),
                ("new file.txt", None, "added", true, false),
                ("gone.txt", None, "deleted", false, true),
                ("after name.txt", Some("before name.txt"), "renamed", true, false),
                ("both.txt", None, "conflicted", true, true),
                ("draft [1].md", None, "untracked", false, true),
            ]
        );
    }

    #[test]
    fn status_of_a_branch_with_no_commit_or_none_checked_out() {
        let st = parse_status("# branch.oid (initial)\0# branch.head main\0? a.txt\0");
        assert_eq!((st.oid, st.branch.as_deref(), st.changes.len()), (None, Some("main"), 1));
        let st = parse_status("# branch.oid 1f2b6007\0# branch.head (detached)\0");
        assert_eq!((st.oid.as_deref(), st.branch), (Some("1f2b6007"), None));
    }

    #[test]
    fn a_patch_is_read_file_by_file_with_its_line_numbers() {
        let patch = "diff --git a/src/app.rs b/src/app.rs
index 1111111..2222222 100644
--- a/src/app.rs
+++ b/src/app.rs
@@ -1,4 +1,4 @@ fn main() {
 one
-two
+two, changed
+and three
--- not a header, a line taken out
 four
\\ No newline at end of file
@@ -10,0 +12,1 @@
+twelve
diff --git a/old name.txt b/new name.txt
similarity index 90%
rename from old name.txt
rename to new name.txt
diff --git a/logo.png b/logo.png
new file mode 100644
Binary files /dev/null and b/logo.png differ
diff --git a/gone.txt b/gone.txt
deleted file mode 100644
--- a/gone.txt
+++ /dev/null
@@ -1 +0,0 @@
-bye
diff --git \"a/tab\\there.txt\" \"b/tab\\there.txt\"
--- \"a/tab\\there.txt\"
+++ \"b/tab\\there.txt\"
@@ -1 +1 @@
-a
+b
";
        let files = parse_patch(patch, false);
        assert_eq!(files.len(), 5);
        let app = &files[0];
        assert_eq!((app.path.as_str(), app.state, app.added, app.removed), ("src/app.rs", "modified", 3, 2));
        assert_eq!(app.hunks[0].context, "fn main() {");
        let lines = &app.hunks[0].lines;
        assert_eq!(lines[0], (' ', Some(1), Some(1), "one".to_string()));
        assert_eq!(lines[1], ('-', Some(2), None, "two".to_string()));
        assert_eq!(lines[3], ('+', None, Some(3), "and three".to_string()));
        assert_eq!(lines[4], ('-', Some(3), None, "-- not a header, a line taken out".to_string()));
        assert_eq!(lines[5], (' ', Some(4), Some(4), "four".to_string()));
        assert_eq!(lines[6], ('\\', None, None, "No newline at end of file".to_string()));
        assert_eq!(app.hunks[1].lines, vec![('+', None, Some(12), "twelve".to_string())]);
        assert_eq!((files[1].path.as_str(), files[1].old.as_deref(), files[1].state), ("new name.txt", Some("old name.txt"), "renamed"));
        assert_eq!((files[2].path.as_str(), files[2].state, files[2].binary), ("logo.png", "added", true));
        assert_eq!((files[3].path.as_str(), files[3].state, files[3].removed), ("gone.txt", "deleted", 1));
        assert_eq!(files[4].path, "tab\there.txt");
    }

    #[test]
    fn a_patch_cut_short_drops_its_last_part_line() {
        let files = parse_patch("diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -1,2 +1,2 @@\n-x\n+y\n z", true);
        assert_eq!(files[0].hunks[0].lines.len(), 2);
    }

    #[test]
    fn paths_in_quotes_are_read_with_their_escapes() {
        assert_eq!(unquoted("\"a/caf\\303\\251.txt\""), "a/café.txt");
        assert_eq!(unquoted("\"a/say \\\"hi\\\".txt\""), "a/say \"hi\".txt");
        assert_eq!(unquoted("plain name.txt"), "plain name.txt");
        assert_eq!(header_path("a/with space.txt b/with space.txt"), "with space.txt");
    }

    /// A repository of its own, out of any other.
    fn repo() -> (PathBuf, impl Fn(&[&str]) -> String) {
        let dir = std::env::temp_dir().join(format!("highlevel-git-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir_all(&dir).unwrap();
        let at = dir.clone();
        let git = move |args: &[&str]| {
            let out = Command::new("git").args(args).current_dir(&at).env("GIT_CEILING_DIRECTORIES", at.parent().unwrap()).output().unwrap();
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        (dir, git)
    }

    #[test]
    fn commit_only_what_is_chosen_then_undo_and_revert() {
        if !installed() {
            return;
        }
        let (dir, git) = repo();
        assert_eq!(act(&dir, "init", &Value::Null).map(|t| t.contains("`main`")), Ok(true));
        act(&dir, "identity", &json!({ "name": "Ada", "email": "ada@example.com" })).unwrap();
        std::fs::write(dir.join("a.txt"), "a\n").unwrap();
        std::fs::write(dir.join("b [draft].txt"), "b\n").unwrap();
        assert_eq!(status(&dir)["files"].as_array().map(Vec::len), Some(2));
        let said = act(&dir, "commit", &json!({ "summary": "First", "paths": ["b [draft].txt"] })).unwrap();
        assert!(said.contains("1 file"), "{said}");
        assert_eq!(git(&["show", "--name-only", "--format=", "HEAD"]), "b [draft].txt");
        // A diff of a file new to git, then of one changed.
        let diff = changed(&dir, "a.txt");
        assert_eq!(diff["file"]["state"], "untracked");
        assert_eq!(diff["file"]["hunks"][0]["lines"][0], json!(["+", null, 1, "a"]));
        std::fs::write(dir.join("b [draft].txt"), "b\nmore\n").unwrap();
        let diff = changed(&dir, "b [draft].txt");
        assert_eq!(diff["file"]["added"], 1, "{diff}");
        act(&dir, "commit", &json!({ "summary": "Second", "all": true })).unwrap();
        assert_eq!(git(&["status", "--porcelain"]), "");
        let history = log(&dir, 0);
        assert_eq!(history["commits"].as_array().map(Vec::len), Some(2));
        assert_eq!(history["commits"][0]["subject"], "Second");
        let head = history["commits"][0]["hash"].as_str().unwrap().to_string();
        let seen = shown(&dir, &head);
        assert_eq!(seen["files"].as_array().map(Vec::len), Some(2), "{seen}");
        // Not pushed: undone, its changes are back.
        act(&dir, "undo", &json!({ "hash": head })).unwrap();
        assert_eq!(git(&["log", "--format=%s"]), "First");
        assert_eq!(status(&dir)["files"].as_array().map(Vec::len), Some(2));
        act(&dir, "commit", &json!({ "summary": "Second again", "all": true })).unwrap();
        let first = git(&["rev-list", "--max-parents=0", "HEAD"]);
        assert!(act(&dir, "revert", &json!({ "hash": first })).unwrap_err().contains("first commit"));
        let second = git(&["rev-parse", "HEAD"]);
        act(&dir, "revert", &json!({ "hash": second })).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("b [draft].txt")).unwrap(), "b\n");
        assert!(!dir.join("a.txt").exists());
        // Put back: a change, and a new file.
        std::fs::write(dir.join("b [draft].txt"), "changed\n").unwrap();
        std::fs::write(dir.join("new.txt"), "new\n").unwrap();
        act(&dir, "discard", &json!({ "all": true })).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("b [draft].txt")).unwrap(), "b\n");
        assert!(!dir.join("new.txt").exists());
        // Branches: made, refused, switched.
        act(&dir, "branch", &json!({ "name": "feature/orders" })).unwrap();
        assert!(act(&dir, "branch", &json!({ "name": "no spaces here" })).is_err());
        assert!(act(&dir, "switch", &json!({ "name": "--orphan" })).is_err());
        act(&dir, "switch", &json!({ "name": "main" })).unwrap();
        assert_eq!(git(&["branch", "--show-current"]), "main");
        // Nowhere to push.
        assert!(act(&dir, "push", &Value::Null).unwrap_err().contains("origin"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
