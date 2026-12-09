//! The console's "Make the app": `highlevel new` run in the console's folder,
//! as a child whose output the console shows line by line as it comes. It is
//! the same command a person runs in a terminal, with the same steps, so a
//! run stopped or failed here is carried on by the next one, here or there.

use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard};

/// The most lines kept: what came first goes, and the end is what counts.
const KEPT: usize = 5000;

#[derive(Default)]
struct Inner {
    child: Option<Child>,
    /// The command line, as a person would type it in the folder.
    command: String,
    lines: Vec<String>,
    /// How many lines were let go of from the front.
    dropped: usize,
    /// Counts the runs, so that the end of an old one is not taken for this one's.
    run: u64,
    /// How the last run ended, once it has.
    ok: Option<bool>,
    /// Whether Stop was asked for: a second Stop ends it outright.
    stopping: bool,
}

pub struct Make {
    root: PathBuf,
    inner: Mutex<Inner>,
}

/// The flags `new` is given, from the entries in the folder: pages only
/// where the entries have them, and the first admin's email where given.
pub fn args(root: &Path, admin: Option<&str>) -> Vec<String> {
    let mut out = vec!["new".to_string()];
    if root.join(crate::project::DIR).join("app.json").is_file() && !root.join(crate::project::DIR).join("ui.json").is_file() {
        out.push("--no-pages".to_string());
    }
    if let Some(email) = admin.map(str::trim).filter(|e| !e.is_empty()) {
        out.extend(["--admin".to_string(), email.to_string()]);
    }
    out
}

/// A line as the console shows it: what a terminal would leave of it, with
/// colours and the progress drawn over itself taken out.
fn plain(line: &str) -> String {
    let line = line.rsplit('\r').find(|part| !part.is_empty()).unwrap_or("");
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            // An escape sequence: CSI (ESC [ … letter) or a single character after ESC.
            if chars.peek() == Some(&'[') {
                chars.next();
                for c in chars.by_ref() {
                    if c.is_ascii_alphabetic() || c == '~' {
                        break;
                    }
                }
            } else {
                chars.next();
            }
        } else if c != '\u{7}' {
            out.push(c);
        }
    }
    out
}

impl Make {
    pub fn new(root: &Path) -> Arc<Make> {
        Arc::new(Make { root: root.to_path_buf(), inner: Mutex::new(Inner::default()) })
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn running(&self) -> bool {
        self.inner().child.is_some()
    }

    /// The lines since `after`, counted from the first line of the run, and
    /// how the run stands.
    pub fn status(&self, after: usize) -> Value {
        let inner = self.inner();
        let from = after.saturating_sub(inner.dropped).min(inner.lines.len());
        json!({
            "running": inner.child.is_some(),
            "ok": inner.ok,
            "command": inner.command,
            "lines": inner.lines[from..],
            "next": inner.dropped + inner.lines.len(),
            "run": inner.run,
            // Stop was asked for: once the run has ended, it ended for that.
            "stopping": inner.stopping,
        })
    }

    /// Start `highlevel new` in the folder.
    pub fn start(self: &Arc<Self>, admin: Option<&str>) -> Result<(), String> {
        let inner = self.inner();
        if inner.child.is_some() {
            return Err("The app is being made already.".to_string());
        }
        if let Some(email) = admin.map(str::trim).filter(|e| !e.is_empty() && !crate::dry::users::is_email(e)) {
            return Err(format!("`{email}` is not an email address."));
        }
        drop(inner);
        let exe = std::env::current_exe().map_err(|e| format!("cannot find highlevel itself: {e}"))?;
        let args = args(&self.root, admin);
        let mut command = Command::new(exe);
        command.arg("-C").arg(&self.root).args(&args).current_dir(&self.root);
        self.spawn(command, format!("highlevel {}", args.join(" ")), "`highlevel new`")
    }

    /// Run a command, its output shown line by line as it comes. `shown` is
    /// the command as a person would type it; `named` names it in a refusal.
    pub fn spawn(self: &Arc<Self>, mut command: Command, shown: String, named: &str) -> Result<(), String> {
        let mut inner = self.inner();
        if inner.child.is_some() {
            return Err(format!("{named} is running already."));
        }
        // Where the tools Setup installs are found, whether or not this console's own PATH has them yet.
        command.env("PATH", crate::setup::path());
        command.env("NO_COLOR", "1").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        // A group of its own: Stop reaches the step's own program, Composer or npm, too.
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        let mut child = command.spawn().map_err(|e| format!("cannot start {named}: {e}"))?;
        let (out, err) = (child.stdout.take(), child.stderr.take());
        inner.run += 1;
        let run = inner.run;
        inner.command = shown;
        inner.lines = vec![format!("$ {}", inner.command)];
        inner.dropped = 0;
        inner.ok = None;
        inner.stopping = false;
        inner.child = Some(child);
        drop(inner);

        // Both streams, as they come, into the one log.
        let reader = |stream: Option<Box<dyn Read + Send>>| {
            let make = self.clone();
            std::thread::spawn(move || {
                let Some(stream) = stream else { return };
                for line in BufReader::new(stream).split(b'\n').map_while(Result::ok) {
                    let mut inner = make.inner();
                    if inner.run != run {
                        return;
                    }
                    inner.lines.push(plain(&String::from_utf8_lossy(&line)));
                    if inner.lines.len() > KEPT {
                        let extra = inner.lines.len() - KEPT;
                        inner.lines.drain(..extra);
                        inner.dropped += extra;
                    }
                }
            })
        };
        let readers = [reader(out.map(|o| Box::new(o) as Box<dyn Read + Send>)), reader(err.map(|e| Box::new(e) as Box<dyn Read + Send>))];
        let make = self.clone();
        std::thread::spawn(move || {
            for reader in readers {
                let _ = reader.join();
            }
            let mut inner = make.inner();
            if inner.run != run {
                return;
            }
            let status = inner.child.take().and_then(|mut child| child.wait().ok());
            // Ended by a signal before it could say so itself.
            if status.is_some_and(|s| s.code().is_none()) {
                inner.lines.push("Stopped before it finished.".to_string());
            }
            inner.ok = Some(status.is_some_and(|s| s.success()));
        });
        Ok(())
    }

    /// Stop the run as Ctrl-C would: `new` ends the step it is on, and the
    /// next run carries on from it. Asked again, it ends it outright.
    pub fn stop(&self) {
        let mut inner = self.inner();
        let again = inner.stopping;
        inner.stopping = true;
        let Some(child) = inner.child.as_mut() else { return };
        #[cfg(unix)]
        if let Ok(group) = i32::try_from(child.id()) {
            let signal = if again { libc::SIGKILL } else { libc::SIGTERM };
            // SAFETY: `kill` takes plain integers and has no memory effects here. The
            // target is the process group this program created for the child.
            unsafe {
                libc::kill(-group, signal);
            }
            return;
        }
        // Elsewhere there is no gentler signal: the first stop ends the tree outright.
        #[cfg(not(unix))]
        let _ = again;
        end_tree(child);
    }

    pub fn shutdown(&self) {
        self.stop();
    }
}

/// End a process and every process it started. On Windows, ending the
/// process alone leaves what it started running (Composer under a script,
/// npm's node), so `taskkill /T` ends the tree; elsewhere the callers reach
/// the tree through its process group, and this ends the process itself.
pub fn end_tree(child: &mut std::process::Child) {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("taskkill")
            .args(["/T", "/F", "/PID", &child.id().to_string()])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
    let _ = child.kill();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_shown_as_a_terminal_leaves_it() {
        assert_eq!(plain("\u{1b}[32mDone\u{1b}[0m in 3s"), "Done in 3s");
        assert_eq!(plain("  5%\r 50%\r100% downloaded"), "100% downloaded");
        assert_eq!(plain("progress\r"), "progress");
        assert_eq!(plain("\u{1b}[2K\u{1b}[1Gnpm install\u{7}"), "npm install");
    }

    #[test]
    fn new_is_given_the_flags_the_entries_ask_for() {
        let dir = std::env::temp_dir().join(format!("highlevel-make-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("highlevel")).unwrap();
        // An empty folder: the app as `new` makes it, pages and all.
        assert_eq!(args(&dir.join("nothing"), None), ["new"]);
        // Entries without pages: none are added.
        std::fs::write(dir.join("highlevel/app.json"), "{}").unwrap();
        assert_eq!(args(&dir, Some(" ")), ["new", "--no-pages"]);
        std::fs::write(dir.join("highlevel/ui.json"), "{}").unwrap();
        assert_eq!(args(&dir, Some("you@example.com")), ["new", "--admin", "you@example.com"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
