//! `highlevel dev`: the app, its queue worker and its scheduler, running
//! together, with the entries applied again whenever they change.
//!
//! In PHP the processes are Laravel's own: `artisan serve`, `queue:listen`
//! and `schedule:work`. All three read the code afresh for each request, job
//! and minute, so applying a change is enough; nothing is restarted. In Go
//! and Rust it is the kit's `npm run dev`: the app and its queue worker,
//! built again as their code changes, and Vite.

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
    /// The made app's language: php, go or rust.
    pub lang: String,
    pub host: String,
    pub port: u16,
    /// Run a queue worker.
    pub queue: bool,
    /// Run the scheduler.
    pub schedule: bool,
    /// Run Vite beside a PHP app, which rebuilds its pages as they change.
    pub vite: bool,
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
            "vite" | "app" => 34,
            "apply" | "db" => 32,
            _ => 1,
        };
        format!("\x1b[{colour}m{label:<6}|\x1b[0m ")
    }
}

/// One line to the terminal. When nobody reads what `dev` prints any more,
/// as when the reader of a pipe has gone, the line is let go: `println!`
/// would panic there, and `dev` would end without stopping what it started.
fn print(line: &str) {
    use std::io::Write;
    let _ = writeln!(std::io::stdout().lock(), "{line}");
}

/// One line under a label, as `dev` prints the lines of what it runs.
pub fn say(label: &str, line: &str) {
    print(&format!("{}{line}", Paint(std::io::stdout().is_terminal()).label(label)));
}

/// The lines a command printed, kept as they are copied to the terminal.
type Kept = Arc<Mutex<Vec<String>>>;

/// Copy a stream to the terminal line by line, each line under a label. It
/// is read to its end even when nobody reads the terminal, so that what
/// prints it is never stopped by a pipe with no reader.
fn relay(stream: impl Read + Send + 'static, prefix: String, kept: Option<Kept>) -> JoinHandle<()> {
    thread::spawn(move || {
        for line in BufReader::new(stream).split(b'\n').map_while(Result::ok) {
            let line = String::from_utf8_lossy(&line).trim_end_matches('\r').to_string();
            print(&format!("{prefix}{line}"));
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

/// Start one of the processes that run until `dev` stops them: the app, the
/// queue worker, the scheduler. On Linux the kernel also stops it should
/// `dev` end without doing so itself, killed outright or aborted, when no
/// handler and no `Drop` runs. That is tied to the thread that starts it,
/// which is the one `run` runs on, for as long as `dev` does.
fn start(command: Command, label: &'static str, paint: &Paint) -> std::io::Result<Running> {
    #[cfg(target_os = "linux")]
    let command = {
        let mut command = command;
        use std::os::unix::process::CommandExt;
        // SAFETY: `getpid` has no memory effects.
        let parent = unsafe { libc::getpid() };
        // SAFETY: between fork and exec the closure calls only `prctl` and
        // `getppid`, which are async-signal-safe, and makes its error
        // without allocating.
        unsafe {
            command.pre_exec(move || {
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM as libc::c_ulong) == -1 {
                    return Err(std::io::Error::last_os_error());
                }
                // `dev` ended before the line above: nobody would stop this process.
                if libc::getppid() != parent {
                    return Err(std::io::Error::from_raw_os_error(libc::ESRCH));
                }
                Ok(())
            });
        }
        command
    };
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

/// Whether a process is left in the group made for a child, the child
/// itself aside once it has been reaped.
#[cfg(unix)]
fn group_left(child: &Child) -> bool {
    let Ok(group) = i32::try_from(child.id()) else { return false };
    // SAFETY: signal 0 only asks whether the group has a process in it.
    unsafe { libc::kill(-group, 0) == 0 }
}

#[cfg(not(unix))]
fn group_left(_: &Child) -> bool {
    false
}

/// Stop each process and all it started: its whole group is asked to end,
/// then, five seconds on, made to. A group is waited for until no process
/// is left in it, not only the one `dev` started: a worker `queue:listen`
/// started may still be finishing a job when the listener has gone.
fn stop(mut all: Vec<Running>) {
    #[cfg(unix)]
    for running in &all {
        signal(&running.child, false);
    }
    #[cfg(not(unix))]
    for running in &mut all {
        crate::make::end_tree(&mut running.child);
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    for running in &mut all {
        loop {
            // Reaped as soon as it ends; its group may outlive it.
            let ended = !matches!(running.child.try_wait(), Ok(None));
            if ended && !group_left(&running.child) {
                break;
            }
            if Instant::now() >= deadline {
                #[cfg(unix)]
                signal(&running.child, true);
                let _ = running.child.kill();
                let _ = running.child.wait();
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
    }
    // The readers end with the output they copy. They are not waited for: a
    // process that outlived its group would keep one open.
    thread::sleep(Duration::from_millis(50));
}

fn artisan(root: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(crate::setup::program("php"));
    command.arg("artisan").args(args).current_dir(root);
    command
}

/// The made app's migration, as a person would type it, then as a command.
fn migration(root: &Path) -> (String, Command) {
    let lang = crate::doctor::detect(root).map(|k| k.lang.to_string()).unwrap_or_else(|| "php".into());
    let words: Vec<&str> = match lang.as_str() {
        "go" => vec!["go", "run", ".", "migrate"],
        "rust" => vec!["cargo", "run", "--", "migrate"],
        _ => vec!["php", "artisan", "migrate", "--force"],
    };
    let mut command = Command::new(crate::setup::program(words[0]));
    command.args(&words[1..]).current_dir(root);
    let shown = if lang == "php" { "php artisan migrate".to_string() } else { words.join(" ") };
    (shown, command)
}

/// The made app's migration, run to its end: whether it succeeded, and what it said.
pub fn migrate_once(root: &Path) -> (bool, String) {
    let (shown, mut command) = migration(root);
    match command.stdin(Stdio::null()).output() {
        Ok(out) => (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))),
        Err(e) => (false, format!("cannot start `{shown}`: {e}")),
    }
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
            print(&format!("{}cannot start highlevel: {e}", paint.label("apply")));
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
            print(&format!("{}The app runs as it was last applied. Waiting for the next change.", paint.label("apply")));
            return;
        }
        Err(e) => {
            print(&format!("{}cannot start highlevel: {e}", paint.label("apply")));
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
    let (shown, command) = migration(root);
    let (ok, said) = match finish(command, "db", paint, kept.clone()) {
        Ok(true) => (true, String::new()),
        Ok(false) => {
            for line in migration_failed(root, console) {
                print(&format!("{}{line}", paint.label("db")));
            }
            (false, kept.lock().map(|lines| lines.join("\n")).unwrap_or_default())
        }
        Err(e) => {
            print(&format!("{}cannot start `{shown}`: {e}", paint.label("db")));
            (false, format!("cannot start `{shown}`: {e}"))
        }
    };
    if let Some(Ok(mut a)) = applies.as_ref().map(|a| a.lock()) {
        a.migrated(crate::console::Migrated { ok, text: crate::console::trimmed(&said), by: "dev" });
    }
}

/// What `dev` says when the migration after an apply fails, and the ways on.
/// `console` is the address of the console beside it, if any; empty when
/// the migration was asked for there.
pub fn migration_failed(root: &Path, console: Option<&str>) -> [String; 2] {
    let review = match console {
        None => String::new(),
        Some("") => " (Migrate again in the console's Review does it)".to_string(),
        Some(url) => format!(" (Migrate again in the console's Review, {url}, does it)"),
    };
    [
        "The migration failed: the code is applied, and the database is not up to date with it.".to_string(),
        format!("Put the cause right, then run `{}`{review}; or change the entries, and dev applies them and migrates again.", migration(root).0),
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
    let php = opts.lang == "php";
    // Port 8000 taken by another app: the next free one, as `artisan serve` would find by itself had it not been named.
    let port = if php { free_port(&opts.host, opts.port, &paint) } else { opts.port };
    // Go's and Rust's apps listen where their settings say: APP_URL in .env.
    let app = if php { format!("http://{shown}:{port}") } else { app_url(root) };
    let console = match opts.console {
        Some(port) => {
            // What `dev` allows each apply, an apply from the console beside it allows too.
            let mut allows = vec!["allow_stubs", "allow_breaking"];
            if opts.destructive {
                allows.push("allow_destructive");
            }
            let asked = crate::console::Options { host: "127.0.0.1".into(), port, open: opts.open, app: Some(app.clone()), migrate: opts.migrate, allows, workspace: false };
            let (console, note) = crate::console::bind_free(root, &asked)
                .map_err(|e| format!("{e}. Pass --console-port to serve the console on another port, or --no-console to leave it out."))?;
            if let Some(note) = note {
                print(&format!("{}{note}", paint.label("dev")));
            }
            Some(Arc::new(console))
        }
        None => None,
    };

    let console_url = console.as_ref().map(|c| c.url.clone());
    let applies: Applies = console.as_ref().map(|c| c.applies());
    // From here, however `run` ends, what it started is stopped.
    let mut ours = Started { running: Vec::new(), console: console.clone() };
    apply(root, opts, console_url.as_deref(), &paint, &applies);
    // Asked to stop during the first apply: the app is not started only to be stopped.
    if stopping.load(Ordering::SeqCst) {
        return Ok(());
    }
    let mut seen = snapshot(dir);

    let port_shown = port.to_string();
    let port = port_shown.as_str();
    let mut wanted: Vec<(&'static str, Vec<&str>)> = vec![("web", vec!["serve", "--host", &opts.host, "--port", port])];
    if opts.queue {
        // `listen` starts a fresh worker for every job, so a job always runs the code as it is now.
        wanted.push(("queue", vec!["queue:listen", "--tries=1"]));
    }
    if opts.schedule {
        wanted.push(("cron", vec!["schedule:work"]));
    }
    if !php {
        // The kit's own: the app and its queue worker, each built again as its code changes, and Vite.
        let mut command = crate::setup::command("npm");
        command.args(["run", "dev"]).current_dir(root);
        match start(command, "app", &paint) {
            Ok(r) => ours.running.push(r),
            Err(e) => return Err(format!("cannot start `npm run dev`: {e}. Is Node.js installed, with npm?")),
        }
        wanted.clear();
    }
    for (label, args) in wanted {
        match start(artisan(root, &args), label, &paint) {
            Ok(r) => ours.running.push(r),
            Err(e) => return Err(format!("cannot start `php artisan {}`: {e}. Is PHP installed?", args[0])),
        }
    }
    // Vite, as the kit's `composer run dev` runs it: the pages an apply writes are seen at once, not at the next `npm run build`.
    if php && opts.vite && root.join("package.json").is_file() && root.join("node_modules").is_dir() {
        let mut command = crate::setup::command("npm");
        command.args(["run", "dev"]).current_dir(root);
        match start(command, "vite", &paint) {
            Ok(r) => ours.running.push(r),
            Err(e) => return Err(format!("cannot start `npm run dev`: {e}. Is Node.js installed, with npm? `highlevel dev --no-vite` leaves Vite out.")),
        }
    }
    print(&format!("{}App      {app}", paint.label("dev")));
    if let Some(console) = &console {
        print(&format!("{}Console  {}", paint.label("dev"), console.url));
        let console = console.clone();
        thread::spawn(move || console.run());
    }
    print(&format!("{}Changes under highlevel/ are applied as they are made. Press Ctrl-C to stop.", paint.label("dev")));
    if !opts.verbose {
        print(&format!("{}Each apply is summed up; `highlevel dev --verbose` lists every file it writes.", paint.label("dev")));
    }

    let mut failure = None;
    while !stopping.load(Ordering::SeqCst) {
        thread::sleep(Duration::from_millis(250));
        for r in &mut ours.running {
            if let Ok(Some(status)) = r.child.try_wait() {
                let port = if php && r.label == "web" { format!(" If port {port} is taken, `highlevel dev --port <another>` serves it on another.") } else { String::new() };
                failure = Some(format!("`{}` stopped ({status}); see its output above.{port}", r.label));
            }
        }
        // Asked to stop while asleep: no apply is begun.
        if failure.is_some() || stopping.load(Ordering::SeqCst) {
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
        print(&format!("{}{} changed", paint.label("dev"), changed(dir, &seen, &now)));
        apply(root, opts, console_url.as_deref(), &paint, &applies);
        // Applying may itself write here: a stub for a new native function.
        seen = snapshot(dir);
    }
    // Everything is stopped before `dev` says how it ended.
    drop(ours);
    match failure {
        Some(message) => Err(message),
        None => Ok(()),
    }
}

/// The app's port: the one asked for, or where that is Laravel's usual
/// 8000 and something else has it, the next free one, said.
fn free_port(host: &str, port: u16, paint: &Paint) -> u16 {
    let taken = |p: u16| matches!(std::net::TcpListener::bind((host, p)), Err(e) if e.kind() == std::io::ErrorKind::AddrInUse);
    if port != 8000 || !taken(port) {
        return port;
    }
    match (8001..8100).find(|p| !taken(*p)) {
        Some(free) => {
            print(&format!("{}Port 8000 is taken, so the app is served on {free}.", paint.label("dev")));
            free
        }
        None => port,
    }
}

/// Where a Go or Rust app listens: APP_URL in its .env, as the kit reads it.
fn app_url(root: &Path) -> String {
    std::fs::read_to_string(root.join(".env"))
        .ok()
        .and_then(|env| env.lines().find_map(|l| l.strip_prefix("APP_URL=").map(|v| v.trim().trim_matches('"').to_string())))
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| "http://localhost:8000".to_string())
}

/// What `dev` has started, stopped however `run` ends: asked to stop
/// (Ctrl-C, SIGTERM, a hang-up), a process that stopped by itself, an error,
/// or a panic that unwinds through it. Each process is in a group of its own,
/// which the terminal's signals do not reach, so stopping it is always
/// `dev`'s to do; on Linux the kernel does it too if `dev` is killed outright.
struct Started {
    running: Vec<Running>,
    /// What the console started: an agent at work, a sign-in left open.
    console: Option<Arc<crate::console::Console>>,
}

impl Drop for Started {
    fn drop(&mut self) {
        if let Some(console) = self.console.take() {
            console.shutdown();
        }
        stop(std::mem::take(&mut self.running));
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
