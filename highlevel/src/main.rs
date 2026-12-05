//! Highlevel: a small spec in, ordinary Laravel code out.

mod app;
mod ast;
mod check;
mod diag;
mod gen;
mod names;
mod ops;
mod parser;
mod project;
mod schema;
mod syntax;

use app::AppManifest;
use ast::Spec;
use clap::{Args, Parser, Subcommand};
use diag::{Diagnostic, Sources};
use project::{Action, BodyState, Plan, Project, DIR, VERSION};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const SPEC_GUIDE: &str = include_str!("../docs/spec.md");

#[derive(Parser)]
#[command(
    name = "highlevel",
    version,
    about = "Describe an app in a small spec; get ordinary Laravel code.",
    after_help = "Start with `highlevel init` inside a Laravel app, then `highlevel plan` and `highlevel apply`.\nCommands marked (planned) are part of the design but not of this version."
)]
struct Cli {
    /// Run as if started in this folder
    #[arg(short = 'C', long = "project", global = true, value_name = "DIR")]
    project: Option<PathBuf>,
    /// Print machine-readable JSON instead of text
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Create a new Laravel app with a highlevel/ folder in it
    New {
        name: String,
        /// Only create the folder and the spec; do not run `composer create-project`
        #[arg(long)]
        bare: bool,
    },
    /// Add a highlevel/ folder to the app in this folder
    Init {
        /// App name (default: the folder name)
        #[arg(long)]
        name: Option<String>,
    },
    /// Check the spec and report every problem
    Check,
    /// Show what is built, what can be generated, and what is pending
    Status,
    /// Show what `apply` would change, without changing anything
    Plan(Target),
    /// Generate code from the spec
    Apply {
        #[command(flatten)]
        target: Target,
        /// Allow changes that drop tables or columns
        #[arg(long)]
        allow_destructive: bool,
        /// Generate even though some native functions are still stubs
        #[arg(long)]
        allow_stubs: bool,
        /// Allow API changes that would break existing clients
        #[arg(long)]
        allow_breaking: bool,
        /// Overwrite generated files that were edited by hand
        #[arg(long)]
        force: bool,
    },
    /// Check the stored state in highlevel/state, and rebuild it if asked
    State {
        /// Rebuild schema.json from the batch records
        #[arg(long)]
        repair: bool,
    },
    /// Add something to the spec
    #[command(subcommand)]
    Add(Add),
    /// List the API endpoints the spec defines
    Routes,
    /// List a registry: models, policies, events, jobs, commands, services, …
    Registry {
        /// The registry to list. Without it, every registry and its size.
        kind: Option<String>,
    },
    /// Work with schedules
    #[command(subcommand)]
    Schedule(ScheduleCmd),
    /// (planned) Run the app, workers and scheduler with hot reload
    Dev(Rest),
    /// (planned) Open the visual console
    Console(Rest),
    /// (planned) Serve the operations to coding agents over MCP
    Mcp(Rest),
    /// (planned) Run a function's examples, or call it with arguments
    Fn(Rest),
    /// (planned) Deploy to a platform
    Deploy(Rest),
    /// (planned) Move the project to a newer Highlevel version
    Upgrade(Rest),
}

#[derive(Args)]
struct Target {
    /// Language to generate (default: the first of the app's targets)
    #[arg(long, value_name = "php|go|rust")]
    lang: Option<String>,
}

#[derive(Args)]
struct Rest {
    #[arg(trailing_var_arg = true, allow_hyphen_values = true, hide = true)]
    args: Vec<String>,
}

#[derive(Subcommand)]
enum Add {
    /// Add an entity: `add entity Order total:money status:enum(draft,paid)=draft customer:Customer`
    Entity {
        name: String,
        /// Fields as name:type[:rule…][=default]
        fields: Vec<String>,
        /// File the entity under a domain, for example Sales
        #[arg(long)]
        domain: Option<String>,
    },
    /// Add a field to an entity: `add field Order note:text?`
    Field { entity: String, field: String },
    /// Say who may do what: `add policy Order "list, show: authenticated" "delete: role(admin)"`
    Policy {
        entity: String,
        /// Rules as "operations: who"; who is public, authenticated, role(name) or owner(field)
        #[arg(required = true)]
        rules: Vec<String>,
    },
    /// Expose an entity through the API: `add resource Order --fields id,total,status`
    Resource {
        entity: String,
        /// API version to add it to
        #[arg(long, default_value = "v1")]
        api: String,
        /// Fields to expose (default: id and every stored field)
        #[arg(long, value_delimiter = ',')]
        fields: Vec<String>,
        /// Operations to expose (default: list, show, create, update, delete)
        #[arg(long, value_delimiter = ',')]
        only: Vec<String>,
        /// Fields clients may filter by
        #[arg(long, value_delimiter = ',')]
        filter: Vec<String>,
        /// Fields clients may sort by
        #[arg(long, value_delimiter = ',')]
        sort: Vec<String>,
    },
    /// Declare a native function and reserve its name in PHP, Go and Rust
    Native {
        name: String,
        /// Parameters as name:type
        #[arg(long = "param", value_name = "NAME:TYPE")]
        params: Vec<String>,
        /// Return type
        #[arg(long)]
        returns: Option<String>,
        /// Primitives the function needs (http, mail, storage, …)
        #[arg(long, value_delimiter = ',')]
        uses: Vec<String>,
    },
    /// Add a job: `add job SendReceipt --param order:Order --do "send_receipt(order)"`
    Job {
        name: String,
        /// Parameters as name:type
        #[arg(long = "param", value_name = "NAME:TYPE")]
        params: Vec<String>,
        /// Run in the calling process instead of on a queue worker
        #[arg(long)]
        sync: bool,
        /// Seconds before the job is stopped (required with --sync)
        #[arg(long)]
        timeout: Option<u32>,
        /// Queue to run on
        #[arg(long)]
        queue: Option<String>,
        /// Times to retry after a failure
        #[arg(long)]
        retries: Option<u32>,
        /// Steps, in order, each a function call
        #[arg(long = "do", value_name = "CALL")]
        steps: Vec<String>,
        /// File the job under a domain, for example Sales
        #[arg(long)]
        domain: Option<String>,
    },
    /// Run a job on a schedule: `add schedule "daily at 02:00" PruneDrafts`
    Schedule {
        /// When to run: "hourly", "daily at 02:00", "weekly on monday at 9:00", "every 5 minutes", …
        cadence: String,
        job: String,
        /// Run in the scheduler process instead of on a queue worker
        #[arg(long)]
        sync: bool,
        #[arg(long)]
        timezone: Option<String>,
    },
}

#[derive(Subcommand)]
enum ScheduleCmd {
    /// List every schedule, the job it runs and how
    List,
    /// (planned) Run a schedule's job once, now
    Run(Rest),
}

const OK: u8 = 0;
/// The spec is invalid, or the command could not do what was asked.
const FAILED: u8 = 1;
/// The command is part of the design but not of this version.
const PLANNED: u8 = 2;

fn main() -> ExitCode {
    let cli = Cli::parse();
    ExitCode::from(run(&cli))
}

fn run(cli: &Cli) -> u8 {
    match &cli.command {
        Cmd::New { name, bare } => new(cli, name, *bare),
        Cmd::Init { name } => {
            let root = cli.project.clone().unwrap_or_else(|| PathBuf::from("."));
            init(&root, name.as_deref())
        }
        Cmd::Check => with(cli, |l| check_cmd(cli, l)),
        Cmd::Status => with(cli, |l| status(cli, l)),
        Cmd::Plan(target) => with(cli, |l| plan_cmd(cli, l, target)),
        Cmd::Apply { target, allow_destructive, allow_stubs, allow_breaking, force } => {
            let consent =
                Consent { destructive: *allow_destructive, stubs: *allow_stubs, breaking: *allow_breaking, force: *force };
            with(cli, |l| apply(cli, l, target, consent))
        }
        Cmd::State { repair } => with(cli, |l| state_cmd(cli, l, *repair)),
        Cmd::Add(add) => with(cli, |l| add_cmd(cli, l, add)),
        Cmd::Routes => with(cli, |l| routes(cli, l)),
        Cmd::Registry { kind } => with(cli, |l| registry(cli, l, kind.as_deref())),
        Cmd::Schedule(ScheduleCmd::List) => with(cli, |l| schedule_list(cli, l)),
        Cmd::Schedule(ScheduleCmd::Run(_)) => planned("schedule run", "v0.4", "Run the job with `php artisan schedule:test` for now."),
        Cmd::Dev(_) => planned("dev", "v0.4", "Run `php artisan serve`, `queue:work` and `schedule:work` yourself for now."),
        Cmd::Console(_) => planned("console", "v0.4", "Edit the files in highlevel/ or use `highlevel add …`."),
        Cmd::Mcp(_) => planned("mcp", "v0.3", "Agents can use the CLI with --json and read highlevel/skills/ today."),
        Cmd::Fn(_) => planned("fn", "v0.2", "It arrives with the logic language."),
        Cmd::Deploy(_) => planned("deploy", "v0.6", "The generated app deploys like any Laravel app."),
        Cmd::Upgrade(_) => planned("upgrade", "v0.5", "There is only one version so far."),
    }
}

fn planned(command: &str, version: &str, meanwhile: &str) -> u8 {
    eprintln!("`highlevel {command}` is planned for {version} and is not part of {VERSION}. {meanwhile}");
    PLANNED
}

// ------------------------------------------------------------ loading

struct Loaded {
    project: Project,
    sources: Sources,
    spec: Spec,
    /// The app manifest the spec comes to, read back from its JSON. Every
    /// command past `check` works from this, not from the spec.
    app: AppManifest,
    diags: Vec<Diagnostic>,
}

fn with(cli: &Cli, f: impl FnOnce(&Loaded) -> u8) -> u8 {
    let loaded = Project::locate(cli.project.as_deref()).and_then(|project| {
        let sources = project.sources()?;
        let (spec, mut diags) = parser::parse(&sources);
        // Later checks assume the spec parsed, so they run only when it did.
        if diags.is_empty() {
            diags = check::check(&spec);
        }
        // An invalid spec has no manifest; commands stop at the diagnostics.
        let app = if diags.is_empty() { app::from_spec(&spec)? } else { AppManifest::default() };
        Ok(Loaded { project, sources, spec, app, diags })
    });
    match loaded {
        Ok(loaded) => f(&loaded),
        Err(e) => fail(cli, &e),
    }
}

fn fail(cli: &Cli, message: &str) -> u8 {
    if cli.json {
        println!("{}", json!({ "ok": false, "error": message }));
    } else {
        eprintln!("error: {message}");
    }
    FAILED
}

fn diag_json(d: &Diagnostic) -> serde_json::Value {
    json!({
        "code": d.code,
        "message": d.message,
        "file": d.span.file,
        "line": d.span.line,
        "col": d.span.col,
        "help": d.help,
    })
}

fn print_diags(diags: &[Diagnostic], sources: &Sources) {
    for d in diags {
        eprintln!("{}", diag::render(d, sources));
    }
    let n = diags.len();
    eprintln!("{n} problem{} found. Nothing was changed.", if n == 1 { "" } else { "s" });
}

/// Stop with the diagnostics if the spec is invalid.
fn valid(cli: &Cli, l: &Loaded) -> Result<(), u8> {
    if l.diags.is_empty() {
        return Ok(());
    }
    if cli.json {
        let list: Vec<_> = l.diags.iter().map(diag_json).collect();
        println!("{}", json!({ "ok": false, "diagnostics": list }));
    } else {
        print_diags(&l.diags, &l.sources);
    }
    Err(FAILED)
}

fn app_name(spec: &Spec) -> &str {
    spec.app.as_ref().map(|a| a.name.as_str()).unwrap_or("app")
}

fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

// ------------------------------------------------------------ new, init

fn new(cli: &Cli, name: &str, bare: bool) -> u8 {
    let parent = cli.project.clone().unwrap_or_else(|| PathBuf::from("."));
    let root = parent.join(name);
    if root.exists() {
        return fail(cli, &format!("{} already exists.", root.display()));
    }
    if bare {
        if let Err(e) = std::fs::create_dir_all(&root) {
            return fail(cli, &format!("{}: {e}", root.display()));
        }
    } else {
        println!("Creating a Laravel app in {} (composer create-project laravel/laravel)…", root.display());
        let status = Command::new("composer")
            .args(["create-project", "--no-interaction", "--quiet", "laravel/laravel", name])
            .current_dir(&parent)
            .status();
        match status {
            Ok(s) if s.success() => {}
            Ok(_) => return fail(cli, "composer could not create the Laravel app; see its output above."),
            Err(_) => {
                return fail(
                    cli,
                    "composer was not found. Install Composer, or use `highlevel new --bare` to create only the spec.",
                )
            }
        }
    }
    init(&root, Some(name))
}

fn init(root: &Path, name: Option<&str>) -> u8 {
    let project = Project { root: root.to_path_buf() };
    if project.dir().join("app.hl").exists() {
        eprintln!("error: {DIR}/app.hl already exists here. This project is already set up.");
        return FAILED;
    }
    let folder = root
        .canonicalize()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
        .unwrap_or_else(|| "app".to_string());
    let name = names::snake(name.unwrap_or(&folder)).replace(['-', ' ', '.'], "_");
    let app = format!(
        "# The app: its name, the languages it can be generated in, and what it runs on.\n\
         app {name}\n  targets php\n  timezone UTC\n\n\
         # Primitives are the services the app uses. Jobs need `queue`; schedules need `scheduler`.\n\
         primitives\n  db sqlite\n  queue database\n  scheduler cron\n"
    );
    let files = [
        (format!("{DIR}/app.hl"), app),
        (format!("{DIR}/skills/spec.md"), SPEC_GUIDE.to_string()),
        (format!("{DIR}/.gitignore"), ".cache/\n".to_string()),
    ];
    for (path, content) in &files {
        if let Err(e) = project.write(path, content) {
            eprintln!("error: {e}");
            return FAILED;
        }
    }
    println!("Created {DIR}/ in {}", root.display());
    println!("  {DIR}/app.hl           the app, its targets and primitives");
    println!("  {DIR}/skills/spec.md   the spec language, for people and agents");
    if !root.join("artisan").exists() {
        println!("\nThis folder is not a Laravel app yet. Generated code expects one: run");
        println!("`composer create-project laravel/laravel .` here, or use `highlevel new <name>`.");
    }
    println!("\nNext: describe something, then generate it.");
    println!("  highlevel add entity Order total:money status:enum(draft,paid)=draft");
    println!("  highlevel add policy Order \"list, show, create, update: authenticated\"");
    println!("  highlevel add resource Order --only list,show,create,update");
    println!("  highlevel plan");
    println!("  highlevel apply");
    OK
}

// ------------------------------------------------------------ check

fn check_cmd(cli: &Cli, l: &Loaded) -> u8 {
    if let Err(code) = valid(cli, l) {
        return code;
    }
    let s = &l.spec;
    let resources: usize = s.apis.iter().map(|a| a.resources.len()).sum();
    if cli.json {
        println!(
            "{}",
            json!({
                "ok": true,
                "diagnostics": [],
                "counts": {
                    "entities": s.entities.len(),
                    "resources": resources,
                    "jobs": s.jobs.len(),
                    "schedules": s.schedules.len(),
                    "native_functions": s.natives.len(),
                },
            })
        );
    } else {
        println!(
            "The spec is valid: {}, {}, {}, {}, {}.",
            count(s.entities.len(), "entity", "entities"),
            count(resources, "API resource", "API resources"),
            count(s.jobs.len(), "job", "jobs"),
            count(s.schedules.len(), "schedule", "schedules"),
            count(s.natives.len(), "native function", "native functions"),
        );
    }
    OK
}

// ------------------------------------------------------------ plan, apply

fn lang_for(l: &Loaded, target: &Target) -> Result<String, String> {
    let targets = l.spec.targets();
    match &target.lang {
        None => Ok(targets[0].clone()),
        Some(lang) if targets.contains(lang) => Ok(lang.clone()),
        Some(lang) if check::LANGUAGES.contains(&lang.as_str()) => Err(format!(
            "`{lang}` is not one of this app's targets ({}). Add it to `targets` in {DIR}/app.hl first.",
            targets.join(", ")
        )),
        Some(lang) => Err(format!("`{lang}` is not a language Highlevel knows. Use php, go or rust.")),
    }
}

fn symbol(action: Action) -> char {
    match action {
        Action::Create => '+',
        Action::Update => '~',
        Action::Delete => '-',
        Action::Unchanged => ' ',
        Action::Conflict => '!',
    }
}

fn plan_json(plan: &Plan) -> serde_json::Value {
    let schema: Vec<_> = plan
        .changes
        .iter()
        .map(|c| json!({ "text": c.describe(), "destructive": c.destructive() }))
        .collect();
    json!({
        "ok": true,
        "lang": plan.lang,
        "files": plan.files.iter().filter(|f| f.action != Action::Unchanged).collect::<Vec<_>>(),
        "schema": schema,
        "api": plan.api_changes,
        "summary": {
            "create": plan.count(Action::Create),
            "update": plan.count(Action::Update),
            "delete": plan.count(Action::Delete),
            "unchanged": plan.count(Action::Unchanged),
            "conflict": plan.count(Action::Conflict),
        },
    })
}

fn print_plan(l: &Loaded, plan: &Plan) {
    println!("Plan for {} ({})\n", app_name(&l.spec), plan.lang);
    if plan.is_empty() {
        println!("Nothing to do. The generated code matches the spec.");
        return;
    }
    for f in plan.files.iter().filter(|f| f.action != Action::Unchanged) {
        match &f.note {
            Some(note) => println!("  {} {}   ({note})", symbol(f.action), f.path),
            None => println!("  {} {}", symbol(f.action), f.path),
        }
    }
    if !plan.changes.is_empty() {
        println!("\nSchema, batch {} (Laravel's migrator runs it):", plan.state.batch);
        for c in &plan.changes {
            let mark = if c.destructive() { "  ← loses data" } else { "" };
            println!("  {}{mark}", c.describe());
        }
    }
    if !plan.api_changes.is_empty() {
        println!("\nAPI:");
        for c in &plan.api_changes {
            let mark = if c.breaking { "  ← breaks existing clients" } else { "" };
            println!("  {}{mark}", c.text);
        }
    }
    println!(
        "\n{} to create, {} to update, {} to delete, {} unchanged.",
        plan.count(Action::Create),
        plan.count(Action::Update),
        plan.count(Action::Delete),
        plan.count(Action::Unchanged)
    );
}

fn make_plan(cli: &Cli, l: &Loaded, target: &Target, force: bool) -> Result<Plan, u8> {
    valid(cli, l)?;
    let lang = lang_for(l, target).map_err(|e| fail(cli, &e))?;
    l.project.plan(&l.app, &lang, force).map_err(|errors| {
        if cli.json {
            println!("{}", json!({ "ok": false, "errors": errors }));
        } else {
            for e in &errors {
                eprintln!("error: {e}");
            }
        }
        FAILED
    })
}

fn plan_cmd(cli: &Cli, l: &Loaded, target: &Target) -> u8 {
    let plan = match make_plan(cli, l, target, false) {
        Ok(plan) => plan,
        Err(code) => return code,
    };
    if cli.json {
        println!("{}", plan_json(&plan));
    } else {
        print_plan(l, &plan);
        let unwritten = l.project.unwritten(&l.app, &plan.lang);
        if !unwritten.is_empty() {
            println!(
                "\nNote: {} not written in {} yet: {}. `apply` will refuse until they are.",
                count(unwritten.len(), "native function is", "native functions are"),
                plan.lang,
                unwritten.join(", ")
            );
        }
    }
    OK
}

/// Register the generated provider in the app's provider list, once.
///
/// This is the only hand-owned file Highlevel touches: one line, so that
/// everything else stays in files of its own.
fn wire_provider(project: &Project) -> Result<bool, String> {
    const FILE: &str = "bootstrap/providers.php";
    const CLASS: &str = "App\\Providers\\HighlevelServiceProvider::class";
    let Some(text) = project.read(FILE) else { return Ok(false) };
    if text.contains("HighlevelServiceProvider") {
        return Ok(false);
    }
    let Some(end) = text.rfind("];") else {
        return Err(format!("could not find the provider list in {FILE}; add {CLASS} to it by hand."));
    };
    let mut out = text[..end].trim_end().to_string();
    if !out.ends_with(',') && !out.ends_with('[') {
        out.push(',');
    }
    out.push_str(&format!("\n    {CLASS},\n{}", &text[end..]));
    project.write(FILE, &out)?;
    Ok(true)
}

fn uses_token_auth(spec: &Spec) -> bool {
    spec.apis.iter().any(|a| a.auth == ast::Auth::Token)
}

fn has_package(project: &Project, package: &str) -> bool {
    project.read("composer.json").is_some_and(|t| t.contains(&format!("\"{package}\"")))
}

/// What the person running `apply` has agreed to.
#[derive(Clone, Copy)]
struct Consent {
    destructive: bool,
    stubs: bool,
    breaking: bool,
    force: bool,
}

fn apply(cli: &Cli, l: &Loaded, target: &Target, consent: Consent) -> u8 {
    let Consent { destructive, stubs, breaking, force } = consent;
    if let Err(code) = valid(cli, l) {
        return code;
    }
    let lang = match lang_for(l, target) {
        Ok(lang) => lang,
        Err(e) => return fail(cli, &e),
    };
    // Every declared function exists in every language, at least as a stub.
    let new_stubs = match l.project.ensure_stubs(&l.app) {
        Ok(created) => created,
        Err(e) => return fail(cli, &e),
    };
    let unwritten = l.project.unwritten(&l.app, &lang);
    if !unwritten.is_empty() && !stubs {
        let ready: Vec<&str> = check::LANGUAGES
            .iter()
            .copied()
            .filter(|lang| l.project.unwritten(&l.app, lang).is_empty())
            .collect();
        if cli.json {
            println!(
                "{}",
                json!({ "ok": false, "error": "native functions not written", "lang": lang, "missing": unwritten, "ready_languages": ready })
            );
        } else {
            eprintln!("error: these native functions are not written in {lang} yet:");
            for name in &unwritten {
                eprintln!("  {name}   {}", Project::body_path(name, &lang));
            }
            eprintln!("Write them before generating. Each file holds a stub that says what to replace.");
            if !ready.is_empty() {
                eprintln!("Every function is written in: {}.", ready.join(", "));
            }
            eprintln!("To try the app with the stubs in place, pass --allow-stubs; a stub fails with \"not written yet\" when called.");
        }
        return FAILED;
    }
    let plan = match make_plan(cli, l, target, force) {
        Ok(plan) => plan,
        Err(code) => return code,
    };
    let conflicts = plan.count(Action::Conflict);
    let losing: Vec<String> =
        plan.changes.iter().filter(|c| c.destructive()).map(|c| c.describe()).collect();
    let broken: Vec<&str> =
        plan.api_changes.iter().filter(|c| c.breaking).map(|c| c.text.as_str()).collect();
    let unbroken = broken.is_empty() || breaking;
    if conflicts > 0 || (!losing.is_empty() && !destructive) || !unbroken {
        if cli.json {
            let mut out = plan_json(&plan);
            out["ok"] = json!(false);
            out["error"] = json!(if conflicts > 0 {
                "escaped files"
            } else if !unbroken {
                "breaking API changes"
            } else {
                "destructive changes"
            });
            println!("{out}");
        } else {
            print_plan(l, &plan);
            if conflicts > 0 {
                eprintln!(
                    "\nerror: {} (marked `!`) and would be overwritten. Move your changes out of generated files, or pass --force to overwrite them.",
                    count(conflicts, "file has escaped the spec", "files have escaped the spec")
                );
            }
            if !losing.is_empty() && !destructive {
                eprintln!("\nerror: this would lose data: {}. Pass --allow-destructive to go ahead.", losing.join(", "));
            }
            if !unbroken {
                eprintln!(
                    "\nerror: this would break clients of the API as it was last applied: {}. Pass --allow-breaking to go ahead.",
                    broken.join("; ")
                );
            }
            eprintln!("Nothing was changed.");
        }
        return FAILED;
    }
    if let Err(e) = l.project.apply(&plan) {
        return fail(cli, &e);
    }
    let wired = match wire_provider(&l.project) {
        Ok(wired) => wired,
        Err(e) => return fail(cli, &e),
    };

    let mut next: Vec<String> = Vec::new();
    if uses_token_auth(&l.spec) {
        if !has_package(&l.project, "laravel/sanctum") {
            next.push("The API uses token auth: run `php artisan install:api` to add Laravel Sanctum.".into());
        }
        if l.project.read("app/Models/User.php").is_some_and(|t| !t.contains("HasApiTokens")) {
            next.push("Add the `HasApiTokens` trait to App\\Models\\User so users can be issued tokens.".into());
        }
    }
    // A named connection needs its settings before the first migration runs.
    let config_changed = plan
        .files
        .iter()
        .any(|f| f.path == "config/highlevel.php" && f.action != Action::Unchanged);
    if config_changed {
        for (name, driver) in l.spec.connections() {
            let hint = if driver == "sqlite" {
                format!(" (by default the file database/{name}.sqlite, which must exist)")
            } else {
                String::new()
            };
            next.push(format!(
                "Set DB_{}_* in .env for the `{name}` connection{hint}.",
                name.to_uppercase()
            ));
        }
    }
    if !l.project.root.join("artisan").exists() {
        next.push("This folder is not a Laravel app; the generated code needs one around it.".into());
    }
    if !plan.changes.is_empty() {
        next.push("Run `php artisan migrate` to apply the schema changes.".into());
    }
    if cli.json {
        let mut out = plan_json(&plan);
        out["applied"] = json!(true);
        out["stubs_created"] = json!(new_stubs);
        out["provider_registered"] = json!(wired);
        out["next"] = json!(next);
        println!("{out}");
        return OK;
    }
    print_plan(l, &plan);
    if !plan.is_empty() {
        println!("Applied.");
    }
    for path in &new_stubs {
        println!("Wrote stub {path}");
    }
    if wired {
        println!("Registered App\\Providers\\HighlevelServiceProvider in bootstrap/providers.php.");
    }
    if !unwritten.is_empty() {
        println!("Warning: generated with stubs for: {}.", unwritten.join(", "));
    }
    for line in &next {
        println!("Next: {line}");
    }
    OK
}

// ------------------------------------------------------------ state

/// The files in highlevel/state, each checked against its recorded hash,
/// and the schema checked against the batch records.
fn state_cmd(cli: &Cli, l: &Loaded, repair: bool) -> u8 {
    if let Err(code) = valid(cli, l) {
        return code;
    }
    let p = &l.project;
    let mut repaired = false;
    if repair {
        if let Err(e) = p.repair_state(&l.app) {
            return fail(cli, &e);
        }
        repaired = true;
    }
    let manifest = match p.manifest() {
        Ok(m) => m,
        Err(e) => return fail(cli, &e),
    };
    let escaped = p.escaped().unwrap_or_default();
    let mut rows: Vec<(String, &str)> = vec![(format!("{}/files.json", project::STATE), "hashes of every generated file")];
    for path in manifest.files.keys().filter(|f| f.starts_with(project::STATE)) {
        let state = if p.read(path).is_none() {
            "missing"
        } else if escaped.contains(path) {
            "edited by hand"
        } else {
            "intact"
        };
        rows.push((path.clone(), state));
    }
    let schema = p.verify_state();
    let app = p.app().unwrap_or_default();
    let in_step = app == l.app;
    let ok = schema.is_ok() && rows.iter().all(|(_, s)| *s != "missing" && *s != "edited by hand");
    if cli.json {
        let files: Vec<_> = rows.iter().skip(1).map(|(f, s)| json!({ "file": f, "state": s })).collect();
        println!(
            "{}",
            json!({
                "ok": ok,
                "repaired": repaired,
                "files": files,
                "schema_matches_batches": schema.is_ok(),
                "problem": schema.as_ref().err(),
                "batches": p.batch_count(),
                "app_matches_spec": in_step,
            })
        );
        return if ok { OK } else { FAILED };
    }
    if repaired {
        println!("Rebuilt {}/schema.json from the batch records.\n", project::STATE);
    }
    if manifest.files.is_empty() {
        println!("No state yet. `highlevel apply` writes it to {}/.", project::STATE);
        return OK;
    }
    let width = rows.iter().map(|(f, _)| f.len()).max().unwrap_or(0);
    for (file, state) in &rows {
        println!("  {file:<width$}  {state}");
    }
    println!();
    match &schema {
        Ok(()) => println!(
            "The schema matches its {}.",
            count(p.batch_count() as usize, "batch record", "batch records")
        ),
        Err(e) => println!("error: {e}"),
    }
    if in_step {
        println!("The app manifest matches the spec.");
    } else {
        println!("The spec has changed since the last apply. Run `highlevel plan` to see how.");
    }
    if ok {
        OK
    } else {
        FAILED
    }
}

// ------------------------------------------------------------ status

fn status(cli: &Cli, l: &Loaded) -> u8 {
    if let Err(code) = valid(cli, l) {
        return code;
    }
    let s = &l.spec;
    let p = &l.project;
    let targets = s.targets();
    let resources: usize = s.apis.iter().map(|a| a.resources.len()).sum();
    let manifest = p.manifest().unwrap_or_default();

    // A language can be generated when it has an emitter and no function is missing.
    let languages: Vec<serde_json::Value> = check::LANGUAGES
        .iter()
        .map(|lang| {
            let unwritten = p.unwritten(&l.app, lang);
            let emitter = gen::has_emitter(lang);
            json!({
                "lang": lang,
                "target": targets.iter().any(|t| t == lang),
                "emitter": emitter,
                "unwritten": unwritten,
                "can_generate": emitter && unwritten.is_empty(),
            })
        })
        .collect();
    let natives: Vec<serde_json::Value> = s
        .natives
        .iter()
        .map(|n| {
            let mut row = json!({ "name": n.name });
            for lang in check::LANGUAGES {
                row[lang] = json!(p.body_state(&n.name, lang));
            }
            row
        })
        .collect();
    let pending = p.plan(&l.app, &targets[0], false).ok();
    let escaped = p.escaped().unwrap_or_default();
    let laravel = json!({
        "app": p.root.join("artisan").exists(),
        "provider_registered": p.read("bootstrap/providers.php").is_some_and(|t| t.contains("HighlevelServiceProvider")),
        "sanctum": if uses_token_auth(s) { json!(has_package(p, "laravel/sanctum")) } else { json!(null) },
    });

    if cli.json {
        println!(
            "{}",
            json!({
                "ok": true,
                "app": app_name(s),
                "version": VERSION,
                "root": p.root.display().to_string(),
                "targets": targets,
                "counts": {
                    "entities": s.entities.len(), "resources": resources, "jobs": s.jobs.len(),
                    "schedules": s.schedules.len(), "native_functions": s.natives.len(),
                },
                "generated_files": manifest.files.len(),
                "languages": languages,
                "native_functions": natives,
                "laravel": laravel,
                "connections": l.app.connections,
                "domains": s.domains(),
                "escaped": escaped,
                "pending": pending.as_ref().map(plan_json),
            })
        );
        return OK;
    }

    println!("{} (Highlevel {VERSION})", app_name(s));
    println!("  folder     {}", p.root.display());
    println!(
        "  spec       {}, {}, {}, {}, {}",
        count(s.entities.len(), "entity", "entities"),
        count(resources, "API resource", "API resources"),
        count(s.jobs.len(), "job", "jobs"),
        count(s.schedules.len(), "schedule", "schedules"),
        count(s.natives.len(), "native function", "native functions"),
    );
    println!("  targets    {}", targets.join(", "));
    println!("  generated  {}", count(manifest.files.len(), "file", "files"));

    println!("\nLanguages");
    for lang in check::LANGUAGES {
        let unwritten = p.unwritten(&l.app, lang);
        let state = if !gen::has_emitter(lang) {
            "emitter planned for v0.5".to_string()
        } else if unwritten.is_empty() {
            "can be generated".to_string()
        } else {
            format!("blocked: {} not written ({})", count(unwritten.len(), "function", "functions"), unwritten.join(", "))
        };
        let mark = if targets.iter().any(|t| t == lang) { "*" } else { " " };
        println!("  {mark} {lang:<5} {state}");
    }
    println!("  (* = a target of this app)");

    if !s.natives.is_empty() {
        let width = s.natives.iter().map(|n| n.name.len()).max().unwrap_or(0).max(8);
        println!("\nNative functions");
        println!("  {:<width$}  {:<8} {:<8} {:<8}", "", "php", "go", "rust");
        for n in &s.natives {
            let cell = |lang| match p.body_state(&n.name, lang) {
                BodyState::Written => "written",
                BodyState::Stub => "stub",
                BodyState::Missing => "missing",
            };
            println!("  {:<width$}  {:<8} {:<8} {:<8}", n.name, cell("php"), cell("go"), cell("rust"));
        }
    }

    println!("\nLaravel app");
    let yes_no = |ok: bool| if ok { "yes" } else { "no" };
    println!("  Laravel app in this folder     {}", yes_no(laravel["app"] == json!(true)));
    println!("  provider registered            {}", yes_no(laravel["provider_registered"] == json!(true)));
    if uses_token_auth(s) {
        println!("  Sanctum installed (token auth) {}", yes_no(laravel["sanctum"] == json!(true)));
    }

    if !s.domains().is_empty() {
        println!("\nDomains");
        let mut names: Vec<Option<&str>> = s.domains().into_iter().map(Some).collect();
        names.push(None);
        for domain in names {
            let entities = s.entities.iter().filter(|e| e.domain.as_deref() == domain).count();
            let jobs = s.jobs.iter().filter(|j| j.domain.as_deref() == domain).count();
            if domain.is_none() && entities + jobs == 0 {
                continue;
            }
            let (name, folder) = match domain {
                Some(d) => (d, format!("app/Domains/{d}/")),
                None => ("(none)", "app/".to_string()),
            };
            println!(
                "  {name:<12} {:<12} {:<8} {folder}",
                count(entities, "entity", "entities"),
                count(jobs, "job", "jobs")
            );
        }
    }

    let connections = &l.app.connections;
    if connections.len() > 1 {
        println!("\nDatabase connections");
        for (name, driver) in connections {
            let tables = s.entities.iter().filter(|e| e.connection.as_ref().map(|(c, _)| c.as_str()).unwrap_or("default") == name).count();
            println!("  {name:<12} {driver:<8} {}", count(tables, "entity", "entities"));
        }
    }

    if !escaped.is_empty() {
        println!("\nEscaped (edited by hand since they were generated)");
        for path in &escaped {
            println!("  ! {path}");
        }
        println!("  `apply` will not run while these differ. Move the changes into the spec or");
        println!("  into files of your own, or pass --force to overwrite them.");
    }

    println!("\nPending");
    match &pending {
        Some(plan) if plan.is_empty() => println!("  Nothing. The generated code matches the spec."),
        Some(plan) => println!(
            "  {} to create, {} to update, {} to delete, {} in conflict. Run `highlevel plan` to see them.",
            plan.count(Action::Create),
            plan.count(Action::Update),
            plan.count(Action::Delete),
            plan.count(Action::Conflict)
        ),
        None => println!("  The plan cannot be made; run `highlevel plan` to see why."),
    }
    OK
}

// ------------------------------------------------------------ add

fn add_cmd(cli: &Cli, l: &Loaded, add: &Add) -> u8 {
    if let Err(code) = valid(cli, l) {
        return code;
    }
    let ctx = ops::Ctx { project: &l.project, sources: &l.sources, spec: &l.spec };
    let edit = match add {
        Add::Entity { name, fields, domain } => ops::add_entity(&ctx, name, domain.as_deref(), fields),
        Add::Field { entity, field } => ops::add_field(&ctx, entity, field),
        Add::Policy { entity, rules } => ops::add_policy(&ctx, entity, rules),
        Add::Resource { entity, api, fields, only, filter, sort } => ops::add_resource(
            &ctx,
            &ops::ResourceArgs { entity, api, fields, only, filter, sort },
        ),
        Add::Native { name, params, returns, uses } => ops::add_native(
            &ctx,
            &ops::NativeArgs { name, params, returns: returns.as_deref(), uses },
        ),
        Add::Job { name, params, sync, timeout, queue, retries, steps, domain } => ops::add_job(
            &ctx,
            &ops::JobArgs {
                name,
                domain: domain.as_deref(),
                params,
                sync: *sync,
                timeout: *timeout,
                queue: queue.as_deref(),
                retries: *retries,
                steps,
            },
        ),
        Add::Schedule { cadence, job, sync, timezone } => ops::add_schedule(
            &ctx,
            &ops::ScheduleArgs { cadence, job, sync: *sync, timezone: timezone.as_deref() },
        ),
    };
    let result = edit.and_then(|edit| ops::commit(&ctx, &edit).map(|_| edit));
    match result {
        Ok(edit) => {
            if cli.json {
                println!("{}", json!({ "ok": true, "file": edit.path, "added": edit.summary }));
            } else {
                println!("Added {} in {}", edit.summary, edit.path);
                println!("Run `highlevel plan` to see what it generates.");
            }
            OK
        }
        Err(ops::Failure::Usage(message)) => fail(cli, &message),
        Err(ops::Failure::Invalid { diags, sources }) => {
            if cli.json {
                let list: Vec<_> = diags.iter().map(diag_json).collect();
                println!("{}", json!({ "ok": false, "diagnostics": list }));
            } else {
                print_diags(&diags, &sources);
            }
            FAILED
        }
    }
}

// ------------------------------------------------------------ routes, schedules

fn routes(cli: &Cli, l: &Loaded) -> u8 {
    if let Err(code) = valid(cli, l) {
        return code;
    }
    let rows = &l.app.routes;
    if cli.json {
        println!("{}", json!({ "ok": true, "routes": rows }));
        return OK;
    }
    if rows.is_empty() {
        println!("The spec defines no API endpoints. Add one with `highlevel add resource <Entity>`.");
        return OK;
    }
    let width = rows.iter().map(|r| r.path.len()).max().unwrap_or(0);
    let what = rows.iter().map(|r| r.entity.len() + r.operation.len() + 1).max().unwrap_or(0);
    for r in rows {
        let op = format!("{} {}", r.entity, r.operation);
        println!("{:<6} {:<width$}  {op:<what$}  {}", r.method, r.path, r.allowed);
    }
    OK
}

/// What a registry holds, and where each entry's code was written.
fn registry(cli: &Cli, l: &Loaded, kind: Option<&str>) -> u8 {
    if let Err(code) = valid(cli, l) {
        return code;
    }
    let Some(kind) = kind else {
        let sizes: Vec<(&str, usize)> = app::REGISTRIES
            .iter()
            .map(|k| (*k, l.app.registry(k).map(|rows| rows.len()).unwrap_or(0)))
            .collect();
        if cli.json {
            let map: serde_json::Map<String, serde_json::Value> =
                sizes.iter().map(|(k, n)| (k.to_string(), json!(n))).collect();
            println!("{}", json!({ "ok": true, "registries": map }));
        } else {
            for (k, n) in &sizes {
                println!("{k:<14} {n}");
            }
            println!("\nList one with `highlevel registry <name>`.");
        }
        return OK;
    };
    let kind = if kind == "middlewares" { "middleware" } else { kind };
    let Some(rows) = l.app.registry(kind) else {
        return fail(
            cli,
            &format!("there is no `{kind}` registry. The registries are: {}.", app::REGISTRIES.join(", ")),
        );
    };
    // The files written from each entry, as recorded by the last apply.
    let written = l.project.manifest().unwrap_or_default();
    let files_of = |name: &str| -> Vec<&str> {
        let exact = format!("{kind}/{name}");
        let whole = format!("{kind}/*");
        written
            .files
            .iter()
            .filter(|(_, m)| m.from.as_deref() == Some(exact.as_str()) || m.from.as_deref() == Some(whole.as_str()))
            .map(|(path, _)| path.as_str())
            .collect()
    };
    if cli.json {
        // The entries exactly as app.json holds them, each with its files.
        let stored = serde_json::to_value(&l.app).unwrap_or_default();
        let entries: Vec<serde_json::Value> = stored[kind]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .zip(&rows)
            .map(|(entry, row)| json!({ "name": row.name, "files": files_of(&row.name), "entry": entry }))
            .collect();
        println!("{}", json!({ "ok": true, "registry": kind, "entries": entries }));
        return OK;
    }
    if rows.is_empty() {
        println!("The `{kind}` registry is empty.");
        return OK;
    }
    let width = rows.iter().map(|r| r.name.len()).max().unwrap_or(0);
    let domains = rows.iter().any(|r| r.domain.is_some());
    let dwidth = rows.iter().map(|r| r.domain.as_deref().unwrap_or("-").len()).max().unwrap_or(0);
    for r in &rows {
        let domain = if domains { format!("  {:<dwidth$}", r.domain.as_deref().unwrap_or("-")) } else { String::new() };
        println!("{:<width$}{domain}  {}", r.name, r.about);
        // The routes and services registries each go into one file; naming it per row adds nothing.
        if !matches!(kind, "routes" | "services") {
            for file in files_of(&r.name) {
                println!("    {file}");
            }
        }
    }
    OK
}

fn schedule_list(cli: &Cli, l: &Loaded) -> u8 {
    if let Err(code) = valid(cli, l) {
        return code;
    }
    let zone = l.spec.app.as_ref().and_then(|a| a.timezone.clone()).unwrap_or_else(|| "UTC".into());
    let rows: Vec<serde_json::Value> = l
        .spec
        .schedules
        .iter()
        .map(|s| {
            // A schedule may override the job's own run mode.
            let mode = s.mode.or(l.spec.job(&s.job).map(|j| j.mode)).unwrap_or(ast::RunMode::Async);
            json!({
                "when": s.text.trim(),
                "cron": s.cron,
                "job": s.job,
                "run": mode.name(),
                "timezone": s.timezone.clone().unwrap_or_else(|| zone.clone()),
                "overlap": if s.overlap == ast::Overlap::Skip { "skip" } else { "allow" },
                "servers": if s.one_server { "one" } else { "all" },
                "paused": s.paused,
            })
        })
        .collect();
    if cli.json {
        println!("{}", json!({ "ok": true, "schedules": rows }));
        return OK;
    }
    if rows.is_empty() {
        println!("No schedules. Add one with `highlevel add schedule \"daily at 02:00\" <Job>`.");
        return OK;
    }
    let text = |row: &serde_json::Value, key: &str| row[key].as_str().unwrap_or("").to_string();
    let w_when = rows.iter().map(|r| text(r, "when").len()).max().unwrap_or(0).max(4);
    let w_job = rows.iter().map(|r| text(r, "job").len()).max().unwrap_or(0).max(3);
    println!("{:<w_when$}  {:<13}  {:<w_job$}  {:<5}  {:<10}  NOTES", "WHEN", "CRON", "JOB", "RUN", "TIMEZONE");
    for r in &rows {
        let mut notes = Vec::new();
        if r["paused"] == json!(true) {
            notes.push("paused");
        }
        if r["overlap"] == json!("allow") {
            notes.push("overlap allowed");
        }
        if r["servers"] == json!("all") {
            notes.push("every server");
        }
        println!(
            "{:<w_when$}  {:<13}  {:<w_job$}  {:<5}  {:<10}  {}",
            text(r, "when"),
            text(r, "cron"),
            text(r, "job"),
            text(r, "run"),
            text(r, "timezone"),
            notes.join(", ")
        );
    }
    OK
}
