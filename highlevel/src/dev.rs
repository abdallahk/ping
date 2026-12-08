//! `highlevel dev`: the app, its queue worker and its scheduler, running
//! together, with the entries applied again whenever they change.
//!
//! The processes are Laravel's own: `artisan serve`, `queue:listen` and
//! `schedule:work`. All three read the code afresh for each request, job and
//! minute, so applying a change is enough; nothing is restarted.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, IsTerminal, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime};

/// Set for the `apply` that `dev` runs when `dev` migrates afterwards.
pub const MIGRATES: &str = "HIGHLEVEL_DEV_MIGRATES";

/// Set for every `apply` that `dev` runs: the console's address, or empty
/// when `dev` serves none. `apply` says how to give a consent from there.
pub const CONSOLE: &str = "HIGHLEVEL_DEV_CONSOLE";

pub struct Options {
    pub host: String,
    pub port: u16,
    /// Run a queue worker.
    pub queue: bool,
    /// Run the scheduler.
    pub schedule: bool,
    /// Migrate the database after each apply.
    pub migrate: bool,
    /// Let an apply drop tables and columns.
    pub destructive: bool,
    /// Serve the console beside the app, on this port.
    pub console: Option<u16>,
    /// Open the console in the browser.
    pub open: bool,
    /// List every file each apply writes.
    pub verbose: bool,
}

/// Every source file with when it was written and its size. The state and
/// the cache are written by `apply` itself and are left out.
type Snapshot = BTreeMap<PathBuf, (SystemTime, u64)>;

pub fn snapshot(dir: &Path) -> Snapshot {
    fn walk(dir: &Path, top: bool, out: &mut Snapshot) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                if !(top && (name == "state" || name == ".cache")) {
                    walk(&path, false, out);
                }
            } else {
                out.insert(path, (meta.modified().unwrap_or(SystemTime::UNIX_EPOCH), meta.len()));
            }
        }
    }
    let mut out = Snapshot::new();
    walk(dir, true, &mut out);
    out
}

/// A short account of what differs between two snapshots.
pub fn changed(dir: &Path, before: &Snapshot, after: &Snapshot) -> String {
    let mut names: Vec<String> = Vec::new();
    for (path, stamp) in after {
        if before.get(path) != Some(stamp) {
            names.push(path.strip_prefix(dir).unwrap_or(path).display().to_string());
        }
    }
    for path in before.keys().filter(|p| !after.contains_key(*p)) {
        names.push(format!("{} (removed)", path.strip_prefix(dir).unwrap_or(path).display()));
    }
    match names.len() {
        0..=3 => names.join(", "),
        n => format!("{}, and {} more", names[..2].join(", "), n - 2),
    }
}

struct Paint(bool);

impl Paint {
    fn label(&self, label: &str) -> String {
        if !self.0 {
            return format!("{label:<6}| ");
        }
        let colour = match label {
            "web" => 36,
            "queue" => 35,
            "cron" => 33,
            "apply" | "db" => 32,
            _ => 1,
        };
        format!("\x1b[{colour}m{label:<6}|\x1b[0m ")
    }
}

/// One line under a label, as `dev` prints the lines of what it runs.
pub fn say(label: &str, line: &str) {
    println!("{}{line}", Paint(std::io::stdout().is_terminal()).label(label));
}

/// The lines a command printed, kept as they are copied to the terminal.
type Kept = Arc<Mutex<Vec<String>>>;

/// Copy a stream to the terminal line by line, each line under a label.
fn relay(stream: impl Read + Send + 'static, prefix: String, kept: Option<Kept>) -> JoinHandle<()> {
    thread::spawn(move || {
        for line in BufReader::new(stream).split(b'\n').map_while(Result::ok) {
            let line = String::from_utf8_lossy(&line).trim_end_matches('\r').to_string();
            println!("{prefix}{line}");
            if let Some(kept) = &kept {
                if let Ok(mut lines) = kept.lock() {
                    lines.push(line);
                }
            }
        }
    })
}

struct Running {
    label: &'static str,
    child: Child,
    readers: Vec<JoinHandle<()>>,
}

fn start(command: Command, label: &'static str, paint: &Paint) -> std::io::Result<Running> {
    start_kept(command, label, paint, None)
}

fn start_kept(mut command: Command, label: &'static str, paint: &Paint, kept: Option<Kept>) -> std::io::Result<Running> {
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    // A group of its own, so that stopping reaches the processes it starts too.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command.spawn()?;
    let mut readers = Vec::new();
    if let Some(out) = child.stdout.take() {
        readers.push(relay(out, paint.label(label), kept.clone()));
    }
    if let Some(err) = child.stderr.take() {
        readers.push(relay(err, paint.label(label), kept));
    }
    Ok(Running { label, child, readers })
}

/// Run a command to its end under a label, keeping what it prints. True
/// when it succeeded.
fn finish(command: Command, label: &'static str, paint: &Paint, kept: Kept) -> std::io::Result<bool> {
    let mut running = start_kept(command, label, paint, Some(kept))?;
    let status = running.child.wait()?;
    for reader in running.readers {
        let _ = reader.join();
    }
    Ok(status.success())
}

/// What `dev` and the console beside it know of the applies: shared when
/// the console is served, so that the page says how each one ended.
type Applies = Option<Arc<Mutex<crate::console::Applies>>>;

fn started(applies: &Applies) {
    if let Some(Ok(mut a)) = applies.as_ref().map(|a| a.lock()) {
        a.started();
    }
}

#[cfg(unix)]
pub fn signal(child: &Child, hard: bool) {
    let Ok(group) = i32::try_from(child.id()) else { return };
    // SAFETY: `kill` takes plain integers and has no memory effects here. The
    // target is the process group this program created for the child.
    unsafe {
        libc::kill(-group, if hard { libc::SIGKILL } else { libc::SIGTERM });
    }
}

fn stop(mut all: Vec<Running>) {
    #[cfg(unix)]
    for running in &all {
        signal(&running.child, false);
    }
    #[cfg(not(unix))]
    for running in &mut all {
        let _ = running.child.kill();
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    for running in &mut all {
        loop {
            match running.child.try_wait() {
                Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(50)),
                Ok(None) => {
                    #[cfg(unix)]
                    signal(&running.child, true);
                    let _ = running.child.kill();
                    let _ = running.child.wait();
                    break;
                }
                _ => break,
            }
        }
    }
    // The readers end with the output they copy. They are not waited for: a
    // process that outlived its group would keep one open.
    thread::sleep(Duration::from_millis(50));
}

fn artisan(root: &Path, args: &[&str]) -> Command {
    let mut command = Command::new("php");
    command.arg("artisan").args(args).current_dir(root);
    command
}

/// Apply the entries, then migrate. What goes wrong is printed, and the app
/// stays as it was last applied. The console beside it is told how the
/// apply ended, in the words printed here.
fn apply(root: &Path, opts: &Options, console: Option<&str>, paint: &Paint, applies: &Applies) {
    started(applies);
    let kept: Kept = Arc::default();
    let ended = |ok: bool, said: Option<String>| {
        if let Some(Ok(mut a)) = applies.as_ref().map(|a| a.lock()) {
            let text = said.unwrap_or_else(|| kept.lock().map(|lines| lines.join("\n")).unwrap_or_default());
            a.ended(crate::console::Applied { ok, text, rev: crate::console::revision(root), by: "dev" });
        }
    };
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(e) => {
            println!("{}cannot start highlevel: {e}", paint.label("apply"));
            ended(false, Some(format!("cannot start highlevel: {e}")));
            return;
        }
    };
    let mut command = Command::new(exe);
    command.arg("-C").arg(root).args(["apply", "--allow-stubs", "--allow-breaking"]);
    if opts.destructive {
        command.arg("--allow-destructive");
    }
    if opts.verbose {
        command.arg("--verbose");
    }
    if opts.migrate {
        command.env(MIGRATES, "1");
    }
    command.env(CONSOLE, console.unwrap_or_default());
    match finish(command, "apply", paint, kept.clone()) {
        Ok(true) => {}
        Ok(false) => {
            ended(false, None);
            println!("{}The app runs as it was last applied. Waiting for the next change.", paint.label("apply"));
            return;
        }
        Err(e) => {
            println!("{}cannot start highlevel: {e}", paint.label("apply"));
            ended(false, Some(format!("cannot start highlevel: {e}")));
            return;
        }
    }
    // The console says "Applying" until the database has followed.
    if opts.migrate {
        migrate(root, console, paint, applies);
    }
    ended(true, None);
}

/// Bring the database up to date with what was just applied. When the
/// migration fails, the terminal says so with the ways on, and the console
/// beside it is told what the migrator said.
fn migrate(root: &Path, console: Option<&str>, paint: &Paint, applies: &Applies) {
    let kept: Kept = Arc::default();
    let (ok, said) = match finish(artisan(root, &["migrate", "--force"]), "db", paint, kept.clone()) {
        Ok(true) => (true, String::new()),
        Ok(false) => {
            for line in migration_failed(console) {
                println!("{}{line}", paint.label("db"));
            }
            (false, kept.lock().map(|lines| lines.join("\n")).unwrap_or_default())
        }
        Err(e) => {
            println!("{}cannot start php: {e}", paint.label("db"));
            (false, format!("cannot start php: {e}"))
        }
    };
    if let Some(Ok(mut a)) = applies.as_ref().map(|a| a.lock()) {
        a.migrated(crate::console::Migrated { ok, text: crate::console::trimmed(&said), by: "dev" });
    }
}

/// What `dev` says when the migration after an apply fails, and the ways on.
/// `console` is the address of the console beside it, if any; empty when
/// the migration was asked for there.
pub fn migration_failed(console: Option<&str>) -> [String; 2] {
    let review = match console {
        None => String::new(),
        Some("") => " (Migrate again in the console's Review does it)".to_string(),
        Some(url) => format!(" (Migrate again in the console's Review, {url}, does it)"),
    };
    [
        "The migration failed: the code is applied, and the database is not up to date with it.".to_string(),
        format!("Put the cause right, then run `php artisan migrate`{review}; or change the entries, and dev applies them and migrates again."),
    ]
}

pub fn run(root: &Path, dir: &Path, opts: &Options) -> Result<(), String> {
    let paint = Paint(std::io::stdout().is_terminal());
    let stopping = Arc::new(AtomicBool::new(false));
    {
        let stopping = stopping.clone();
        ctrlc::set_handler(move || stopping.store(true, Ordering::SeqCst))
            .map_err(|e| format!("cannot listen for Ctrl-C: {e}"))?;
    }

    // The console first: a port that is taken is found out before anything is started.
    let shown = if opts.host.contains(':') { format!("[{}]", opts.host) } else { opts.host.clone() };
    let app = format!("http://{shown}:{}", opts.port);
    let console = match opts.console {
        Some(port) => {
            // What `dev` allows each apply, an apply from the console beside it allows too.
            let mut allows = vec!["allow_stubs", "allow_breaking"];
            if opts.destructive {
                allows.push("allow_destructive");
            }
            let asked = crate::console::Options { host: "127.0.0.1".into(), port, open: opts.open, app: Some(app.clone()), migrate: opts.migrate, allows };
            let console = crate::console::bind(root, &asked)
                .map_err(|e| format!("{e}. Pass --console-port to serve the console on another port, or --no-console to leave it out."))?;
            Some(Arc::new(console))
        }
        None => None,
    };

    let console_url = console.as_ref().map(|c| c.url.clone());
    let applies: Applies = console.as_ref().map(|c| c.applies());
    apply(root, opts, console_url.as_deref(), &paint, &applies);
    let mut seen = snapshot(dir);

    let port = opts.port.to_string();
    let mut wanted: Vec<(&'static str, Vec<&str>)> = vec![("web", vec!["serve", "--host", &opts.host, "--port", &port])];
    if opts.queue {
        // `listen` starts a fresh worker for every job, so a job always runs the code as it is now.
        wanted.push(("queue", vec!["queue:listen", "--tries=1"]));
    }
    if opts.schedule {
        wanted.push(("cron", vec!["schedule:work"]));
    }
    let mut running: Vec<Running> = Vec::new();
    for (label, args) in wanted {
        match start(artisan(root, &args), label, &paint) {
            Ok(r) => running.push(r),
            Err(e) => {
                stop(running);
                return Err(format!("cannot start `php artisan {}`: {e}. Is PHP installed?", args[0]));
            }
        }
    }
    println!("{}App      {app}", paint.label("dev"));
    if let Some(console) = &console {
        println!("{}Console  {}", paint.label("dev"), console.url);
        let console = console.clone();
        thread::spawn(move || console.run());
    }
    println!("{}Changes under highlevel/ are applied as they are made. Press Ctrl-C to stop.", paint.label("dev"));
    if !opts.verbose {
        println!("{}Each apply is summed up; `highlevel dev --verbose` lists every file it writes.", paint.label("dev"));
    }

    let mut failure = None;
    while !stopping.load(Ordering::SeqCst) {
        thread::sleep(Duration::from_millis(250));
        for r in &mut running {
            if let Ok(Some(status)) = r.child.try_wait() {
                failure = Some(format!("`{}` stopped ({status}); see its output above.", r.label));
            }
        }
        if failure.is_some() {
            break;
        }
        let mut now = snapshot(dir);
        if now == seen {
            continue;
        }
        // The console says so at once: the change is on its way.
        started(&applies);
        // An editor may write several files, or one file in several steps.
        loop {
            thread::sleep(Duration::from_millis(150));
            let again = snapshot(dir);
            if again == now {
                break;
            }
            now = again;
        }
        println!("{}{} changed", paint.label("dev"), changed(dir, &seen, &now));
        apply(root, opts, console_url.as_deref(), &paint, &applies);
        // Applying may itself write here: a stub for a new native function.
        seen = snapshot(dir);
    }
    if let Some(console) = &console {
        console.shutdown();
    }
    stop(running);
    match failure {
        Some(message) => Err(message),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_snapshot_sees_the_entries_and_not_the_state() {
        let dir = std::env::temp_dir().join(format!("highlevel-dev-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("state")).unwrap();
        std::fs::create_dir_all(dir.join("domains/Sales")).unwrap();
        std::fs::write(dir.join("app.json"), "{}").unwrap();
        std::fs::write(dir.join("state/app.json"), "{}").unwrap();
        let before = snapshot(&dir);
        assert_eq!(before.len(), 1);

        std::fs::write(dir.join("state/schema.json"), "{}").unwrap();
        assert_eq!(snapshot(&dir), before);

        std::fs::write(dir.join("domains/Sales/Order.json"), "{\"kind\": \"model\"}").unwrap();
        let after = snapshot(&dir);
        assert_ne!(after, before);
        assert_eq!(changed(&dir, &before, &after), "domains/Sales/Order.json");

        std::fs::remove_file(dir.join("app.json")).unwrap();
        assert_eq!(changed(&dir, &after, &snapshot(&dir)), "app.json (removed)");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
