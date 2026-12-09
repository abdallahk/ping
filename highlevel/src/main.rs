//! Highlevel: an app described in JSON in, ordinary Laravel code out.

/// A sentence the console shows that the server writes: Setup's notes on a
/// tool, the agent's sign-in, a page component's help. Each language's
/// catalogue says it (src/console/i18n), and the page says it in its own
/// language as it arrives. With values, it is `format!`'s, written with
/// names: `said!("{name} is not found on this computer.", name = tool.name)`.
macro_rules! said {
    ($text:literal) => {
        $text
    };
    ($text:literal, $($value:tt)*) => {
        format!($text, $($value)*)
    };
}

/// Every line the CLI prints is painted for a terminal on its way out, and
/// written as it is anywhere else: `term` says how.
macro_rules! println {
    () => {
        $crate::term::line("")
    };
    ($($arg:tt)*) => {
        $crate::term::line(&format!($($arg)*))
    };
}

/// As `println!`, to standard error.
macro_rules! print {
    ($($arg:tt)*) => { $crate::term::part(&format!($($arg)*)) };
}
macro_rules! eprint {
    ($($arg:tt)*) => { $crate::term::error_part(&format!($($arg)*)) };
}
macro_rules! eprintln {
    () => {
        $crate::term::error_line("")
    };
    ($($arg:tt)*) => {
        $crate::term::error_line(&format!($($arg)*))
    };
}

mod acp;
mod app;
mod attach;
mod brand;
mod cadence;
mod changelog;
mod check;
mod clash;
mod conform;
mod agent;
mod console;
mod create;
mod deploy;
mod dev;
mod diag;
mod doctor;
mod dry;
mod gen;
mod git;
mod icons;
mod kit;
mod logic;
mod make;
mod mcp;
mod modules;
mod names;
mod ops;
mod pages;
mod project;
mod schema;
mod setup;
mod source;
mod stdlib;
mod term;
mod textdiff;
mod ui;
mod wiring;
mod wizard;

use app::AppManifest;
use clap::{Args, FromArgMatches, Parser, Subcommand};
use diag::Diagnostic;
use source::{Files, Source};
use project::{Action, BodyState, Plan, Project, DIR, VERSION};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const SPEC_GUIDE: &str = include_str!("../docs/spec.md");

#[derive(Parser)]
#[command(
    name = "highlevel",
    version,
    about = "Describe an app as JSON entries; get ordinary Laravel code.",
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

#[derive(clap::Args)]
struct DeployArgs {
    #[command(subcommand)]
    what: Option<DeployCmd>,
}

#[derive(Subcommand)]
enum DeployCmd {
    /// Where the app is deployed: its application, its address and its latest deployments
    Status,
    /// The build and deploy steps of a deployment, with what each printed (default: the latest)
    Logs {
        /// The deployment's id, as `deploy status` lists it
        id: Option<String>,
    },
    /// Make the app's application on Laravel Cloud, with a database, and deploy it the first time
    Ship {
        /// The application's name (default: the folder's)
        #[arg(long)]
        name: Option<String>,
        /// The region it runs in (default: us-east-2)
        #[arg(long)]
        region: Option<String>,
        /// Its database: mysql, postgres or none (default: postgres for an app on Postgres, else mysql)
        #[arg(long)]
        database: Option<String>,
    },
}

#[derive(Subcommand)]
enum Cmd {
    /// Make a new app from its language's starter kit, with its entries and its pages, ready to run
    ///
    /// PHP is made from Laravel's React starter kit (`composer create-project`)
    /// with the UI SDK's files over it (`npx shadcn add …/php-react`); Go and Rust
    /// by the Laravel CLI (`laravel new --go`, `--rust`) with theirs. Each step is
    /// printed and run in turn. If one fails, running `new` again carries on from it.
    /// Without a name, it makes the app in this folder, which may be empty (but
    /// for .git) or hold only highlevel/: around entries, it makes the app
    /// around them. The kit is made in .highlevel-new/, inside it, then moved up.
    /// At a terminal, in a folder with nothing in it yet and with none of
    /// --lang, --from, --no-pages and --bare, it asks the language and the pages.
    /// Where their policies name roles, it makes the first admin last
    /// (`highlevel:user`) and says how to sign in, with the password, once.
    New {
        /// The app's folder, made in this one; leave it out, or give `.`, to make the app in this folder
        name: Option<String>,
        /// The app's language: php, go or rust (default: php, or the language of the kit given with --from)
        #[arg(long, value_name = "php|go|rust")]
        lang: Option<String>,
        /// Make the app from a copy of a starter kit on this machine (your own fork, or one to work offline)
        #[arg(long, value_name = "PATH")]
        from: Option<PathBuf>,
        /// Leave the pages off: the API alone
        #[arg(long)]
        no_pages: bool,
        /// Only create the folder and its highlevel/ folder; make no app around them
        #[arg(long, conflicts_with = "from")]
        bare: bool,
        /// The first admin's email: made last, to sign in with (asked at a terminal where the policies name roles)
        #[arg(long, value_name = "EMAIL", conflicts_with = "bare")]
        admin: Option<String>,
        /// Ask nothing: the language is PHP, and the app has its pages, unless the flags say otherwise
        #[arg(short, long)]
        yes: bool,
    },
    /// Start Highlevel in this folder: its highlevel/ entries, in an app made from a starter kit or with no app yet
    ///
    /// In a folder with no app yet, at a terminal and with none of the flags
    /// below, it asks for the app's name, its language, its database and
    /// whether it has pages, each with its answer in brackets for Enter to take.
    Init {
        /// App name (default: the folder name)
        #[arg(long)]
        name: Option<String>,
        /// The language to generate (default: the kit's in this folder, or php)
        #[arg(long, value_name = "php|go|rust")]
        lang: Option<String>,
        /// The app's database: sqlite, mysql, mariadb, pgsql or sqlsrv (default: sqlite)
        #[arg(long, value_name = "DRIVER")]
        database: Option<String>,
        /// Turn on the pages: API v1, and a list, a form and a record page for each model it serves
        #[arg(long)]
        pages: bool,
        /// Ask nothing: take the answers in brackets (with the pages on)
        #[arg(short, long)]
        yes: bool,
    },
    /// Say what the app still needs around its generated code, with the command or line for each
    ///
    /// The kit in the folder, the toolchain, packages such as Laravel Sanctum,
    /// settings in .env, migrations and the built pages: per language, each
    /// checked, and each step still to do given exactly. Nothing is changed.
    /// The exit code is 1 while a step is still to do.
    Doctor {
        /// Only this language (default: every one of the app's targets)
        #[arg(long, value_name = "php|go|rust")]
        lang: Option<String>,
    },
    /// Check what a kind of app needs on this computer, and install what is missing, asking before each
    ///
    /// PHP apps need PHP, Composer, Node.js and pnpm; Go apps the Laravel
    /// CLI, Go and Node.js; Rust apps the Laravel CLI, Rust, a C compiler and
    /// Node.js. Each tool that is missing is installed by its own installer,
    /// into your home folder, once you answer yes: the same installs as
    /// Setup in the console. Away from a terminal, and without `--yes`,
    /// it shows how each kind of app stands and installs nothing.
    Setup {
        /// The kind of app to set up for (asked at a terminal)
        #[arg(long, value_name = "php|go|rust")]
        stack: Option<String>,
        /// An agent to install too (asked at a terminal; none with --yes)
        #[arg(long, value_name = "claude|opencode|grok|none")]
        agent: Option<String>,
        /// Ask nothing: install what the stack is missing (PHP's, unless --stack says otherwise)
        #[arg(short, long)]
        yes: bool,
    },
    /// The languages the app is generated in
    #[command(subcommand)]
    Target(TargetCmd),
    /// Check the app's entries and report every problem
    Check,
    /// Rewrite the source files in the standard layout, changing nothing they say
    Format,
    /// Show what is built, what can be generated, and what is pending
    Status,
    /// Show what `apply` would change, without changing anything
    Plan(Target),
    /// Generate code from the app's entries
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
        /// List every file written, not only how many
        #[arg(long, short)]
        verbose: bool,
        /// Write the code with no app here to run it; `highlevel new` makes the app around it later, while the files are as written
        #[arg(long)]
        no_app: bool,
    },
    /// Check the stored state in highlevel/state, and rebuild it if asked
    State {
        /// Rebuild schema.json from the batch records
        #[arg(long)]
        repair: bool,
    },
    /// Add something to the app
    #[command(subcommand)]
    Add(Add),
    /// Remove something from the app, with what exists only for it
    #[command(subcommand)]
    Remove(Remove),
    /// Rename something, everywhere it is named, keeping its data
    #[command(subcommand)]
    Rename(Rename),
    /// Change something in place
    #[command(subcommand)]
    Change(Change),
    /// Write an entry file as given, if the app is valid with it: `highlevel write highlevel/models/Order.json < Order.json`
    Write {
        /// The entry file. Without it, the content maps files to what each holds, and `null` deletes one
        file: Option<String>,
        /// The JSON to write (default: read from standard input)
        #[arg(long)]
        content: Option<String>,
        /// Delete the file instead
        #[arg(long, conflicts_with = "content", requires = "file")]
        delete: bool,
    },
    /// Show how the entries differ from the app as last applied; or, given a
    /// file Highlevel writes, how the file differs from what Highlevel last wrote to it
    Diff {
        /// A file Highlevel writes, edited by hand or ejected
        file: Option<String>,
        /// Compare the file with what the next apply would write, changes to the entries included
        #[arg(long, requires = "file")]
        next: bool,
        #[command(flatten)]
        target: Target,
    },
    /// List the API endpoints the app defines
    Routes,
    /// Dry-run one way into the app: an endpoint, a job, an action, an event, a command or the schedule
    ///
    /// Plays it from the entries against sample records held in memory, and
    /// reports each check and step, the answer, and what would have been
    /// written, sent and queued. Nothing is touched, and no PHP is run.
    Try {
        /// What to try: `POST /api/v1/orders/1/pay`, `job <Name>`, `action <Name>`, `event <Name> [id]`, `command <name>` (`-- --queue` to hand its job to the queue), or `schedule` (the tasks due at --now)
        #[arg(required = true)]
        entry: Vec<String>,
        /// Who is calling: `guest`, a user's id, or a role (default: the first user the policy lets in)
        #[arg(long = "as", value_name = "WHO")]
        who: Option<String>,
        /// What is sent, as a JSON object: the body, the query, or the arguments by name
        #[arg(long, value_name = "JSON")]
        data: Option<String>,
        /// The records to start from, as JSON by model, or `@file`: {"Order": [{"id": 1, "status": "paid"}]}
        #[arg(long, value_name = "JSON")]
        records: Option<String>,
        /// What a function that cannot run in a dry run returns, as JSON by name: {"prune_drafts": 4}
        #[arg(long, value_name = "JSON")]
        pretend: Option<String>,
        /// The moment it is played at: 2026-03-14 or "2026-03-14 09:30" (default: now)
        #[arg(long, value_name = "WHEN")]
        now: Option<String>,
    },
    /// Play every endpoint's dry run against the running app, and hold the app to it
    ///
    /// Each case starts from the same records at the same moment, and its
    /// status, its body and the records afterwards must fit what the dry run
    /// gives. Without --host, the language's conformance host is started in
    /// the project on databases of its own, and stopped after.
    Conform {
        /// An app already served by its conformance host: `127.0.0.1:8765`
        #[arg(long, value_name = "ADDRESS")]
        host: Option<String>,
        /// Only the cases whose name has this: `orders`, `as a guest`
        #[arg(long, value_name = "TEXT")]
        only: Option<String>,
        /// The language whose app is played (default: the one last applied)
        #[arg(long, value_name = "php|go|rust")]
        lang: Option<String>,
    },
    /// Print the OpenAPI document of an API version, as the entries now define it
    Openapi {
        /// The API version (default: the only one, or v1)
        #[arg(long)]
        api: Option<String>,
        /// Print a Postman collection of it in its place: a folder for each model, and signing in kept for every request
        #[arg(long)]
        postman: bool,
    },
    /// Take generated files out of Highlevel's hands: a file, an entry's files, or all of them
    Eject {
        /// A file (`app/Highlevel/Generated/Domains/Sales/Models/Order.php`) or an entry as the
        /// registry names it (`models/Order`): every file written from it
        targets: Vec<String>,
        /// Leave Highlevel altogether: no file says it is generated any more, and highlevel/state goes
        #[arg(long)]
        all: bool,
        /// Go ahead with --all
        #[arg(long)]
        yes: bool,
        /// Eject the generated base under a class of yours too: it then no longer follows the entries
        #[arg(long)]
        base: bool,
    },
    /// List a registry: models, policies, events, jobs, commands, services, …
    Registry {
        /// The registry to list. Without it, every registry and its size.
        kind: Option<String>,
    },
    /// List the functions a step can call: the standard ones and the app's own
    Functions {
        /// Only the functions whose name starts with this, such as `str`
        prefix: Option<String>,
    },
    /// List the modules: prebuilt, tested actions for Stripe, Slack, Claude and other services, added with `add module`
    Modules {
        /// One module: what it adds, and the settings it reads from .env
        name: Option<String>,
    },
    /// Work with schedules
    #[command(subcommand)]
    Schedule(ScheduleCmd),
    /// Run a PHP app, a queue worker and the scheduler, applying the entries whenever they change
    Dev(DevArgs),
    /// Compose the app in the browser: a wizard to start, then storyboards of every model
    Console(ConsoleArgs),
    /// Serve the operations to coding agents over MCP, on standard input and output
    Mcp {
        /// Leave out the tool that deploys: for an agent that is not to deploy on its own
        #[arg(long)]
        no_deploy: bool,
    },
    /// Run the tests of the app's actions, or call any function with arguments
    #[command(subcommand)]
    Fn(FnCmd),
    /// The app's own pages and the design tokens they are drawn with
    #[command(subcommand)]
    Ui(UiCmd),
    /// The app's pages, made of components: list them, show one, or see the data its blocks would read
    #[command(subcommand)]
    Page(PageCmd),
    /// The components pages are made of, and the props each takes
    Components {
        /// One component, with every prop
        name: Option<String>,
    },
    /// Deploy the app to Laravel Cloud, and see where it is deployed
    ///
    /// Runs Laravel Cloud's own CLI, `cloud`, which signs in with the
    /// browser (`cloud auth`) and keeps its token itself. Cloud builds what
    /// the repository's `origin` holds, on GitHub, GitLab or Bitbucket.
    /// Without a subcommand, deploys the application that deploys this
    /// repository, to the environment of this branch, and waits for it to
    /// go live.
    Deploy(DeployArgs),
    /// Move the project to this version of Highlevel, with what it writes differently shown first
    ///
    /// Shows the two versions, the changelog between them, and the plan of what
    /// this version writes differently, as `plan` shows it. Changes nothing;
    /// with --apply, writes it as `apply` does, under the same consents, and
    /// records this version in highlevel/state. Refuses while the entries have
    /// changed since the last apply, unless given --with-entries.
    Upgrade(UpgradeArgs),
}

#[derive(Args)]
struct UpgradeArgs {
    /// Write the code and the state, as `apply` does
    #[arg(long)]
    apply: bool,
    /// Upgrade although the entries have changed since the last apply: one plan holds both
    #[arg(long)]
    with_entries: bool,
    /// With --apply: allow changes that drop tables or columns
    #[arg(long, requires = "apply")]
    allow_destructive: bool,
    /// With --apply: generate even though some native functions are still stubs
    #[arg(long, requires = "apply")]
    allow_stubs: bool,
    /// With --apply: allow API changes that would break existing clients
    #[arg(long, requires = "apply")]
    allow_breaking: bool,
    /// With --apply: overwrite generated files that were edited by hand
    #[arg(long, requires = "apply")]
    force: bool,
    /// Each change in the changelog in full; with --apply, every file written
    #[arg(long, short)]
    verbose: bool,
}

#[derive(Subcommand)]
enum TargetCmd {
    /// Generate the app in another language too: `highlevel target add go`
    Add { lang: String },
    /// Stop generating the app in a language
    Remove { lang: String },
}

#[derive(Args)]
struct Target {
    /// Language to generate (default: the first of the app's targets)
    #[arg(long, value_name = "php|go|rust")]
    lang: Option<String>,
}

#[derive(Args)]
struct DevArgs {
    /// Address the app listens on
    #[arg(long, default_value = "127.0.0.1")]
    host: String,
    /// Port the app listens on
    #[arg(long, default_value_t = 8000)]
    port: u16,
    /// Do not run a queue worker
    #[arg(long)]
    no_queue: bool,
    /// Do not run the scheduler
    #[arg(long)]
    no_schedule: bool,
    /// Do not run Vite, which rebuilds a PHP app's pages as they change
    #[arg(long)]
    no_vite: bool,
    /// Do not migrate the database after applying
    #[arg(long)]
    no_migrate: bool,
    /// Let a change drop tables and columns, and the data in them
    #[arg(long)]
    allow_destructive: bool,
    /// Do not serve the console beside the app
    #[arg(long)]
    no_console: bool,
    /// Port the console listens on; 0 picks a free one
    #[arg(long, default_value_t = 7878)]
    console_port: u16,
    /// Open the console in the browser
    #[arg(long)]
    open: bool,
    /// List every file each apply writes, not only how many
    #[arg(long, short)]
    verbose: bool,
}

#[derive(Args)]
struct ConsoleArgs {
    /// Address the console listens on
    #[arg(long, default_value = "127.0.0.1")]
    host: String,
    /// Port the console listens on; 0 picks a free one
    #[arg(long, default_value_t = 7878)]
    port: u16,
    /// Open the console in the browser
    #[arg(long)]
    open: bool,
}

#[derive(Args)]
struct Rest {
    #[arg(trailing_var_arg = true, allow_hyphen_values = true, hide = true)]
    args: Vec<String>,
}

#[derive(Subcommand)]
enum FnCmd {
    /// Play the tests written with the app's actions, and say which pass
    ///
    /// Each test is a dry run: nothing is written, sent or queued, and no PHP
    /// is run. The exit code is 1 when a test fails.
    Test {
        /// Only the tests of this action
        name: Option<String>,
    },
    /// Call one function and print what it gives back: `fn call str.slug "Hello World"`
    ///
    /// A standard function, a native one or an action. A dry run, as `try` is.
    Call {
        /// The function: `num.round`, `tax_rate`, `PayOrder`
        name: String,
        /// Its arguments, in order. Each is read as JSON when it is JSON, and as text otherwise; a record is its id
        args: Vec<String>,
        /// Who is calling: `guest`, a user's id, or a role
        #[arg(long = "as", value_name = "WHO")]
        who: Option<String>,
        /// The arguments by name, as a JSON object, in place of giving them in order
        #[arg(long, value_name = "JSON")]
        data: Option<String>,
        /// The records to start from, as JSON by model, or `@file`
        #[arg(long, value_name = "JSON")]
        records: Option<String>,
        /// What a function that cannot run in a dry run returns, as JSON by name
        #[arg(long, value_name = "JSON")]
        pretend: Option<String>,
        /// The moment it is played at: 2026-03-14 or "2026-03-14 09:30" (default: now)
        #[arg(long, value_name = "WHEN")]
        now: Option<String>,
    },
}

#[derive(Subcommand)]
enum UiCmd {
    /// What pages there are, where, and every design token with the kit's value beside it
    Show,
    /// Set a design token over the kit's: `ui token primary "oklch(0.55 0.22 263)"`
    ///
    /// Tokens are named as shadcn names them, without the `--`. A light token
    /// changes light mode only, and a dark one dark mode only; a theme token
    /// (fonts) holds in both and is given to Tailwind's @theme.
    Token {
        /// The token: primary, background, radius, chart-1, sidebar-primary, font-sans, …
        name: String,
        /// Any CSS value: oklch(…), #2563eb, 0.5rem, 'Inter', sans-serif
        #[arg(required_unless_present = "reset")]
        value: Option<String>,
        /// theme, light or dark
        #[arg(long, default_value = "light")]
        mode: String,
        /// Give the token back to the kit
        #[arg(long, conflicts_with = "value")]
        reset: bool,
    },
    /// Bring in a theme made for shadcn: a registry item (`registry:theme`) or its `cssVars`
    ///
    /// From a file, from standard input with `-`, or given with --theme. What
    /// says the same as the kit is left out. It takes the place of the tokens
    /// there are, unless --merge.
    Import {
        /// A JSON file, or `-` for standard input
        file: Option<String>,
        /// The theme itself, as JSON
        #[arg(long, value_name = "JSON", conflicts_with = "file")]
        theme: Option<String>,
        /// Keep the tokens there are, and lay the theme's over them
        #[arg(long)]
        merge: bool,
    },
    /// Print the tokens as a shadcn registry item, for `npx shadcn add` in another project
    Export,
    /// How the app is navigated: a sidebar down the side, or a header across the top
    ///
    /// The kit has both layouts; `apply` draws the app in the one named here.
    /// The sidebar's look and what it does when closed are shadcn's own
    /// `variant` and `collapsible`. A link moved to the bottom sits at the
    /// foot of the sidebar, and last in the header. Alone, it says how the
    /// app is navigated and where each link is.
    Nav {
        /// sidebar (vertical) or header (horizontal)
        layout: Option<String>,
        /// How the sidebar sits beside the page: inset, sidebar or floating
        #[arg(long)]
        variant: Option<String>,
        /// What the sidebar does when closed: icon (shrinks to its icons), offcanvas (slides away) or none
        #[arg(long)]
        collapsible: Option<String>,
        /// A heading for each domain in the sidebar, and a menu for each in the header
        #[arg(long, conflicts_with = "no_groups")]
        groups: bool,
        /// Every page a link of its own, in one list
        #[arg(long)]
        no_groups: bool,
        /// Move a link to the foot of the sidebar: a model (Order), a page of the app's own (Overview) or a domain's links (domain:Sales)
        #[arg(long, value_name = "NAME")]
        bottom: Vec<String>,
        /// Move a link back to the top
        #[arg(long, value_name = "NAME")]
        top: Vec<String>,
    },
    /// Light and dark: whether the app has a dark mode, a button for it, and what a first visit gets
    ///
    /// Without a dark mode the app is light whatever the visitor's system
    /// prefers, and Settings has no Appearance page. The button sits in the
    /// top bar and turns light to dark and back; Settings keeps light, dark
    /// and system. Alone, it says how the app is set.
    Appearance {
        /// What a visitor sees before choosing: system, light or dark
        #[arg(long)]
        default: Option<String>,
        /// The app has a dark mode
        #[arg(long, conflicts_with = "no_dark")]
        dark: bool,
        /// The app is light only
        #[arg(long)]
        no_dark: bool,
        /// A light/dark button in the top bar
        #[arg(long, conflicts_with = "no_toggle")]
        toggle: bool,
        /// No button in the top bar: the mode is chosen in Settings
        #[arg(long)]
        no_toggle: bool,
    },
    /// The app's brand: the mark in the sidebar, the header and the sign-in pages, the name beside it, and the browser's icon
    ///
    /// The mark is one or two letters, a lucide icon, or an image (SVG, PNG,
    /// JPEG, WebP or GIF), on a tile of the brand colour (`sidebar-primary`)
    /// as the kit draws its own. The browser's icon is drawn from it. An image
    /// is brought into highlevel/brand/ as SVG. Alone, it says what the brand is.
    Brand {
        /// The name beside the mark (default: the app's name, APP_NAME)
        #[arg(long, conflicts_with_all = ["no_name", "app_name"])]
        name: Option<String>,
        /// The mark alone, as for a logo that holds the name
        #[arg(long, conflicts_with = "app_name")]
        no_name: bool,
        /// The app's name beside the mark again
        #[arg(long)]
        app_name: bool,
        /// One or two letters: S, Hl
        #[arg(long, conflicts_with_all = ["icon", "image", "image_data", "kit_mark"])]
        letters: Option<String>,
        /// A lucide icon, by its lucide-react name: ShoppingBag
        #[arg(long, conflicts_with_all = ["image", "image_data", "kit_mark"])]
        icon: Option<String>,
        /// An image file: SVG, PNG, JPEG, WebP or GIF, at most 1 MB
        #[arg(long, value_name = "FILE", conflicts_with_all = ["image_data", "kit_mark"])]
        image: Option<String>,
        /// The image as a data: URL, in place of a file
        #[arg(long, value_name = "URL", conflicts_with = "kit_mark")]
        image_data: Option<String>,
        /// An image for dark mode, when the light one would not show on it
        #[arg(long, value_name = "FILE", conflicts_with_all = ["image_dark_data", "no_image_dark"])]
        image_dark: Option<String>,
        /// The dark image as a data: URL, in place of a file
        #[arg(long, value_name = "URL", conflicts_with = "no_image_dark")]
        image_dark_data: Option<String>,
        /// The same image in both modes
        #[arg(long)]
        no_image_dark: bool,
        /// The kit's own mark
        #[arg(long)]
        kit_mark: bool,
        /// The mark on a tile of the brand colour
        #[arg(long, conflicts_with = "no_tile")]
        tile: bool,
        /// The mark alone, without a tile
        #[arg(long)]
        no_tile: bool,
        /// The browser's icon drawn from the mark
        #[arg(long, conflicts_with = "no_favicon")]
        favicon: bool,
        /// The kit's own browser icon
        #[arg(long)]
        no_favicon: bool,
        /// The brand back to the kit's; with other options, start from it
        #[arg(long)]
        reset: bool,
        /// Read the images from standard input, as a JSON object of data:
        /// URLs: {"image": "data:…", "image_dark": "data:…"}
        #[arg(long, hide = true)]
        from_stdin: bool,
    },
    /// The shape of the pages: how round the corners are, how close things sit, and how shadows fall
    ///
    /// All three are design tokens: `radius`, Tailwind's `spacing` (the step
    /// that `p-4`, `gap-4` and `h-9` are counted in), and its shadows from
    /// `shadow-2xs` to `shadow-2xl`, in light and dark. Alone, it says what
    /// the shape is.
    Shape {
        /// How round the corners are: a length such as 0.5rem or 8px (the kit's: 0.625rem)
        #[arg(long)]
        radius: Option<String>,
        /// How close things sit: compact, default, comfortable, or a share of the kit's spacing from 0.75 to 1.25
        #[arg(long)]
        density: Option<String>,
        /// How shadows fall: flat, kit or raised
        #[arg(long)]
        shadows: Option<String>,
    },
    /// What marks each model, endpoint, value, domain and notification: a lucide icon, or one of the app's own
    ///
    /// A slot is a model (`Order`), an endpoint of its own (`Order.pay`), a
    /// value of an enum (`Order.status=paid`), a domain (`domain:Sales`) or a
    /// notification (`notification:OrderPaid`). One left out takes an icon
    /// from the words of its name. Alone, it lists every slot and its icon;
    /// with a model alone, that model's. `--add` brings an SVG in as an icon
    /// of the app's own, in highlevel/icons/, named like lucide's.
    Icon {
        /// The slot: Order, Order.pay, Order.status=paid, domain:Sales, notification:OrderPaid
        slot: Option<String>,
        /// The icon: lucide's, by its lucide-react name (Receipt), or one of the app's own
        #[arg(conflicts_with = "reset")]
        icon: Option<String>,
        /// Give the slot its default icon
        #[arg(long, requires = "slot")]
        reset: bool,
        /// Bring an SVG in as an icon of the app's own: --add Ledger ledger.svg
        #[arg(long, num_args = 1..=2, value_names = ["NAME", "FILE"], conflicts_with_all = ["slot", "reset", "remove"])]
        add: Option<Vec<String>>,
        /// The SVG as a data: URL, in place of a file
        #[arg(long, value_name = "URL", requires = "add")]
        add_data: Option<String>,
        /// Take an icon of the app's own out, once nothing is drawn with it
        #[arg(long, value_name = "NAME", conflicts_with_all = ["slot", "reset"])]
        remove: Option<String>,
        /// Read the SVG from standard input, as a JSON object: {"data": "data:…"}
        #[arg(long, hide = true)]
        from_stdin: bool,
    },
}

#[derive(Subcommand)]
enum PageCmd {
    /// Every page: the views of each model's resource and the custom ones
    List,
    /// One page and its blocks, with every default filled in: `page show Overview`, `page show Order.list`
    Show { name: String },
    /// What each block of a page would read, from sample records: `page data Overview --range 90d`
    ///
    /// The blocks are read as the generated controller reads them: the page's
    /// check, each block's policy, its `where`, its range, and what it
    /// computes, in the shapes the page receives. The records are about a
    /// hundred of every model (twice that of one that belongs to another),
    /// made over the past year and most of them lately, or the ones given.
    /// Nothing is touched, and no PHP is run.
    Data {
        /// The page: `Overview`, `Order.list`, `Order.record`
        name: String,
        /// Only this block, by its id
        #[arg(long)]
        block: Option<String>,
        /// The record of a record's page (default: the first)
        #[arg(long)]
        record: Option<u64>,
        /// The range the page is set to: 7d, 30d, 90d, 12m or all (default: the page's own)
        #[arg(long)]
        range: Option<String>,
        /// Who opens it: `guest`, a user's id, or a role (default: the first user the page lets in)
        #[arg(long = "as", value_name = "WHO")]
        who: Option<String>,
        /// What blocks are asked, by id: {"orders": {"search": "ada", "filter": {"status": ["paid"]}, "sort": "-total", "page": 2}}
        #[arg(long, value_name = "JSON")]
        query: Option<String>,
        /// The records to start from, as JSON by model, or `@file`: {"Order": [{"id": 1, "status": "paid"}]}
        #[arg(long, value_name = "JSON")]
        records: Option<String>,
        /// The moment it is read at: 2026-03-14 or "2026-03-14 09:30" (default: now)
        #[arg(long, value_name = "WHEN")]
        now: Option<String>,
    },
}

#[derive(Subcommand)]
enum Remove {
    /// Remove a model, with its policy, events and API entries
    Model { name: String },
    /// Remove a field from a model and from everything that names it
    Field { model: String, field: String },
    /// Remove rules from a model's policy, or the whole policy when none is named
    Policy {
        model: String,
        /// Operations whose rules go: list, show, create, update, delete
        operations: Vec<String>,
    },
    /// Take a model out of the API: its controller, resource and requests
    Resource {
        model: String,
        #[arg(long, default_value = "v1")]
        api: String,
    },
    /// Remove an API version, with the controllers, resources and requests in it
    Api { version: String },
    /// Turn the app's own pages off, with their design tokens
    Ui,
    /// Remove a native function. A body written by hand is kept
    Native { name: String },
    /// Remove a job, with its command, listeners and schedules
    Job { name: String },
    /// Remove an action
    Action { name: String },
    /// Remove a notification
    Notification { name: String },
    /// Stop serving an endpoint: `remove endpoint Order pay`
    Endpoint {
        model: String,
        name: String,
        #[arg(long, default_value = "v1")]
        api: String,
    },
    /// Stop a model from being searched, or a search from looking in the fields named
    Search { model: String, fields: Vec<String> },
    /// Stop a job from starting when a record is created, updated or deleted
    Hook { model: String, on: String, job: String },
    /// Take a job off the schedule: `remove schedule PruneDrafts "daily at 02:00"`
    Schedule {
        job: String,
        /// The cadence, when the job has several schedules
        cadence: Option<String>,
    },
    /// Remove a glossary term
    Term { term: String },
    /// Remove a test from an action: `remove test PayOrder "a draft is paid"`
    Test { action: String, name: String },
    /// Remove a custom page, or give a model's page its default blocks again: `remove page Order.list`
    Page { name: String },
    /// Take out a module and the entries it added: `remove module stripe`
    Module {
        name: String,
        /// Take out the files changed since it was added too
        #[arg(long)]
        force: bool,
    },
    /// Take a block out of a page, with the blocks inside it: `remove block Overview sales`
    Block {
        /// The page: `Overview`, `Order.record`
        page: String,
        /// The block's id, as `page show` gives it
        id: String,
    },
}

#[derive(Subcommand)]
enum Rename {
    /// Rename a model and what is named after it. Its table keeps its rows
    Model { old: String, new: String },
    /// Rename a field wherever it is named. Its column keeps its values
    Field { model: String, old: String, new: String },
    /// Rename a job, with its command, listeners and schedules
    Job { old: String, new: String },
    /// Rename a native function, the steps that call it and its bodies
    Native { old: String, new: String },
    /// Rename an action, the steps that call it and the endpoints that serve it
    Action { old: String, new: String },
    /// Rename a notification and the steps that send it
    Notification { old: String, new: String },
    /// Rename a model's endpoint, with its rule, its buttons and its icon
    Endpoint { model: String, old: String, new: String },
    /// Rename a value of an enum wherever it is named. Its rows take the new name
    Value { model: String, field: String, old: String, new: String },
    /// Rename a domain, with its entries' folder and its icon
    Domain { old: String, new: String },
}

#[derive(Subcommand)]
enum Change {
    /// Give a field a new definition: `change field Order note:text=none`
    Field { model: String, field: String },
    /// Set a block's props, or move it: `change block Overview sales kind=line range=90d`, `change block Overview sales --before orders`
    ///
    /// A value is read as JSON when it is JSON, and as text otherwise;
    /// `prop=null` takes a prop out. A model's page with no entry of its own
    /// is written out from its default blocks first.
    Block {
        /// The page: `Overview`, `Order.list`, `Order.record`
        page: String,
        /// The block's id, as `page show` gives it
        id: String,
        /// Props as prop=value
        props: Vec<String>,
        /// Move it into a grid, a section or a tabs block, by id
        #[arg(long, conflicts_with = "props")]
        into: Option<String>,
        /// The tab it goes into, with --into a tabs block
        #[arg(long, requires = "into")]
        tab: Option<String>,
        /// Move it before another block, by id
        #[arg(long, conflicts_with_all = ["props", "into"])]
        before: Option<String>,
        /// Move it to the end of the page, or of --into
        #[arg(long, conflicts_with_all = ["props", "before"])]
        last: bool,
    },
}

#[derive(Subcommand)]
enum Add {
    /// Add a model: `add model Order total:money 'status:enum(draft,paid)=draft' customer:Customer` (quote a field with brackets for the shell)
    Model {
        name: String,
        /// Fields as name:type[:rule…][=default]: `labels:tags(new,sale):max(3)`,
        /// `manual:file?:accept(pdf):max(2048)`, `body:richtext?`, `specs:keyvalue?`
        fields: Vec<String>,
        /// File the model under a domain, for example Sales
        #[arg(long)]
        domain: Option<String>,
    },
    /// Add a field to a model, its responses and its requests: `add field Order note:text?`
    ///
    /// As the console's Add field form does, the field is shown in the
    /// responses of every API that serves the model (and so in its table),
    /// and asked for in the requests that make and change one (and so in its
    /// forms). --no-show and --no-ask keep it out of them.
    Field {
        model: String,
        /// The field as name:type[:rule…][=default], or its entry as a JSON object
        field: String,
        /// Show it in the model's responses and its table (the default)
        #[arg(long, conflicts_with = "no_show")]
        show: bool,
        /// Keep it out of the model's responses and its table
        #[arg(long)]
        no_show: bool,
        /// Ask for it in the requests that make and change one, and in the forms (the default)
        #[arg(long, conflicts_with = "no_ask")]
        ask: bool,
        /// Keep it out of the requests and the forms
        #[arg(long)]
        no_ask: bool,
    },
    /// Say who may do what: `add policy Order list,show=authenticated delete=role:admin`
    Policy {
        model: String,
        /// Rules as operations=who; who is public, authenticated, role:<name> or owner:<field>, several separated by commas
        #[arg(required = true)]
        rules: Vec<String>,
    },
    /// Expose a model through the API: its requests, resource and controller
    ///
    /// For a model the API serves already, it changes them instead: each
    /// list given takes the place of the one it names.
    Resource {
        model: String,
        /// API version to add it to
        #[arg(long, default_value = "v1")]
        api: String,
        /// Fields its responses show, and so its table (default: id and every stored field). `+gift,-note` changes the list there is
        #[arg(long, value_delimiter = ',', alias = "show", allow_hyphen_values = true)]
        fields: Vec<String>,
        /// Fields its requests take, and so its forms (default: every field that can be written). `+gift,-note` changes the list there is
        #[arg(long, value_delimiter = ',', allow_hyphen_values = true)]
        ask: Vec<String>,
        /// Operations to expose (default: list, show, create, update, delete). Each needs a rule in the model's policy: `add policy Order delete=role:admin`
        #[arg(long, value_delimiter = ',')]
        only: Vec<String>,
        /// Fields clients may filter by
        #[arg(long, value_delimiter = ',')]
        filter: Vec<String>,
        /// Fields clients may sort by
        #[arg(long, value_delimiter = ',')]
        sort: Vec<String>,
    },
    /// Add an API version, or change one: `add api v1 --register`
    Api {
        version: String,
        /// How callers are known: token (the default) or none
        #[arg(long)]
        auth: Option<String>,
        /// Let anyone create an account at auth/register
        #[arg(long, conflicts_with = "no_register")]
        register: bool,
        /// Close auth/register again
        #[arg(long)]
        no_register: bool,
    },
    /// Turn on the app's own pages, on top of a shadcn Laravel starter kit, or change them
    ///
    /// The app is made from the kit: `laravel new my-app --react`, then
    /// `npx shadcn add shadcn/laravel-starter-kits/php-react`.
    Ui {
        /// The kit: react (vue and svelte are planned)
        #[arg(long)]
        kit: Option<String>,
        /// The API whose controllers, requests and resources the pages use (default: the first)
        #[arg(long)]
        api: Option<String>,
        /// A path to serve the pages under, such as admin; `/` for none
        #[arg(long)]
        prefix: Option<String>,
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
        /// Steps, in order. A call is "fn(arg)", "result = fn(arg)" or "fn(arg) when result"; any other step is JSON
        #[arg(long = "do", value_name = "STEP")]
        steps: Vec<String>,
        /// File the job under a domain, for example Sales
        #[arg(long)]
        domain: Option<String>,
    },
    /// Add an action, steps that are called and can give something back: `add action PayOrder --param order:Order --returns Order --do '{"update": "$order", "set": {"status": "paid"}}' --do '{"return": "$order"}'`
    Action {
        name: String,
        /// Parameters as name:type; `Order[]` is a list
        #[arg(long = "param", value_name = "NAME:TYPE")]
        params: Vec<String>,
        /// What it gives back: a type, `Order[]` for a list, `Order?` when it may be nothing
        #[arg(long)]
        returns: Option<String>,
        /// Steps, in order. A call is "fn(arg)", "result = fn(arg)" or "fn(arg) when result"; any other step is JSON
        #[arg(long = "do", value_name = "STEP")]
        steps: Vec<String>,
        /// Do not keep the action's writes in one database transaction
        #[arg(long)]
        no_transaction: bool,
        /// File the action under a domain, for example Sales
        #[arg(long)]
        domain: Option<String>,
    },
    /// Add a notification: `add notification OrderShipped --param order:Order --subject "Order {order.number} has shipped" --line "It is on its way."`
    Notification {
        name: String,
        /// The model it is sent to (default: User)
        #[arg(long)]
        to: Option<String>,
        /// Parameters as name:type
        #[arg(long = "param", value_name = "NAME:TYPE")]
        params: Vec<String>,
        /// How it is sent: mail (the default), database, or both
        #[arg(long, value_delimiter = ',')]
        via: Vec<String>,
        /// The mail's subject; `{order.number}` puts a value in
        #[arg(long)]
        subject: Option<String>,
        /// A line of the mail's text, in order
        #[arg(long = "line", value_name = "TEXT")]
        lines: Vec<String>,
        /// The text of a button under the lines (with --action-url)
        #[arg(long, requires = "action_url")]
        action_text: Option<String>,
        /// Where the button leads
        #[arg(long, requires = "action_text")]
        action_url: Option<String>,
        /// What is kept with a stored notification, as key=value: `order_id=order.id`
        #[arg(long = "data", value_name = "KEY=VALUE")]
        data: Vec<String>,
        /// The title the app's bell shows of a stored one (default: the subject)
        #[arg(long)]
        notice_title: Option<String>,
        /// The line or two under it (default: the mail's lines)
        #[arg(long)]
        notice_body: Option<String>,
        /// Where it leads (default: the button's link, else the page of the record it is given)
        #[arg(long)]
        notice_url: Option<String>,
        /// Its tone in the bell: info, success, warning or danger
        #[arg(long)]
        tone: Option<String>,
        /// Send it from a queue worker instead of in place
        #[arg(long)]
        queued: bool,
        /// File the notification under a domain, for example Sales
        #[arg(long)]
        domain: Option<String>,
    },
    /// Serve an action from a model's API: `add endpoint Order pay PayOrder --allow owner:customer`
    Endpoint {
        model: String,
        /// The endpoint's name, lowercase: `pay` is served at /orders/{id}/pay
        name: String,
        /// The action it runs; on a record, the action takes the record first
        action: String,
        #[arg(long, default_value = "v1")]
        api: String,
        /// get, post (the default), put, patch or delete
        #[arg(long)]
        method: Option<String>,
        /// Serve it on the collection (/orders/summary) instead of on one record
        #[arg(long)]
        collection: bool,
        /// Who may call it: public, authenticated, role:<name> or owner:<field>, several separated by commas
        #[arg(long)]
        allow: Option<String>,
    },
    /// Make a model searchable: `add search Customer name email`
    Search {
        model: String,
        /// The text fields a search looks in
        fields: Vec<String>,
        /// The search engine: database, collection or meilisearch
        #[arg(long)]
        engine: Option<String>,
    },
    /// Start a job when a record is created, updated or deleted: `add hook Order created SendReceipt`
    Hook {
        model: String,
        /// created, updated or deleted
        on: String,
        job: String,
        /// Run the job in place instead of on a queue worker
        #[arg(long)]
        sync: bool,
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
    /// Add a custom page, with a header to start from: `add page Overview --icon LayoutDashboard --range 30d`
    Page {
        /// The page's name, in StudlyCase
        name: String,
        #[arg(long)]
        title: Option<String>,
        /// Where it is, under the pages' prefix (default: from its name)
        #[arg(long)]
        path: Option<String>,
        /// Its icon in the sidebar: a lucide-react name
        #[arg(long)]
        icon: Option<String>,
        /// The range a date control above the blocks starts at: 7d, 30d, 90d, 12m or all
        #[arg(long)]
        range: Option<String>,
        /// Who may open it, as a policy writes it: authenticated, role:admin, or public for anyone (default: signed-in users)
        #[arg(long)]
        allow: Vec<String>,
        /// Keep it out of the sidebar
        #[arg(long)]
        no_nav: bool,
        /// File the page under a domain
        #[arg(long)]
        domain: Option<String>,
    },
    /// Add a block to a page: `add block Overview stat model=Order measure=sum:total --into stats`
    ///
    /// The block is its type and props as prop=value (a value is read as JSON
    /// when it is JSON), or its JSON whole. It gets an id from its title,
    /// label or type when it has none. `components` lists the types and
    /// `components <type>` their props. A model's page with no entry of its
    /// own is written out from its default blocks first.
    Block {
        /// The page: `Overview`, `Order.list`, `Order.record`
        page: String,
        /// The block: `stat model=Order measure=count`, or `'{"type": "stat", "model": "Order"}'`
        #[arg(required = true)]
        block: Vec<String>,
        /// Into a grid, a section or a tabs block, by id
        #[arg(long)]
        into: Option<String>,
        /// The tab it goes into, with --into a tabs block
        #[arg(long, requires = "into")]
        tab: Option<String>,
        /// Before another block, by id
        #[arg(long, conflicts_with = "into")]
        before: Option<String>,
    },
    /// Add a module from the catalogue, or bring one up to its latest version: `add module stripe`. `highlevel modules` lists them
    Module {
        name: String,
        /// Write over the files changed since it was added
        #[arg(long)]
        force: bool,
    },
    /// Explain something in the glossary: `add term Order.total "What the customer pays"`
    Term {
        /// An entry's name, `Model.field`, or `Job.1` for a job's first step
        term: String,
        text: String,
    },
    /// Add a test to an action, or replace the one of that name: `add test PayOrder "a draft is paid" --given '{"order": 1}' --records '{"Order": [{"id": 1, "status": "draft"}]}' --leaves '{"Order": [{"id": 1, "status": "paid"}]}'`
    Test {
        /// The action it tests
        action: String,
        /// What the test shows, in a few words
        name: String,
        /// The arguments by name, as a JSON object. A record is its id
        #[arg(long, value_name = "JSON")]
        given: Option<String>,
        /// Who is calling: `guest`, a user's id, or a role
        #[arg(long = "as", value_name = "WHO")]
        who: Option<String>,
        /// The records to start from, as JSON by model, in place of the sample ones
        #[arg(long, value_name = "JSON")]
        records: Option<String>,
        /// What a function that cannot run in a dry run returns, as JSON by name
        #[arg(long, value_name = "JSON")]
        pretend: Option<String>,
        /// The moment it is played at: 2026-03-14 or "2026-03-14 09:30"
        #[arg(long, value_name = "WHEN")]
        now: Option<String>,
        /// What it gives back: JSON when it is JSON, text otherwise. Of an object, only the keys written are compared
        #[arg(long, value_name = "VALUE", allow_hyphen_values = true)]
        returns: Option<String>,
        /// The message it refuses with
        #[arg(long, value_name = "MESSAGE")]
        fails: Option<String>,
        /// With --fails: the status it refuses with, such as 409
        #[arg(long)]
        status: Option<u16>,
        /// The records as they are left, as JSON by model: each is found by its id, and only the fields written are compared
        #[arg(long, value_name = "JSON")]
        leaves: Option<String>,
        /// A notification it sends, in order. `none` when it must send nothing
        #[arg(long, value_name = "NOTIFICATION")]
        tells: Vec<String>,
        /// A job it starts, in order. `none` when it must start nothing
        #[arg(long, value_name = "JOB")]
        starts: Vec<String>,
        /// A request it sends with http.send, in order: {"method": "POST", "url": "…", "headers": {…}, "body": {…}}. Only the headers and body fields written are compared. `none` when it must send nothing
        #[arg(long, value_name = "JSON")]
        sends: Vec<String>,
    },
}

#[derive(Subcommand)]
enum ScheduleCmd {
    /// List every schedule, the job it runs and how
    List,
    /// Run a job once, now, as a schedule would: `schedule run PruneDrafts`
    Run {
        /// A job that takes no parameters
        job: String,
        /// Hand the job to the queue workers instead of running it here
        #[arg(long)]
        queue: bool,
    },
}

const OK: u8 = 0;
/// The app's entries are invalid, or the command could not do what was asked.
const FAILED: u8 = 1;

/// Every command, in the order a project meets them, each with what it does
/// in a line. `highlevel --help` lists them so; each command's own help says the rest.
const COMMANDS: &[(&str, &[(&str, &str)])] = &[
    (
        "Start",
        &[
            ("dev", "Open the console in your browser; in a project, run the app too"),
            ("new", "Make a new app from a starter kit: PHP, Go or Rust"),
            ("init", "Start Highlevel in this folder, around an app or before one"),
            ("setup", "Install what this computer needs to make apps, asking before each"),
            ("doctor", "Say what the app still needs, with the command for each"),
            ("upgrade", "Move the project to this version of Highlevel"),
        ],
    ),
    (
        "Describe the app",
        &[
            ("add", "Add a model, a field, an endpoint, an action, a page, a module, …"),
            ("change", "Change something in place"),
            ("rename", "Rename something everywhere it is named, keeping its data"),
            ("remove", "Remove something, with what exists only for it"),
            ("write", "Write an entry file as given, if the app is valid with it"),
            ("format", "Rewrite the entries in the standard layout"),
            ("target", "The languages the app is generated in"),
            ("page", "The app's pages: list them, show one, see the data its blocks read"),
            ("ui", "The app's own pages and the design tokens they are drawn with"),
            ("schedule", "Work with schedules"),
        ],
    ),
    (
        "Generate the code",
        &[
            ("check", "Check the entries and report every problem"),
            ("plan", "Show what apply would change, without changing anything"),
            ("apply", "Generate code from the entries"),
            ("diff", "Show how the entries differ from the app as last applied"),
            ("status", "Show what is built, what can be generated, and what is pending"),
            ("state", "Check the stored state, and rebuild it if asked"),
            ("eject", "Take generated files out of Highlevel's hands"),
        ],
    ),
    (
        "Look things up",
        &[
            ("routes", "The API endpoints the app defines"),
            ("registry", "Models, policies, events, jobs, commands, services, …"),
            ("functions", "The functions a step can call: the standard ones and the app's own"),
            ("components", "The components pages are made of, and the props each takes"),
            ("modules", "Prebuilt features and integrations, added with add module"),
            ("openapi", "The OpenAPI document of an API version"),
        ],
    ),
    (
        "Try it",
        &[
            ("try", "Dry-run an endpoint, a job, an action, an event or a command"),
            ("fn", "Run the tests of the app's actions, or call any function"),
            ("conform", "Hold the running app to every endpoint's dry run"),
        ],
    ),
    (
        "Run and ship",
        &[
            ("console", "Compose the app in the browser, without running it"),
            ("deploy", "Deploy the app to Laravel Cloud, and see where it is deployed"),
            ("mcp", "Serve the operations to coding agents over MCP"),
        ],
    ),
];

/// How clap paints what it prints itself: the helps and the errors of the command line.
fn styles() -> clap::builder::Styles {
    use anstyle::{AnsiColor, Style};
    clap::builder::Styles::styled()
        .header(Style::new().bold())
        .usage(Style::new().bold())
        .literal(AnsiColor::Cyan.on_default())
        .placeholder(Style::new().dimmed())
        .error(AnsiColor::Red.on_default().bold())
        .valid(AnsiColor::Green.on_default())
        .invalid(AnsiColor::Yellow.on_default())
}

/// What `highlevel --help` prints: the commands under what they are for,
/// rather than three dozen in a row.
fn root_help() -> String {
    use anstyle::{AnsiColor, Style};
    let head = Style::new().bold();
    let name = AnsiColor::Cyan.on_default();
    let wide = COMMANDS.iter().flat_map(|(_, list)| list.iter()).map(|(command, _)| command.len()).max().unwrap_or(0);
    let mut out = if term::styled() {
        format!("{}  {}\n\n", term::brand(env!("CARGO_PKG_VERSION")), term::dim("describe an app as JSON entries; get ordinary Laravel code"))
    } else {
        String::from("{about}\n\n")
    };
    out.push_str("{usage-heading} {usage}\n");
    for (group, list) in COMMANDS {
        out.push_str(&format!("\n{head}{group}{head:#}\n"));
        for (command, does) in *list {
            out.push_str(&format!("  {name}{command:<wide$}{name:#}  {does}\n"));
        }
    }
    out.push_str(&format!("\n{head}Options{head:#}\n{{options}}\n"));
    out.push_str(&format!(
        "\n{name}highlevel dev{name:#} is where to start. {name}highlevel <command> --help{name:#} says everything a command takes.\n"
    ));
    out
}

/// The command line as clap reads it, with its helps painted and the first of them grouped.
fn command_line() -> clap::Command {
    use clap::CommandFactory;
    Cli::command().styles(styles()).help_template(root_help())
}

#[cfg(test)]
mod command_line_tests {
    use super::*;

    #[test]
    fn the_grouped_help_lists_every_command_once() {
        let listed: Vec<&str> = COMMANDS.iter().flat_map(|(_, list)| list.iter().map(|(name, _)| *name)).collect();
        let command = command_line();
        let real: Vec<&str> = command.get_subcommands().filter(|c| !c.is_hide_set()).map(|c| c.get_name()).collect();
        for name in &real {
            assert_eq!(listed.iter().filter(|l| l == &name).count(), 1, "`{name}` is listed once in the help");
        }
        for name in &listed {
            assert!(real.contains(name), "`{name}` is in the help, and is no command");
        }
        // Each line fits a terminal eighty columns wide.
        let wide = listed.iter().map(|l| l.len()).max().unwrap();
        for (_, list) in COMMANDS {
            for (name, does) in *list {
                assert!(2 + wide + 2 + does.chars().count() <= 80, "`{name}`: {does}");
            }
        }
    }

    #[test]
    fn the_help_without_colour_is_plain_text() {
        let mut command = command_line().color(clap::ColorChoice::Never);
        let help = command.render_help().to_string();
        assert!(help.contains("Start\n  dev "), "{help}");
        assert!(help.contains("\nOptions\n  -C, --project <DIR>"), "{help}");
        assert!(!help.contains('\x1b'), "{help}");
    }
}

fn main() -> ExitCode {
    // `highlevel` alone: where to start, rather than every command.
    if std::env::args_os().len() == 1 {
        return ExitCode::from(start_here());
    }
    let cli = match Cli::from_arg_matches(&command_line().get_matches()) {
        Ok(cli) => cli,
        Err(error) => error.exit(),
    };
    // `highlevel routes | head` ends quietly when the reader has enough, as other tools do.
    // `dev` and `console` keep Rust's default: they have processes to stop before
    // they end, and a browser that closes a connection early is not the end of them.
    #[cfg(unix)]
    if !matches!(cli.command, Cmd::Dev(_) | Cmd::Console(_)) {
        // SAFETY: sets how one signal is handled, before any thread is started.
        unsafe {
            libc::signal(libc::SIGPIPE, libc::SIG_DFL);
        }
    }
    ExitCode::from(run(&cli))
}

/// `setup`: what a kind of app needs on this computer, each missing tool
/// installed once the answer is yes.
fn setup_cmd(cli: &Cli, stack: Option<&str>, agent: Option<&str>, yes: bool) -> u8 {
    if cli.json {
        let mut tools = setup::tools();
        tools["ok"] = json!(true);
        println!("{tools}");
        return OK;
    }
    if let Some(stack) = stack.filter(|s| !["php", "go", "rust"].contains(s)) {
        return fail(cli, &format!("`{stack}` is not a kind of app. Use php, go or rust."));
    }
    if let Some(agent) = agent.filter(|a| !["claude", "opencode", "grok", "none"].contains(a)) {
        return fail(cli, &format!("`{agent}` is not an agent Setup installs. Use claude, opencode, grok or none."));
    }
    let asks = !yes && wizard::terminal();
    let (mut input, mut out) = (std::io::stdin().lock(), anstream::stdout());
    let mut ask = wizard::Ask::new(&mut input, &mut out).at_terminal();
    ask.title(&term::brand(env!("CARGO_PKG_VERSION")), "what this computer needs to make apps");
    if !asks && !yes && stack.is_none() {
        setup::standing(&mut ask);
        return OK;
    }
    if asks {
        ask.say("Each tool is installed by its own installer, into your home folder, and only after a yes. Enter takes the answer in brackets.");
        ask.say("");
    }
    match setup::guide(&mut ask, &setup::Wanted { stack, agent, yes }, asks) {
        Ok(setup::Guided::Ready | setup::Guided::Later) => OK,
        // Asked to install without a word, and something is still missing.
        Ok(setup::Guided::Missing(_)) if yes => FAILED,
        Ok(setup::Guided::Missing(_)) => OK,
        Err(wizard::Ended) => fail(cli, "stopped before every question was answered. What was installed stays; `highlevel setup` carries on."),
    }
}

/// What `highlevel` alone prints: the first command from where it is run,
/// in a project or not, and where every command is listed.
fn start_here() -> u8 {
    let version = env!("CARGO_PKG_VERSION");
    match Project::locate(None) {
        Ok(project) => {
            let root = &project.root;
            if term::styled() {
                println!("{}  {}", term::brand(version), term::dim(&format!("in {}", root.display())));
            } else {
                println!("Highlevel {version}, in the project at {}.", root.display());
            }
            println!();
            if doctor::detect(root).is_some() {
                println!("  highlevel dev       runs the app, with the console beside it");
            } else {
                println!("  highlevel dev       serves the console, whose Make the app makes the app around the entries");
            }
            println!("  highlevel doctor    what the app still needs, with the command for each");
            println!("  highlevel status    what is applied, and what has changed since");
        }
        Err(_) => {
            if term::styled() {
                println!("{}  {}", term::brand(version), term::dim("describe an app as JSON entries; get ordinary Laravel code"));
            } else {
                println!("Highlevel {version}: describe an app as JSON entries; get ordinary Laravel code.");
            }
            println!();
            println!("  highlevel dev        opens the console in your browser: it installs what your stack needs,");
            println!("                       makes your first project, and changes it with you");
            println!("  highlevel setup      or, from the terminal, installs what your stack needs, asking before each");
            println!("  highlevel new shop   and makes an app in ./shop (it asks PHP, Go or Rust)");
        }
    }
    println!();
    println!("`highlevel --help` lists every command.");
    OK
}

/// The command as typed, when it writes to the project: its entries, its
/// code or its state. `None` for a command that only reads.
fn writes(command: &Cmd) -> Option<&'static str> {
    Some(match command {
        Cmd::Target(TargetCmd::Add { .. }) => "target add",
        Cmd::Target(TargetCmd::Remove { .. }) => "target remove",
        Cmd::Apply { .. } => "apply",
        Cmd::State { repair: true } => "state --repair",
        // `eject --all` alone says what leaving would do.
        Cmd::Eject { all: true, yes: false, .. } => return None,
        Cmd::Eject { .. } => "eject",
        Cmd::Add(_) => "add",
        Cmd::Remove(_) => "remove",
        Cmd::Rename(_) => "rename",
        Cmd::Change(_) => "change",
        Cmd::Write { .. } => "write",
        Cmd::Format => "format",
        Cmd::Dev(_) => "dev",
        Cmd::Console(_) => "console",
        Cmd::Upgrade(args) if args.apply => "upgrade --apply",
        Cmd::Ui(UiCmd::Token { .. }) => "ui token",
        // Without an icon, a reset, an --add or a --remove, it lists the icons.
        Cmd::Ui(UiCmd::Icon { icon: None, reset: false, add: None, remove: None, .. }) => return None,
        Cmd::Ui(UiCmd::Icon { .. }) => "ui icon",
        Cmd::Ui(UiCmd::Import { .. }) => "ui import",
        // Without a setting, each of these shows what is set.
        Cmd::Ui(UiCmd::Nav { layout: None, variant: None, collapsible: None, groups: false, no_groups: false, bottom, top }) if bottom.is_empty() && top.is_empty() => return None,
        Cmd::Ui(UiCmd::Nav { .. }) => "ui nav",
        Cmd::Ui(UiCmd::Appearance { default: None, dark: false, no_dark: false, toggle: false, no_toggle: false }) => return None,
        Cmd::Ui(UiCmd::Appearance { .. }) => "ui appearance",
        Cmd::Ui(UiCmd::Shape { radius: None, density: None, shadows: None }) => return None,
        Cmd::Ui(UiCmd::Shape { .. }) => "ui shape",
        Cmd::Ui(UiCmd::Brand {
            name: None,
            no_name: false,
            app_name: false,
            letters: None,
            icon: None,
            image: None,
            image_data: None,
            image_dark: None,
            image_dark_data: None,
            no_image_dark: false,
            kit_mark: false,
            tile: false,
            no_tile: false,
            favicon: false,
            no_favicon: false,
            reset: false,
            from_stdin: false,
        }) => return None,
        Cmd::Ui(UiCmd::Brand { .. }) => "ui brand",
        _ => return None,
    })
}

/// A state a newer Highlevel wrote, in a format this one reads, or a pin to
/// another minor version of Highlevel: a command that only reads runs,
/// after a line that says so; one that writes is refused, as it would write
/// this version's code over what the project is kept to. `upgrade --apply`
/// writes over a pin to an older Highlevel, as that is what moves it. A
/// state this one cannot read is refused as the project is read.
fn held(cli: &Cli) -> Option<u8> {
    // These make a project, or serve tools that each run as a command of their own.
    if matches!(cli.command, Cmd::New { .. } | Cmd::Init { .. } | Cmd::Mcp { .. } | Cmd::Components { .. } | Cmd::Deploy(_)) {
        return None;
    }
    let hold = Project::locate(cli.project.as_deref()).ok()?.hold().ok().flatten()?;
    if hold.moved_by_upgrade() && matches!(&cli.command, Cmd::Upgrade(args) if args.apply) {
        return None;
    }
    match writes(&cli.command) {
        Some(command) => Some(fail(cli, &hold.refusal(Some(command)))),
        None => {
            eprintln!("warning: {}", hold.warning());
            None
        }
    }
}

/// A project with no pin is pinned to this minor version of Highlevel by
/// the first command that writes to it, once that command has done so, and
/// it says so in a line: on standard error beside an answer in JSON.
/// `dev` and the console write through the commands they run, which pin;
/// leaving Highlevel takes no pin.
fn pin_first(cli: &Cli) {
    if writes(&cli.command).is_none() || matches!(cli.command, Cmd::Dev(_) | Cmd::Console(_) | Cmd::Eject { all: true, .. }) {
        return;
    }
    let Ok(project) = Project::locate(cli.project.as_deref()) else { return };
    if project.pin().is_some() || !project.dir().join("app.json").is_file() {
        return;
    }
    match project.set_pin() {
        Ok(()) if cli.json => eprintln!("{}", project::pinned_line()),
        Ok(()) => println!("{}", project::pinned_line()),
        Err(e) => eprintln!("warning: the project could not be pinned to Highlevel {}: {e}", project::shown_minor(project::this_minor())),
    }
}

fn run(cli: &Cli) -> u8 {
    // What `--json` prints is data: no line of it is painted.
    if cli.json {
        term::data();
    }
    if let Some(refused) = held(cli) {
        return refused;
    }
    let code = command(cli);
    if code == OK {
        pin_first(cli);
    }
    code
}

fn command(cli: &Cli) -> u8 {
    match &cli.command {
        Cmd::New { name, lang, from, no_pages, bare, admin, yes } => {
            // At a terminal, with nothing said about the app, `new` asks.
            let ask = !*yes && !cli.json && lang.is_none() && from.is_none() && !*no_pages && !*bare && wizard::terminal();
            new(cli, name.as_deref(), lang.as_deref(), from.as_deref(), !*no_pages, *bare, admin.as_deref(), ask)
        }
        Cmd::Init { name, lang, database, pages, yes } => {
            let root = cli.project.clone().unwrap_or_else(|| PathBuf::from("."));
            let said = name.is_some() || lang.is_some() || database.is_some() || *pages;
            let asks = !said && !cli.json && !root.join(DIR).join("app.json").exists() && doctor::detect(&root).is_none();
            if asks && (*yes || wizard::terminal()) {
                let folder = root.canonicalize().ok().and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string())).unwrap_or_else(|| "app".to_string());
                let answers = if *yes {
                    wizard::Answers { name: Some(wizard::folder_app_name(&folder)), lang: "php".into(), database: Some("sqlite".into()), pages: true }
                } else {
                    let (mut input, mut out) = (std::io::stdin().lock(), anstream::stdout());
                    match wizard::Ask::new(&mut input, &mut out).at_terminal().for_init(&folder) {
                        Ok(answers) => answers,
                        Err(wizard::Ended) => return fail(cli, "stopped before every question was answered. Nothing was written."),
                    }
                };
                if !*yes {
                    println!("The same, without asking: {}\n", answers.command(true));
                }
                return init(&root, answers.name.as_deref(), Some(&answers.lang), answers.database.as_deref(), answers.pages);
            }
            init(&root, name.as_deref(), lang.as_deref(), database.as_deref(), *pages)
        }
        Cmd::Doctor { lang } => doctor_cmd(cli, lang.as_deref()),
        Cmd::Setup { stack, agent, yes } => setup_cmd(cli, stack.as_deref(), agent.as_deref(), *yes),
        Cmd::Target(TargetCmd::Add { lang }) => with(cli, |l| edit_cmd(cli, l, "Added", |ctx| ops::add_target(ctx, lang))),
        Cmd::Target(TargetCmd::Remove { lang }) => with(cli, |l| edit_cmd(cli, l, "Removed", |ctx| ops::remove_target(ctx, lang))),
        Cmd::Check => with(cli, |l| check_cmd(cli, l)),
        Cmd::Status => with(cli, |l| status(cli, l)),
        Cmd::Plan(target) => with(cli, |l| plan_cmd(cli, l, target)),
        Cmd::Apply { target, allow_destructive, allow_stubs, allow_breaking, force, verbose, no_app } => {
            let consent = Consent {
                destructive: *allow_destructive,
                stubs: *allow_stubs,
                breaking: *allow_breaking,
                force: *force,
                no_app: *no_app,
            };
            with(cli, |l| apply(cli, l, target, consent, *verbose, None))
        }
        Cmd::State { repair } => with(cli, |l| state_cmd(cli, l, *repair)),
        Cmd::Eject { targets, all, yes, base } => with(cli, |l| eject(cli, l, targets, *all, *yes, *base)),
        Cmd::Add(add) => with(cli, |l| add_cmd(cli, l, add)),
        Cmd::Remove(remove) => with(cli, |l| {
            edit_cmd(cli, l, "Removed", |ctx| match remove {
                Remove::Model { name } => ops::remove_model(ctx, name),
                Remove::Field { model, field } => ops::remove_field(ctx, model, field),
                Remove::Policy { model, operations } => ops::remove_policy(ctx, model, operations),
                Remove::Resource { model, api } => ops::remove_resource(ctx, model, api),
                Remove::Api { version } => ops::remove_api(ctx, version),
                Remove::Ui => ops::remove_ui(ctx),
                Remove::Native { name } => ops::remove_native(ctx, name),
                Remove::Job { name } => ops::remove_job(ctx, name),
                Remove::Action { name } => ops::remove_action(ctx, name),
                Remove::Notification { name } => ops::remove_notification(ctx, name),
                Remove::Endpoint { model, name, api } => ops::remove_endpoint(ctx, model, name, api),
                Remove::Search { model, fields } => ops::remove_search(ctx, model, fields),
                Remove::Hook { model, on, job } => ops::remove_hook(ctx, model, on, job),
                Remove::Schedule { job, cadence } => ops::remove_schedule(ctx, job, cadence.as_deref()),
                Remove::Term { term } => ops::remove_term(ctx, term),
                Remove::Test { action, name } => ops::remove_test(ctx, action, name),
                Remove::Page { name } => ops::remove_page(ctx, name),
                Remove::Module { name, force } => modules::remove(ctx, name, *force),
                Remove::Block { page, id } => ops::remove_block(ctx, page, id),
            })
        }),
        Cmd::Rename(rename) => with(cli, |l| {
            edit_cmd(cli, l, "Renamed", |ctx| match rename {
                Rename::Model { old, new } => ops::rename_model(ctx, old, new),
                Rename::Field { model, old, new } => ops::rename_field(ctx, model, old, new),
                Rename::Job { old, new } => ops::rename_job(ctx, old, new),
                Rename::Native { old, new } => ops::rename_native(ctx, old, new),
                Rename::Action { old, new } => ops::rename_action(ctx, old, new),
                Rename::Notification { old, new } => ops::rename_notification(ctx, old, new),
                Rename::Endpoint { model, old, new } => ops::rename_endpoint(ctx, model, old, new),
                Rename::Value { model, field, old, new } => ops::rename_value(ctx, model, field, old, new),
                Rename::Domain { old, new } => ops::rename_domain(ctx, old, new),
            })
        }),
        Cmd::Change(Change::Field { model, field }) => {
            with(cli, |l| edit_cmd(cli, l, "Changed", |ctx| ops::change_field(ctx, model, field)))
        }
        Cmd::Change(Change::Block { page, id, props, into, tab, before, last }) => with(cli, |l| {
            if into.is_some() || before.is_some() || *last {
                let place = ops::Place { into: into.as_deref(), tab: tab.as_deref(), before: before.as_deref(), last: *last };
                edit_cmd(cli, l, "Moved", |ctx| ops::move_block(ctx, page, id, &place))
            } else {
                edit_cmd(cli, l, "Changed", |ctx| ops::change_block(ctx, page, id, props))
            }
        }),
        Cmd::Write { file, content, delete } => with(cli, |l| write_cmd(cli, l, file.as_deref(), content.as_deref(), *delete)),
        Cmd::Format => with(cli, |l| format_cmd(cli, l)),
        Cmd::Diff { file: None, .. } => with(cli, |l| diff_cmd(cli, l)),
        Cmd::Diff { file: Some(file), next, target } => with(cli, |l| diff_file(cli, l, file, *next, target)),
        Cmd::Routes => with(cli, |l| routes(cli, l)),
        Cmd::Conform { host, only, lang } => with(cli, |l| conform(cli, l, host.as_deref(), only.as_deref(), lang.as_deref())),
        Cmd::Try { entry, who, data, records, pretend, now } => with(cli, |l| try_cmd(cli, l, entry, who.as_deref(), [data.as_deref(), records.as_deref(), pretend.as_deref()], now.as_deref())),
        Cmd::Openapi { api, postman } => with(cli, |l| openapi(cli, l, api.as_deref(), *postman)),
        Cmd::Registry { kind } => with(cli, |l| registry(cli, l, kind.as_deref())),
        Cmd::Functions { prefix } => with(cli, |l| functions(cli, l, prefix.as_deref())),
        Cmd::Modules { name } => modules_cmd(cli, name.as_deref()),
        Cmd::Schedule(ScheduleCmd::List) => with(cli, |l| schedule_list(cli, l)),
        Cmd::Schedule(ScheduleCmd::Run { job, queue }) => with(cli, |l| schedule_run(cli, l, job, *queue)),
        // Outside any project, `dev` serves the work directory: its projects, and new ones made in it.
        Cmd::Dev(args) if Project::locate(cli.project.as_deref()).is_err() && !cli.project.as_deref().is_some_and(|d| d.join(project::DIR).exists()) => workspace_cmd(cli, args),
        Cmd::Dev(args) => with(cli, |l| dev_cmd(cli, l, args)),
        Cmd::Console(args) => console_cmd(cli, args),
        Cmd::Mcp { no_deploy } => mcp::serve(cli.project.as_deref(), *no_deploy),
        Cmd::Fn(FnCmd::Test { name }) => with(cli, |l| fn_test(cli, l, name.as_deref())),
        Cmd::Fn(FnCmd::Call { name, args, who, data, records, pretend, now }) => with(cli, |l| fn_call(cli, l, name, args, who.as_deref(), [data.as_deref(), records.as_deref(), pretend.as_deref()], now.as_deref())),
        Cmd::Ui(UiCmd::Show) => with(cli, |l| ui_show(cli, l)),
        Cmd::Page(PageCmd::List) => with(cli, |l| page_list(cli, l)),
        Cmd::Page(PageCmd::Show { name }) => with(cli, |l| page_show(cli, l, name)),
        Cmd::Page(PageCmd::Data { name, block, record, range, who, query, records, now }) => with(cli, |l| {
            let scenario = (|| {
                Ok::<_, String>(dry::page::PageScenario {
                    page: name.clone(),
                    record: *record,
                    range: range.clone(),
                    who: who.clone(),
                    records: json_flag(records.as_deref(), "--records")?,
                    now: now.clone(),
                    query: json_flag(query.as_deref(), "--query")?,
                    block: block.clone(),
                    sync_queue: false,
                })
            })();
            page_data(cli, l, scenario)
        }),
        Cmd::Components { name } => components(cli, name.as_deref()),
        Cmd::Ui(UiCmd::Export) => with(cli, |l| ui_export(cli, l)),
        Cmd::Ui(UiCmd::Token { name, value, mode, reset: _ }) => {
            with(cli, |l| edit_cmd(cli, l, "Set", |ctx| ops::set_token(ctx, mode, name, value.as_deref())))
        }
        Cmd::Ui(UiCmd::Nav { layout, variant, collapsible, groups, no_groups, bottom, top }) => with(cli, |l| {
            let args = ops::NavArgs {
                layout: layout.as_deref(),
                variant: variant.as_deref(),
                collapsible: collapsible.as_deref(),
                groups: tristate(*groups, *no_groups),
                bottom: bottom.iter().map(String::as_str).collect(),
                top: top.iter().map(String::as_str).collect(),
            };
            let moves = !args.bottom.is_empty() || !args.top.is_empty();
            if args.layout.is_none() && args.variant.is_none() && args.collapsible.is_none() && args.groups.is_none() && !moves {
                return ui_shell(cli, l, true);
            }
            edit_cmd(cli, l, "Set", |ctx| ops::set_nav(ctx, &args))
        }),
        Cmd::Ui(UiCmd::Brand {
            name,
            no_name,
            app_name,
            letters,
            icon,
            image,
            image_data,
            image_dark,
            image_dark_data,
            no_image_dark,
            kit_mark,
            tile,
            no_tile,
            favicon,
            no_favicon,
            reset,
            from_stdin,
        }) => with(cli, |l| {
            // From standard input, where a tool puts an image too long for a command line.
            let piped: serde_json::Map<String, Value> = if *from_stdin {
                let mut text = String::new();
                if let Err(e) = std::io::Read::read_to_string(&mut std::io::stdin(), &mut text) {
                    return fail(cli, &format!("standard input: {e}"));
                }
                match serde_json::from_str(&text) {
                    Ok(Value::Object(map)) => map,
                    _ => return fail(cli, "Standard input holds a JSON object: {\"image\": \"data:…\", \"image_dark\": \"data:…\"}."),
                }
            } else {
                serde_json::Map::new()
            };
            let read = |file: &Option<String>, data: &Option<String>, key: &str| -> Result<Option<Vec<u8>>, String> {
                let data = data.clone().or_else(|| piped.get(key).and_then(Value::as_str).map(String::from));
                match (file, data) {
                    (Some(f), _) => std::fs::read(f).map(Some).map_err(|e| format!("{f}: {e}")),
                    (_, Some(d)) => brand::from_data_url(&d).map(Some),
                    _ => Ok(None),
                }
            };
            let image = match read(image, image_data, "image") {
                Ok(v) => v,
                Err(e) => return fail(cli, &e),
            };
            let image_dark = match read(image_dark, image_dark_data, "image_dark") {
                Ok(Some(v)) => Some(Some(v)),
                Ok(None) if *no_image_dark => Some(None),
                Ok(None) => None,
                Err(e) => return fail(cli, &e),
            };
            let args = ops::BrandArgs {
                name: if *no_name { Some(Some(String::new())) } else if *app_name { Some(None) } else { name.clone().map(Some) },
                letters: letters.clone(),
                icon: icon.clone(),
                image,
                image_dark,
                kit_mark: *kit_mark,
                tile: tristate(*tile, *no_tile),
                favicon: tristate(*favicon, *no_favicon),
                reset: *reset,
            };
            if args.is_empty() {
                return ui_shell(cli, l, false);
            }
            edit_cmd(cli, l, "Set", |ctx| ops::set_brand(ctx, &args))
        }),
        Cmd::Ui(UiCmd::Shape { radius, density, shadows }) => with(cli, |l| {
            let args = ops::ShapeArgs { radius: radius.as_deref(), density: density.as_deref(), shadows: shadows.as_deref() };
            if args.is_empty() {
                return ui_shape(cli, l);
            }
            edit_cmd(cli, l, "Set", |ctx| ops::set_shape(ctx, &args))
        }),
        Cmd::Ui(UiCmd::Appearance { default, dark, no_dark, toggle, no_toggle }) => with(cli, |l| {
            let args = ops::AppearanceArgs { default: default.as_deref(), dark: tristate(*dark, *no_dark), toggle: tristate(*toggle, *no_toggle) };
            if args.default.is_none() && args.dark.is_none() && args.toggle.is_none() {
                return ui_shell(cli, l, false);
            }
            edit_cmd(cli, l, "Set", |ctx| ops::set_appearance(ctx, &args))
        }),
        Cmd::Ui(UiCmd::Icon { slot, icon, reset, add, add_data, remove, from_stdin }) => with(cli, |l| {
            if let Some(name) = remove {
                return edit_cmd(cli, l, "Removed", |ctx| ops::remove_own_icon(ctx, name));
            }
            if let Some(add) = add {
                let name = &add[0];
                let data = match (add_data, *from_stdin) {
                    (Some(data), _) => Some(data.clone()),
                    (None, true) => {
                        let mut text = String::new();
                        if let Err(e) = std::io::Read::read_to_string(&mut std::io::stdin(), &mut text) {
                            return fail(cli, &format!("standard input: {e}"));
                        }
                        match serde_json::from_str::<Value>(&text) {
                            Ok(v) if v["data"].is_string() => v["data"].as_str().map(String::from),
                            _ => return fail(cli, "Standard input holds a JSON object: {\"data\": \"data:image/svg+xml;base64,…\"}."),
                        }
                    }
                    (None, false) => None,
                };
                let bytes = match (add.get(1), data) {
                    (Some(_), Some(_)) => return fail(cli, "Give the SVG as a file or as a data: URL, not both. Nothing was changed."),
                    (Some(file), None) => std::fs::read(file).map_err(|e| format!("{file}: {e}")),
                    (None, Some(data)) => brand::from_data_url(&data),
                    (None, None) => Err(format!("Give the SVG to bring in: `highlevel ui icon --add {name} <file>`, or `--add-data <data: URL>`. Nothing was changed.")),
                };
                return match bytes {
                    Ok(bytes) => edit_cmd(cli, l, "Added", |ctx| ops::add_own_icon(ctx, name, &bytes)),
                    Err(e) => fail(cli, &e),
                };
            }
            match (slot, icon, *reset) {
                (Some(slot), Some(icon), _) => edit_cmd(cli, l, "Set", |ctx| ops::set_icon(ctx, slot, Some(icon))),
                (Some(slot), None, true) => edit_cmd(cli, l, "Set", |ctx| ops::set_icon(ctx, slot, None)),
                (slot, _, _) => ui_icons(cli, l, slot.as_deref()),
            }
        }),
        Cmd::Ui(UiCmd::Import { file, theme, merge }) => with(cli, |l| match theme_input(file.as_deref(), theme.as_deref()) {
            Ok(value) => edit_cmd(cli, l, "Imported", |ctx| ops::import_theme(ctx, &value, *merge)),
            Err(e) => fail(cli, &e),
        }),
        Cmd::Deploy(args) => deploy_cmd(cli, args),
        Cmd::Upgrade(args) => with(cli, |l| upgrade_cmd(cli, l, args)),
    }
}

/// A theme to bring in: from --theme, a file, or standard input.
fn theme_input(file: Option<&str>, theme: Option<&str>) -> Result<Value, String> {
    let text = match (file, theme) {
        (_, Some(json)) => json.to_string(),
        (Some("-"), None) => {
            let mut text = String::new();
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut text).map_err(|e| e.to_string())?;
            text
        }
        (Some(path), None) => std::fs::read_to_string(path).map_err(|e| format!("cannot read {path}: {e}"))?,
        (None, None) => return Err("Give the theme: a file, `-` for standard input, or --theme with the JSON.".into()),
    };
    serde_json::from_str(&text).map_err(|e| format!("the theme is not valid JSON: {e}"))
}

/// What pages there are and the tokens they are drawn with.
fn page_list(cli: &Cli, l: &Loaded) -> u8 {
    if let Err(code) = valid(cli, l) {
        return code;
    }
    let list = pages::describe(&l.app);
    if cli.json {
        println!("{}", json!({ "ok": true, "pages": list }));
        return OK;
    }
    if l.app.ui.is_none() {
        println!("The app has no pages of its own. Turn them on with `highlevel add ui`.");
        return OK;
    }
    for p in list.as_array().into_iter().flatten() {
        let how = if p["written"] == json!(true) { "written" } else { "default" };
        let server = p["server"].as_array().map(Vec::len).unwrap_or(0);
        println!(
            "  {:<22} {:<26} {:>2} blocks, {} reading records  ({how})",
            p["name"].as_str().unwrap_or_default(),
            p["url"].as_str().unwrap_or_default(),
            p["blocks"],
            server
        );
    }
    OK
}

/// `highlevel page data`: what a page's blocks would read, from sample records.
fn page_data(cli: &Cli, l: &Loaded, scenario: Result<dry::page::PageScenario, String>) -> u8 {
    if let Err(code) = valid(cli, l) {
        return code;
    }
    match scenario.and_then(|scenario| dry::page::page_data(&l.app, &scenario)) {
        Ok(result) => {
            if cli.json {
                println!("{result}");
            } else {
                print!("{}", dry::page::render(&result));
            }
            OK
        }
        Err(message) => fail(cli, &message),
    }
}

fn page_show(cli: &Cli, l: &Loaded, name: &str) -> u8 {
    if let Err(code) = valid(cli, l) {
        return code;
    }
    let page = match dry::page::find(&l.app, name) {
        Ok(page) => page,
        Err(message) => return fail(cli, &message),
    };
    if cli.json {
        println!("{}", json!({ "ok": true, "page": page, "url": pages::url(&l.app, page) }));
        return OK;
    }
    println!("{} at {}", page.title, pages::url(&l.app, page));
    if !page.allow.is_empty() {
        println!("  for {}", app::rule_text(&page.allow));
    }
    fn tree(blocks: &[Value], depth: usize) {
        for b in blocks {
            let kind = pages::ty(b);
            let c = pages::component(kind);
            let named = ["title", "label", "component"].into_iter().find(|k| b.get(*k).is_some_and(Value::is_string));
            let what = named.and_then(|k| b[k].as_str()).unwrap_or_default();
            let model = b.get("model").and_then(Value::as_str).map(|m| format!(" of {m}")).unwrap_or_default();
            let server = if c.is_some_and(|c| c.server) { "  [reads records]" } else { "" };
            let indent = "  ".repeat(depth + 1);
            println!("{indent}{:<10} {:<14} {what}{model}{server}", kind, b["id"].as_str().unwrap_or_default());
            // Its props, under its id, with every default filled in.
            let skip = ["type", "id", "blocks", "model", named.unwrap_or("type")];
            print_props(b, &skip, &format!("{indent}{}", " ".repeat(11)));
            for inner in pages::children(b) {
                tree(inner, depth + 1);
            }
        }
    }
    tree(&page.blocks, 0);
    OK
}

/// A block's props as `change block` takes them, `name=value`, a few to a
/// line: a word as it is, other text in quotes, and a list or an object as
/// JSON in single quotes. Tabs are given without the blocks in them, which
/// follow as blocks.
fn print_props(block: &Value, skip: &[&str], indent: &str) {
    fn shown(value: &Value) -> String {
        match value {
            Value::String(s) if !s.is_empty() && !s.contains(|c: char| c.is_whitespace() || "'\"".contains(c)) && serde_json::from_str::<Value>(s).is_err() => {
                s.clone()
            }
            Value::Array(_) | Value::Object(_) => format!("'{value}'"),
            other => other.to_string(),
        }
    }
    let Some(props) = block.as_object() else { return };
    let mut line = String::new();
    for (key, value) in props.iter().filter(|(k, _)| !skip.contains(&k.as_str())) {
        let value = match (key.as_str(), value) {
            ("tabs", Value::Array(tabs)) => Value::Array(
                tabs.iter()
                    .map(|t| t.as_object().map(|t| Value::Object(t.iter().filter(|(k, _)| *k != "blocks").map(|(k, v)| (k.clone(), v.clone())).collect())).unwrap_or_else(|| t.clone()))
                    .collect(),
            ),
            _ => value.clone(),
        };
        let prop = format!("{key}={}", shown(&value));
        if !line.is_empty() && line.chars().count() + 2 + prop.chars().count() > 96 {
            println!("{indent}{line}");
            line.clear();
        }
        if !line.is_empty() {
            line.push_str("  ");
        }
        line.push_str(&prop);
    }
    if !line.is_empty() {
        println!("{indent}{line}");
    }
}

fn components(cli: &Cli, name: Option<&str>) -> u8 {
    let all = pages::catalog_json();
    if let Some(name) = name {
        let Some(c) = all.as_array().into_iter().flatten().find(|c| c["name"] == json!(name)) else {
            let names: Vec<&str> = pages::CATALOG.iter().map(|c| c.name).collect();
            return fail(cli, &format!("there is no component `{name}`; components: {}", names.join(", ")));
        };
        if cli.json {
            println!("{}", json!({ "ok": true, "component": c }));
            return OK;
        }
        println!("{}: {}", name, c["about"].as_str().unwrap_or_default());
        for p in c["props"].as_array().into_iter().flatten() {
            let mut extra = Vec::new();
            if p["required"] == json!(true) {
                extra.push("required".to_string());
            }
            if let Some(d) = p["default"].as_str() {
                extra.push(format!("default {d}"));
            }
            if let Some(v) = p["values"].as_array() {
                extra.push(v.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" | "));
            }
            let extra = if extra.is_empty() { String::new() } else { format!(" ({})", extra.join("; ")) };
            println!("  {:<12} {:<9} {}{extra}", p["name"].as_str().unwrap_or_default(), p["type"].as_str().unwrap_or_default(), p["about"].as_str().unwrap_or_default());
        }
        return OK;
    }
    if cli.json {
        println!("{}", json!({ "ok": true, "components": all }));
        return OK;
    }
    for group in ["layout", "data", "record", "custom"] {
        println!("{}", match group {
            "layout" => "Layout",
            "data" => "Data (each reads records through an endpoint of its own)",
            "record" => "A record, and input",
            _ => "Your own",
        });
        for c in pages::CATALOG.iter().filter(|c| c.group == group) {
            let first = c.about.split(". ").next().unwrap_or(c.about).trim_end_matches('.');
            println!("  {:<10} {first}", c.name);
        }
    }
    println!("
`highlevel components <name>` for its props.");
    OK
}

fn ui_show(cli: &Cli, l: &Loaded) -> u8 {
    if let Err(code) = valid(cli, l) {
        return code;
    }
    let Some(ui) = &l.app.ui else {
        if cli.json {
            println!("{}", json!({ "ok": true, "ui": null }));
        } else {
            println!("The app has no pages of its own. Turn them on with `highlevel add ui`.");
        }
        return OK;
    };
    let screens = gen::screens::describe(&l.app);
    if cli.json {
        println!(
            "{}",
            json!({
                "ok": true,
                "ui": {
                    "kit": ui.kit, "api": ui.api, "prefix": ui.prefix, "screens": screens,
                    "icons": ui.icons, "tokens": ui.tokens, "effective": ui::effective(&ui.tokens),
                    "modes": ui::MODES, "nav": ui.nav, "appearance": ui.appearance,
                    "brand": ui.brand, "brand_icon": ui.brand_icon, "favicon": gen::brand::favicon_ready(ui),
                    "shape": shape_json(&ui.tokens),
                    "menu": gen::screens::menu(&l.app),
                },
            })
        );
        return OK;
    }
    let at = ui.prefix.as_deref().map(|p| format!("/{p}")).unwrap_or_default();
    println!("Pages for the {} starter kit, drawn from API {}, served at {at}/…", ui.kit, ui.api);
    for s in screens.as_array().into_iter().flatten() {
        let pages: Vec<&str> = s["pages"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        println!("  {:<14} {:<24} {}", s["model"].as_str().unwrap_or_default(), s["path"].as_str().unwrap_or_default(), pages.join(", "));
    }
    println!("\nNavigation: {}.", ops::nav_words(&ui.nav));
    println!("Appearance: {}.", ops::appearance_words(&ui.appearance));
    println!("Brand: {}.", ops::brand_words(&ui.brand));
    println!("Shape: {}.", ops::shape_words(&ui.tokens));
    let all = icons::of(&l.source);
    let set = all.iter().filter(|(_, i)| i.as_ref().is_some_and(|i| i.set)).count();
    let bare = all.iter().filter(|(_, i)| i.is_none()).count();
    let without = if bare == 0 { String::new() } else { format!(", {}", count(bare, "slot without one", "slots without one")) };
    println!("Icons: {set} set, {} by default{without}; `highlevel ui icon` lists them.", all.len() - set - bare);
    if ui.tokens.is_empty() {
        println!("\nDesign tokens: the kit's own. Set one with `highlevel ui token <name> <value>`.");
        return OK;
    }
    println!("\nDesign tokens laid over the kit's:");
    for mode in ui::MODES {
        for (name, value) in ui.tokens.mode(mode).into_iter().flatten() {
            let kit = ui::default_of(mode, name).map(|k| format!("   (kit: {k})")).unwrap_or_default();
            println!("  {mode:<6} {name:<28} {value}{kit}");
        }
    }
    OK
}

/// Every slot and its icon: set, by default, or none; or those of one model,
/// or one slot.
fn ui_icons(cli: &Cli, l: &Loaded, only: Option<&str>) -> u8 {
    if let Err(code) = valid(cli, l) {
        return code;
    }
    if l.source.ui.is_none() {
        return fail(cli, "The app has no pages of its own. Turn them on with `highlevel add ui`.");
    }
    let mut all = icons::of(&l.source);
    if let Some(key) = only {
        let named = icons::Named::of(&l.source);
        let slot = match icons::Slot::parse(key) {
            Ok(slot) => slot,
            Err(why) => return fail(cli, &format!("{why}.")),
        };
        if let Err(miss) = named.check(&slot) {
            return fail(cli, &miss.sentence());
        }
        all.retain(|(s, _)| match &slot {
            icons::Slot::Model(m) => s.model() == Some(m.as_str()),
            _ => *s == slot,
        });
    }
    let own: Vec<&String> = l.source.assets.own.keys().collect();
    if cli.json {
        let list: Vec<Value> = all
            .iter()
            .map(|(slot, icon)| {
                json!({
                    "slot": slot.key(), "kind": slot.kind(),
                    "icon": icon.as_ref().map(|i| &i.name), "own": icon.as_ref().is_some_and(|i| i.own), "set": icon.as_ref().is_some_and(|i| i.set),
                })
            })
            .collect();
        let standard: serde_json::Map<String, Value> = icons::STANDARD.iter().map(|(a, i)| (a.to_string(), json!(i))).collect();
        println!("{}", json!({ "ok": true, "icons": list, "own": own, "standard": standard }));
        return OK;
    }
    let wide = all.iter().map(|(s, _)| s.key().chars().count()).max().unwrap_or(0).max(12);
    for (slot, icon) in &all {
        let (name, how) = match icon {
            Some(i) => (i.name.as_str(), format!("{}{}", if i.set { "set" } else { "default" }, if i.own { ", your own" } else { "" })),
            None => ("-", "none".to_string()),
        };
        println!("  {:<wide$}  {name:<18} {how}", slot.key());
    }
    if only.is_none() {
        let standard: Vec<String> = icons::STANDARD.iter().map(|(a, i)| format!("{a} {i}")).collect();
        println!("\nThe standard actions are drawn alike on every model: {}.", standard.join(", "));
        if own.is_empty() {
            println!("No icons of your own: bring an SVG in with `highlevel ui icon --add <Name> <file>`.");
        } else {
            println!("Your own, in {}/: {}.", icons::DIR, own.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", "));
        }
        println!("Set one with `highlevel ui icon <slot> <Icon>`; `--reset` gives a slot its default back.");
    }
    OK
}

/// `--x` or `--no-x`, or neither.
fn tristate(on: bool, off: bool) -> Option<bool> {
    match (on, off) {
        (true, _) => Some(true),
        (_, true) => Some(false),
        _ => None,
    }
}

/// The shape of the pages, from the tokens.
fn ui_shape(cli: &Cli, l: &Loaded) -> u8 {
    if let Err(code) = valid(cli, l) {
        return code;
    }
    let Some(ui) = &l.app.ui else {
        return fail(cli, "The app has no pages of its own. Turn them on with `highlevel add ui`.");
    };
    if cli.json {
        println!("{}", json!({ "ok": true, "shape": shape_json(&ui.tokens) }));
        return OK;
    }
    println!("Shape: {}.", ops::shape_words(&ui.tokens));
    OK
}

fn shape_json(tokens: &ui::Tokens) -> Value {
    json!({
        "radius": ui::token(tokens, "light", "radius"),
        "spacing": ui::token(tokens, "theme", "spacing"),
        "density": ui::density(tokens),
        "shadows": ui::shadow_preset(tokens),
        "densities": ops::DENSITIES.iter().map(|(name, ratio)| json!({ "name": name, "ratio": ratio })).collect::<Vec<_>>(),
        "presets": ui::SHADOW_PRESETS
            .iter()
            .map(|p| {
                // Each step's value, the kit's where the preset keeps it.
                let light: Vec<&str> = ui::SHADOWS
                    .iter()
                    .zip(p.light)
                    .map(|(step, v)| if v.is_empty() { ui::default_of("light", &format!("shadow-{step}")).unwrap_or_default() } else { v })
                    .collect();
                json!({ "name": p.name, "about": p.about, "light": light, "dark": p.dark })
            })
            .collect::<Vec<_>>(),
        "steps": ui::SHADOWS,
    })
}

/// How the app is navigated, and light and dark.
fn ui_shell(cli: &Cli, l: &Loaded, links: bool) -> u8 {
    if let Err(code) = valid(cli, l) {
        return code;
    }
    let Some(ui) = &l.app.ui else {
        return fail(cli, "The app has no pages of its own. Turn them on with `highlevel add ui`.");
    };
    if cli.json {
        println!(
            "{}",
            json!({
                "ok": true, "nav": ui.nav, "places": gen::screens::nav_places(&l.app), "appearance": ui.appearance, "modes": ui.appearance.modes(), "start": ui.appearance.start(),
                "brand": ui.brand, "favicon": gen::brand::favicon_ready(ui),
            })
        );
        return OK;
    }
    println!("Navigation: {}.", ops::nav_words(&ui.nav));
    println!("Appearance: {}.", ops::appearance_words(&ui.appearance));
    println!("Brand: {}.", ops::brand_words(&ui.brand));
    if ui.brand.draws_favicon() && !gen::brand::favicon_ready(ui) {
        println!("The browser's icon waits on lucide-react: run `npm install`, then `highlevel apply`.");
    }
    // `ui nav` lists where each link is, and the name that moves it.
    let places = if links { gen::screens::nav_places(&l.app) } else { Vec::new() };
    if places.is_empty() {
        return OK;
    }
    let width = places.iter().filter_map(|p| p["title"].as_str()).map(str::len).max().unwrap_or(0);
    let key_width = places.iter().filter_map(|p| p["key"].as_str()).map(str::len).max().unwrap_or(0);
    println!("\nLinks:");
    for p in &places {
        let (title, key, place) = (p["title"].as_str().unwrap_or_default(), p["key"].as_str().unwrap_or_default(), p["place"].as_str().unwrap_or_default());
        let domain = p["domain"].as_str().map(|d| format!("domain:{d}")).unwrap_or_default();
        println!("{}", format!("  {place:<7} {title:<width$}  {key:<key_width$}  {domain}").trim_end());
    }
    println!("Move one with `--bottom <name>` or `--top <name>`, by its name or its domain's.");
    OK
}

/// The tokens as a shadcn registry item.
fn ui_export(cli: &Cli, l: &Loaded) -> u8 {
    if let Err(code) = valid(cli, l) {
        return code;
    }
    let Some(ui) = &l.app.ui else {
        return fail(cli, "The app has no pages yet, so no design tokens. Turn them on with `highlevel add ui`.");
    };
    let item = ui::registry_item(&format!("{}-theme", l.app.name.replace('_', "-")), &ui.tokens);
    println!("{}", serde_json::to_string_pretty(&item).unwrap_or_default());
    OK
}

// ------------------------------------------------------------ loading

struct Loaded {
    project: Project,
    /// The source files as read.
    files: Files,
    source: Source,
    /// The app manifest the entries come to, read back from its JSON. Every
    /// command past `check` works from this, not from the source.
    app: AppManifest,
    diags: Vec<Diagnostic>,
}

/// The project in a folder, or the nearest above, with its entries read and checked.
fn load(explicit: Option<&Path>) -> Result<Loaded, String> {
    let project = Project::locate(explicit)?;
    // A state in a format this Highlevel cannot read is refused.
    project.state_version()?;
    let files = project.sources()?;
    let (mut source, mut diags) = source::load(&files);
    source.assets = source::Assets::read(&project.root, &source);
    // The checks assume every entry could be read, so they run only when it
    // could; a key that was left out of one does not stop them.
    if source::all_read(&diags) {
        diags.extend(check::check(&source));
    }
    // Invalid entries have no manifest; commands stop at the diagnostics.
    let app = if diags.is_empty() { app::from_source(&source)? } else { AppManifest::default() };
    Ok(Loaded { project, files, source, app, diags })
}

fn with(cli: &Cli, f: impl FnOnce(&Loaded) -> u8) -> u8 {
    match load(cli.project.as_deref()) {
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
    let mut out = json!({
        "code": d.code,
        "message": d.message,
        "file": d.span.file,
        "at": d.span.at,
        "help": d.help,
    });
    if d.span.line > 0 {
        out["line"] = json!(d.span.line);
        out["col"] = json!(d.span.col);
    }
    out
}

fn print_diags(diags: &[Diagnostic]) {
    for d in diags {
        eprintln!("{}", diag::render(d));
    }
    let n = diags.len();
    eprintln!("{} found. Nothing was changed.", count(n, "problem", "problems"));
}

/// Stop with the diagnostics if the entries are invalid.
fn valid(cli: &Cli, l: &Loaded) -> Result<(), u8> {
    stop_at(cli, &l.diags)
}

/// Stop with the diagnostics if the entries are invalid, or if `plan` would
/// refuse them: a valid app is one that can be planned.
fn plannable(cli: &Cli, l: &Loaded) -> Result<(), u8> {
    valid(cli, l)?;
    stop_at(cli, &l.project.plan_problems(&l.source, &l.app))
}

fn stop_at(cli: &Cli, diags: &[Diagnostic]) -> Result<(), u8> {
    if diags.is_empty() {
        return Ok(());
    }
    if cli.json {
        let list: Vec<_> = diags.iter().map(diag_json).collect();
        println!("{}", json!({ "ok": false, "diagnostics": list }));
    } else {
        print_diags(diags);
    }
    Err(FAILED)
}

fn app_name(l: &Loaded) -> &str {
    if l.app.name.is_empty() { "app" } else { &l.app.name }
}

/// The actions and notifications of an app, for a summary that lists them only when there are any.
fn more(actions: usize, notifications: usize) -> String {
    let mut out = String::new();
    if actions > 0 {
        out.push_str(&format!(", {}", count(actions, "action", "actions")));
    }
    if notifications > 0 {
        out.push_str(&format!(", {}", count(notifications, "notification", "notifications")));
    }
    out
}

fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

// ------------------------------------------------------------ new, init

#[allow(clippy::too_many_arguments)]
fn new(cli: &Cli, name: Option<&str>, lang: Option<&str>, from: Option<&Path>, pages: bool, bare: bool, admin: Option<&str>, ask: bool) -> u8 {
    let start = cli.project.clone().unwrap_or_else(|| PathBuf::from("."));
    if let Some(lang) = lang.filter(|l| !check::LANGUAGES.contains(l)) {
        return fail(cli, &format!("`{lang}` is not a language Highlevel knows. Use php, go or rust."));
    }
    // Without a name, the app is made in this folder, under the name it has.
    let here = matches!(name, None | Some(".") | Some("./"));
    let (parent, name) = if here {
        let Ok(folder) = start.canonicalize() else {
            return fail(cli, &format!("{} is not a folder.", start.display()));
        };
        match (folder.parent(), folder.file_name()) {
            (Some(parent), Some(folder_name)) => (parent.to_path_buf(), folder_name.to_string_lossy().to_string()),
            _ => return fail(cli, "an app is not made in the top folder of the disk: make a folder for it, and run `highlevel new` in it."),
        }
    } else {
        (start, name.unwrap_or_default().to_string())
    };
    let name = name.as_str();
    let root = parent.join(name);
    if bare && here {
        return init(&root, None, lang, None, false);
    }
    if bare {
        if root.exists() {
            return fail(cli, &format!("{} already exists.", root.display()));
        }
        if let Err(e) = std::fs::create_dir_all(&root) {
            return fail(cli, &format!("{}: {e}", root.display()));
        }
        return init(&root, Some(name), lang, None, false);
    }
    // Only where an app is made from nothing: around entries, they say.
    let (mut lang, mut pages) = (lang.map(String::from), pages);
    if ask && (!root.exists() || create::empty(&root)) {
        let shown = if here { "this folder".to_string() } else { root.display().to_string() };
        let (mut input, mut out) = (std::io::stdin().lock(), anstream::stdout());
        match wizard::Ask::new(&mut input, &mut out).at_terminal().for_new(&shown) {
            Ok(answers) => {
                let named = if here { String::new() } else { format!(" {name}") };
                println!("The same, without asking: {}\n", answers.command(false).replacen("highlevel new", &format!("highlevel new{named}"), 1));
                lang = Some(answers.lang);
                pages = answers.pages;
            }
            Err(wizard::Ended) => return fail(cli, "stopped before every question was answered. Nothing was made."),
        }
    }
    let opts = create::Options { parent, name: name.to_string(), here, lang, from: from.map(Path::to_path_buf), pages, admin: admin.map(String::from) };
    match create::run(&opts, todo_steps) {
        Ok(()) => OK,
        Err(e) => fail(cli, &e),
    }
}

/// `add api v1` or `add ui`, made in `root` without a word: what `init --pages` adds.
fn quietly(root: &Path, words: &[&str]) -> Result<(), String> {
    let l = load(Some(root))?;
    let ctx = ops::Ctx { project: &l.project, files: &l.files, source: &l.source };
    let edit = match words {
        ["add", "api", version] => ops::add_api(&ctx, version, None, None),
        _ => ops::add_ui(&ctx, &ops::UiArgs { kit: None, api: None, prefix: None }),
    };
    edit.and_then(|edit| ops::commit(&ctx, &edit)).map_err(|failure| match failure {
        ops::Failure::Usage(message) => message,
        ops::Failure::Invalid { diags } => diags.iter().map(|d| d.message.clone()).collect::<Vec<_>>().join(" "),
    })
}

/// The steps an app still needs, as `doctor` finds them, each as one line.
fn todo_steps(root: &Path, lang: &str) -> Vec<String> {
    match load(Some(root)) {
        Ok(l) if l.diags.is_empty() => doctor::items(&l.project, &l.app, lang, true)
            .into_iter()
            .filter(|i| i.state == doctor::State::Todo)
            .map(|i| i.fix)
            .collect(),
        _ => Vec::new(),
    }
}

fn init(root: &Path, name: Option<&str>, lang: Option<&str>, database: Option<&str>, pages: bool) -> u8 {
    let project = Project { root: root.to_path_buf() };
    if project.dir().join("app.json").exists() {
        eprintln!("error: {DIR}/app.json already exists here. This project is already set up.");
        return FAILED;
    }
    if let Some(lang) = lang.filter(|l| !check::LANGUAGES.contains(l)) {
        eprintln!("error: `{lang}` is not a language Highlevel knows. Use php, go or rust.");
        return FAILED;
    }
    let database = database.unwrap_or("sqlite");
    if !check::DB_DRIVERS.contains(&database) {
        eprintln!("error: `{database}` is not a database Laravel knows. Use {}.", check::DB_DRIVERS.join(", "));
        return FAILED;
    }
    // The app in the folder says which language its code is generated in.
    let found = doctor::detect(root);
    let target = lang.or(found.as_ref().map(|k| k.lang)).unwrap_or("php");
    let folder = root
        .canonicalize()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
        .unwrap_or_else(|| "app".to_string());
    let name = match name {
        Some(name) => Some(wizard::app_name(name)).filter(|n| !n.is_empty()).unwrap_or_else(|| "app".to_string()),
        None => wizard::folder_app_name(&folder),
    };
    let app = json!({
        "kind": "app",
        "name": name,
        project::PIN: project::shown_minor(project::this_minor()),
        "targets": [target],
        "timezone": "UTC",
        "connections": { "default": database },
        "primitives": { "queue": "database", "scheduler": "cron" },
    });
    let files = [
        (format!("{DIR}/app.json"), source::pretty(&app)),
        (format!("{DIR}/skills/spec.md"), SPEC_GUIDE.to_string()),
        (format!("{DIR}/.gitignore"), ".cache/\n".to_string()),
    ];
    for (path, content) in &files {
        if let Err(e) = project.write(path, content) {
            eprintln!("error: {e}");
            return FAILED;
        }
    }
    // The pages, and the API they are drawn from, as `add api v1` and `add ui` write them.
    if pages {
        for add in [&["add", "api", "v1"][..], &["add", "ui"][..]] {
            if let Err(e) = quietly(root, add) {
                eprintln!("error: {DIR}/ was written, but `highlevel {}` failed: {e}", add.join(" "));
                return FAILED;
            }
        }
    }
    let with = if pages { ", its API v1" } else { "" };
    let shown = if root == Path::new(".") { "this folder".to_string() } else { root.display().to_string() };
    println!("Created {DIR}/ in {shown}");
    println!("  {DIR}/app.json         the app, its targets, connections and primitives{with}, pinned to Highlevel {}", project::shown_minor(project::this_minor()));
    if pages {
        println!("  {DIR}/ui.json          the pages: a list, a form and a record page for each model the API serves");
    }
    println!("  {DIR}/skills/spec.md   the entry reference, for people and agents");
    println!("  {DIR}/.gitignore       keeps {DIR}/.cache/ out of version control");
    if database != "sqlite" {
        println!("\nThe app's database is {database}: its address goes in the app's .env, as `highlevel doctor` says once the app is made.");
    }
    match &found {
        Some(kit) if kit.lang == target => println!("\nFound {} here, so the app is generated in {target}.", kit.name),
        Some(kit) => println!(
            "\nThis folder holds {} ({}); the {target} code needs the {} kit around it. `highlevel doctor` says what is missing.",
            kit.name,
            kit.lang,
            doctor::kit_name(target)
        ),
        None => {
            println!("\nThis folder holds no app yet, so the generated code has nothing to run in.");
            match create::make_around(root, target) {
                Some(command) => println!("When you want to run it, `{command}` makes the app from the {} kit around these entries, in this folder.", doctor::kit_name(target)),
                None => println!("{}", create::make_from_copy(root, target)),
            }
        }
    }
    println!("\nNext: describe something, then generate it.");
    println!("  highlevel add model Order total:money 'status:enum(draft,paid)=draft'");
    println!("  highlevel add policy Order list,show,create,update=authenticated delete=role:admin");
    println!("  highlevel add resource Order");
    if !pages {
        println!("  highlevel add ui                 the app's own pages, on the kit");
    }
    println!("  highlevel plan");
    println!("  highlevel apply");
    println!("  highlevel doctor                 what the app still needs around the code");
    OK
}

// ------------------------------------------------------------ doctor

fn doctor_cmd(cli: &Cli, lang: Option<&str>) -> u8 {
    if let Some(lang) = lang.filter(|l| !check::LANGUAGES.contains(l)) {
        return fail(cli, &format!("`{lang}` is not a language Highlevel knows. Use php, go or rust."));
    }
    // A state this Highlevel cannot read is refused, not taken for no project.
    if let Some(Err(e)) = Project::locate(cli.project.as_deref()).ok().map(|p| p.state_version()) {
        return fail(cli, &e);
    }
    // Before `init` there are no entries: the folder and the toolchain are still checked.
    let loaded = match load(cli.project.as_deref()) {
        Ok(l) => Some(l),
        Err(_) => None,
    };
    if let Some(l) = loaded.as_ref().filter(|l| !l.diags.is_empty()) {
        return valid(cli, l).err().unwrap_or(FAILED);
    }
    let (project, app, entries) = match loaded {
        Some(l) => (l.project, l.app, true),
        None => {
            let root = cli.project.clone().unwrap_or_else(|| PathBuf::from("."));
            (Project { root }, AppManifest::default(), false)
        }
    };
    let found = doctor::detect(&project.root);
    let langs: Vec<String> = match lang {
        Some(lang) => vec![lang.to_string()],
        None if entries => app.targets.clone(),
        None => vec![found.as_ref().map_or("php", |k| k.lang).to_string()],
    };
    let mut reports = Vec::new();
    let (mut todo, mut unknown) = (0, 0);
    for lang in &langs {
        // A language the app is not generated in has no app of its own to check: say so, and how to add it.
        if entries && !app.targets.contains(lang) {
            let fix = format!(
                "{lang} is not one of the app's languages: it is generated in {} only. Run `highlevel target add {lang}` to generate it in {lang} too; it says where the {lang} code goes.",
                app.targets.join(" and ")
            );
            reports.push((lang.clone(), vec![doctor::Item { key: format!("{lang}.target"), what: format!("{lang}, one of the app's languages"), state: doctor::State::Todo, fix, standing: false }]));
            todo += 1;
            continue;
        }
        let mut items = doctor::items(&project, &app, lang, true);
        if !entries {
            let flag = if lang == "php" { String::new() } else { format!(" --lang {lang}") };
            // With no app either, `new` makes both, in a folder of its own; `init` is for an app there is.
            let (what, fix) = if found.is_none() {
                items.retain(|i| i.key != format!("{lang}.app"));
                (
                    format!("An app, with Highlevel's entries in {DIR}/"),
                    format!(
                        "This folder holds neither. {} To add them to an app you have, run `highlevel init{flag}` in its folder instead.",
                        create::start_new(&project.root, &flag, doctor::kit_name(lang))
                    ),
                )
            } else {
                (format!("Highlevel's entries, in {DIR}/"), format!("Run `highlevel init{flag}`."))
            };
            items.insert(0, doctor::Item { key: "highlevel".into(), what, state: doctor::State::Todo, fix, standing: true });
        }
        todo += items.iter().filter(|i| i.state == doctor::State::Todo).count();
        unknown += items.iter().filter(|i| i.state == doctor::State::Unknown).count();
        reports.push((lang.clone(), items));
    }
    if cli.json {
        let list: Vec<Value> = reports.iter().map(|(lang, items)| doctor::json(lang, found.as_ref(), items)).collect();
        let pin = if entries { pinned_to(&project) } else { Value::Null };
        println!("{}", json!({ "ok": todo == 0, "version": VERSION, "pin": pin, "languages": list }));
    } else {
        if entries {
            println!("Highlevel {VERSION}; pinned: {}.\n", pin_said(&project));
        }
        let name = if app.name.is_empty() { "this folder".to_string() } else { app.name.clone() };
        for (lang, items) in &reports {
            println!("{name} ({lang})");
            print!("{}", doctor::render(items));
            println!();
        }
        if todo == 0 && unknown > 0 {
            println!(
                "Everything Highlevel could check is in place; {} marked `?`, with how to check {} yourself.",
                count(unknown, "step is not checked, and is", "steps are not checked, and are"),
                if unknown == 1 { "it" } else { "them" }
            );
        } else if todo == 0 {
            println!("Everything the app needs around its code is in place.");
        } else {
            println!("{} to do. Run `highlevel doctor` again once {} done.", count(todo, "step", "steps"), if todo == 1 { "it is" } else { "they are" });
        }
    }
    if todo == 0 {
        OK
    } else {
        FAILED
    }
}

// ------------------------------------------------------------ check

fn check_cmd(cli: &Cli, l: &Loaded) -> u8 {
    if let Err(code) = plannable(cli, l) {
        return code;
    }
    let a = &l.app;
    if cli.json {
        println!(
            "{}",
            json!({
                "ok": true,
                "diagnostics": [],
                "counts": {
                    "models": a.entities.len(),
                    "controllers": a.controllers.len(),
                    "jobs": a.jobs.len(),
                    "actions": a.actions.len(),
                    "notifications": a.notifications.len(),
                    "schedules": a.schedules.len(),
                    "native_functions": a.services.len(),
                    "pages": a.ui.as_ref().map(|_| gen::screens::describe(a).as_array().map_or(0, Vec::len)),
                },
            })
        );
    } else {
        println!(
            "The app is valid: {}, {}, {}, {}, {}{}{}.",
            count(a.entities.len(), "model", "models"),
            count(a.controllers.len(), "API controller", "API controllers"),
            count(a.jobs.len(), "job", "jobs"),
            count(a.schedules.len(), "schedule", "schedules"),
            count(a.services.len(), "native function", "native functions"),
            more(a.actions.len(), a.notifications.len()),
            match &a.ui {
                Some(_) => format!(", pages for {}", count(gen::screens::describe(a).as_array().map_or(0, Vec::len), "model", "models")),
                None => String::new(),
            },
        );
    }
    OK
}

// ------------------------------------------------------------ plan, apply

fn lang_for(l: &Loaded, target: &Target) -> Result<String, String> {
    let targets = l.app.targets.clone();
    match &target.lang {
        None => Ok(targets[0].clone()),
        Some(lang) if targets.contains(lang) => Ok(lang.clone()),
        Some(lang) if check::LANGUAGES.contains(&lang.as_str()) => Err(format!(
            "`{lang}` is not one of this app's targets ({}). Add it with `highlevel target add {lang}` first.",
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
    let mut out = json!({
        "ok": true,
        "lang": plan.lang,
        "files": plan.files.iter().filter(|f| f.action != Action::Unchanged).collect::<Vec<_>>(),
        // As still to come, as the plan says them: `apply` says them once done.
        "own_files": plan.own.as_deref().unwrap_or_default().iter().map(|e| json!({
            "path": e.path,
            "why": e.why.iter().map(|w| wiring::to_come(w)).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "schema": schema,
        "api": plan.api_changes,
        "ejected_behind": plan.behind,
        "summary": {
            "create": plan.count(Action::Create),
            "update": plan.count(Action::Update),
            "delete": plan.count(Action::Delete),
            "unchanged": plan.count(Action::Unchanged),
            "conflict": plan.count(Action::Conflict),
            "own": plan.own.as_ref().map_or(0, Vec::len),
        },
    });
    if let Err(e) = &plan.own {
        out["own_files_error"] = json!(e);
    }
    if let Some(was) = &plan.state_from {
        out["state_from"] = json!(was);
    }
    if let Some(was) = &plan.applied_with {
        out["applied_with"] = json!(was);
    }
    // A generated file edited by hand, with the class of yours over it, where the change can go.
    for file in out["files"].as_array_mut().into_iter().flatten() {
        if let Some(own) = file["path"].as_str().filter(|_| file["action"] == "conflict").and_then(|path| yours_over(plan, path)) {
            file["yours"] = json!(own);
        }
    }
    out
}

/// The app's own files that `apply` edits in place, marked `≈`, each with
/// what it changes there on one line.
fn print_own(edits: &[wiring::OwnEdit], to_come: bool) {
    for e in edits {
        let why: Vec<String> = e
            .why
            .iter()
            .map(|w| if to_come { wiring::to_come(w) } else { lowered(w) })
            .collect();
        println!("  ≈ {}   ({})", e.path, why.join("; "));
    }
}

/// What `apply` changed in the app's own files, by file. A file the plan
/// created is not the app's own yet: what was wired into it is part of it.
fn own_edited(plan: &Plan, done: &[kit::Done]) -> Vec<wiring::OwnEdit> {
    let created = |path: &str| plan.files.iter().any(|f| f.path == path && f.action == Action::Create);
    wiring::edits(done).into_iter().filter(|e| !created(&e.path)).collect()
}

/// `apply`'s JSON answer, with what it changed in the app's own files in
/// place of what the plan foresaw: each change as a line (`kit_wired`; the
/// provider is `provider_registered`), and by file (`own_files`).
fn wired_json(out: &mut serde_json::Value, plan: &Plan, done: &[kit::Done]) {
    let lines: Vec<String> = done.iter().filter(|d| d.path != wiring::PROVIDERS).map(ToString::to_string).collect();
    let edited = own_edited(plan, done);
    out["kit_wired"] = json!(lines);
    out["summary"]["own"] = json!(edited.len());
    out["own_files"] = json!(edited);
}

/// What `apply` changed in the app's own files, after the rest; and the
/// ejected files a change to their model's table did not reach.
fn print_wired(plan: &Plan, done: &[kit::Done]) {
    let edited = own_edited(plan, done);
    if !edited.is_empty() {
        println!("Edited in place, in files of yours (≈):");
        print_own(&edited, false);
    }
    for b in &plan.behind {
        println!("Warning: {}", b.describe());
    }
}

/// A sentence as part of another: its first letter in lower case.
fn lowered(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|c| c.to_lowercase().chain(chars).collect()).unwrap_or_default()
}

/// The plan, file by file. The app's own files that `apply` goes on to edit
/// are listed from the plan's preview of them when `own` is true; `apply`
/// lists them itself, once they are edited.
fn print_plan(l: &Loaded, plan: &Plan, own: bool) {
    println!("Plan for {} ({})\n", app_name(l), plan.lang);
    // Files left as they are, with something to say: ejected ones, mostly.
    let noted: Vec<&project::FilePlan> = plan.files.iter().filter(|f| f.action == Action::Unchanged && f.note.is_some()).collect();
    let edits: &[wiring::OwnEdit] = if own { plan.own.as_deref().unwrap_or_default() } else { &[] };
    if plan.is_empty() {
        println!("Nothing to do. The generated code matches the app's entries.");
        for f in &noted {
            println!("  · {}   ({})", f.path, f.note.as_deref().unwrap_or_default());
        }
        if !edits.is_empty() {
            println!("\nFiles of yours that apply edits in place (≈):");
            print_own(edits, true);
        }
        if let (true, Err(e)) = (own, &plan.own) {
            println!("\nNote: apply would stop at the app's own files: {e}");
        }
        return;
    }
    for f in plan.files.iter().filter(|f| f.action != Action::Unchanged) {
        match &f.note {
            Some(note) => println!("  {} {}   ({note})", symbol(f.action), f.path),
            None => println!("  {} {}", symbol(f.action), f.path),
        }
    }
    for f in &noted {
        println!("  · {}   ({})", f.path, f.note.as_deref().unwrap_or_default());
    }
    if !edits.is_empty() {
        println!("\nFiles of yours that apply edits in place (≈):");
        print_own(edits, true);
    }
    if let (true, Err(e)) = (own, &plan.own) {
        println!("\nNote: apply would write the files above, then stop at the app's own files: {e}");
    }
    if !plan.changes.is_empty() {
        println!("\nSchema, batch {} (`{}` runs it):", plan.state.batch, doctor::app_command(&plan.lang, "migrate"));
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
    let yours = if edits.is_empty() { String::new() } else { format!("; {} of yours to edit in place", count(edits.len(), "file", "files")) };
    println!(
        "\n{} to create, {} to update, {} to delete, {} unchanged{yours}.",
        plan.count(Action::Create),
        plan.count(Action::Update),
        plan.count(Action::Delete),
        plan.count(Action::Unchanged)
    );
    // `apply` says it last, once the change is made.
    if own {
        for b in &plan.behind {
            println!("Warning: {}", b.describe());
        }
    }
}

/// What `apply` did. With `verbose`, the whole plan; otherwise how many
/// files, each schema change, how much of the API changed, and the files
/// with something to say.
fn print_applied(l: &Loaded, plan: &Plan, verbose: bool, upgrade: Option<&Upgrade>) {
    if verbose {
        print_plan(l, plan, false);
        if !plan.is_empty() {
            println!("Applied.");
        }
        print_state_from(l, plan, upgrade);
        return;
    }
    let noted: Vec<&project::FilePlan> = plan.files.iter().filter(|f| f.action == Action::Unchanged && f.note.is_some()).collect();
    if plan.is_empty() {
        println!("Nothing to do. The generated code matches the app's entries.");
    } else {
        let done: Vec<String> = [(Action::Create, "created"), (Action::Update, "updated"), (Action::Delete, "deleted")]
            .iter()
            .filter(|(action, _)| plan.count(*action) > 0)
            .enumerate()
            .map(|(i, (action, word))| {
                let n = plan.count(*action);
                // The first says what is counted.
                if i == 0 { format!("{} {word}", count(n, "file", "files")) } else { format!("{n} {word}") }
            })
            .collect();
        println!("Applied for {} ({}): {}, {} unchanged.", app_name(l), plan.lang, done.join(", "), plan.count(Action::Unchanged));
    }
    if !plan.changes.is_empty() {
        let changes: Vec<String> =
            plan.changes.iter().map(|c| if c.destructive() { format!("{} (loses data)", c.describe()) } else { c.describe() }).collect();
        println!("Schema, batch {}: {}.", plan.state.batch, changes.join("; "));
    }
    if !plan.api_changes.is_empty() {
        let breaking = plan.api_changes.iter().filter(|c| c.breaking).count();
        let of_them = if breaking == 0 { String::new() } else { format!(", {breaking} of them breaking existing clients") };
        println!("API: {}{of_them}.", count(plan.api_changes.len(), "change", "changes"));
    }
    for f in &noted {
        println!("  · {}   ({})", f.path, f.note.as_deref().unwrap_or_default());
    }
    // Said once per apply by hand; `dev` says it when it starts. `upgrade` listed every file before.
    if !plan.is_empty() && upgrade.is_none() && std::env::var_os(dev::CONSOLE).is_none() {
        println!("(`highlevel apply --verbose` lists every file.)");
    }
    print_state_from(l, plan, upgrade);
}

/// Said by the one apply that moves a project an older Highlevel applied
/// to this one, and by the apply that upgrades it.
fn print_state_from(l: &Loaded, plan: &Plan, upgrade: Option<&Upgrade>) {
    match (upgrade, &plan.applied_with, &plan.state_from) {
        (Some(u), _, rewritten) => {
            let rewritten = if rewritten.is_some() { format!(", and rewrote {} in this version's format", project::STATE) } else { String::new() };
            println!("Upgraded {} from Highlevel {} to {VERSION}{rewritten}.", app_name(l), u.from);
            if let Some(pin) = &u.pin {
                println!("{}", pin_moved(pin));
            }
        }
        // A plain apply did the upgrade's work too: said once, as it is the one that moves the project.
        (None, Some(was), rewritten) => {
            let rewritten = if rewritten.is_some() { format!(", and rewrote {} in this version's format", project::STATE) } else { String::new() };
            println!(
                "Note: {} was last applied with Highlevel {was}: this apply also wrote what Highlevel {VERSION} writes differently from the same entries{rewritten}. \
                 Next time you move to a newer Highlevel, `highlevel upgrade` shows that first, on its own.",
                app_name(l)
            );
        }
        (None, None, Some(was)) => println!("Note: {} was written by Highlevel {was}; it is now in the format of Highlevel {VERSION}.", project::STATE),
        (None, None, None) => {}
    }
}

/// An answer about an upgrade carries its versions and what arrived between them.
fn upgraded_json(out: &mut Value, upgrade: Option<&Upgrade>) {
    if let Some(u) = upgrade {
        out["upgrade"] = u.json.clone();
    }
}

fn make_plan(cli: &Cli, l: &Loaded, target: &Target, force: bool) -> Result<Plan, u8> {
    plannable(cli, l)?;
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
        show_plan(l, &plan, false);
    }
    OK
}

/// The plan as `plan` shows it: file by file, then what `apply` would refuse
/// and what it rewrites in the state. Outside `upgrade`, a project an older
/// Highlevel applied is pointed to `upgrade`.
fn show_plan(l: &Loaded, plan: &Plan, upgrading: bool) {
    print_plan(l, plan, true);
    let unwritten = l.project.unwritten(&l.app, &plan.lang);
    if !unwritten.is_empty() {
        println!(
            "\nNote: {} not written in {} yet: {}. `apply` will refuse until they are.",
            count(unwritten.len(), "native function is", "native functions are"),
            plan.lang,
            unwritten.join(", ")
        );
    }
    match (&plan.applied_with, &plan.state_from) {
        (Some(was), rewritten) if !upgrading => {
            let rewritten = if rewritten.is_some() { format!("; applying rewrites {} in this version's format", project::STATE) } else { String::new() };
            println!(
                "\nNote: {} was last applied with Highlevel {was}, so this plan holds what Highlevel {VERSION} writes differently from the same entries, beside any changes to them{rewritten}. \
                 To see what Highlevel {VERSION} writes differently on its own first, run `highlevel upgrade`.",
                app_name(l)
            );
        }
        (_, Some(was)) => println!("\nNote: {} was written by Highlevel {was}; applying rewrites it in the format of Highlevel {VERSION}.", project::STATE),
        _ => {}
    }
}

/// What `apply` says once the Go code is written: how it was wired into the
/// kit, and what is left to do.
fn applied_go(cli: &Cli, l: &Loaded, plan: &Plan, new_stubs: &[String], unwritten: &[String], verbose: bool, upgrade: Option<&Upgrade>) -> u8 {
    // The shell Highlevel writes from php-react's follows the pages, as the
    // kit's own does in PHP: wired in while there are pages.
    let (wired, notes) = match wiring::wire(&l.project, &l.app, "go") {
        Ok(w) => (w.done, w.notes),
        Err(e) => return fail(cli, &e),
    };
    let next = Next::new(l, plan, "go", notes);
    if cli.json {
        let mut out = plan_json(plan);
        out["applied"] = json!(true);
        out["stubs_created"] = json!(new_stubs);
        wired_json(&mut out, plan, &wired);
        out["next"] = json!(next.all());
        upgraded_json(&mut out, upgrade);
        println!("{out}");
        return OK;
    }
    print_applied(l, plan, verbose, upgrade);
    for path in new_stubs {
        println!("Wrote stub {path}");
    }
    print_wired(plan, &wired);
    if !unwritten.is_empty() {
        println!("Warning: generated with stubs for: {}.", unwritten.join(", "));
    }
    print_next(l, &next);
    OK
}

/// What is left to do once the code is written: the steps this change
/// calls for, said each time it does (a migration for each batch); the
/// app's standing needs, said once each, when they first arise (the pages
/// to build once they change); and tips, said once in a project's life.
struct Next {
    changed: Vec<String>,
    standing: Vec<String>,
    tips: Vec<String>,
}

impl Next {
    fn new(l: &Loaded, plan: &Plan, lang: &str, notes: Vec<String>) -> Next {
        let tips = doctor::untold(&l.project, &tips(l, plan));
        // With no app here, what the wiring could not do is in files that are not
        // there yet: `new` makes them, as the step for the app itself says.
        let notes = if doctor::has_app(&l.project.root, lang) { notes } else { Vec::new() };
        // In `new`, what it runs next is not left to the person.
        let ahead: Vec<String> = std::env::var(create::RUNS_NEXT).map(|v| v.lines().map(String::from).collect()).unwrap_or_default();
        let left = |steps: Vec<String>| steps.into_iter().filter(|s| !create::runs_next(s, &ahead)).collect();
        Next { changed: left(changed_steps(l, plan)), standing: left(standing_steps(l, lang, notes)), tips }
    }

    fn all(&self) -> Vec<String> {
        self.changed.iter().chain(&self.tips).chain(&self.standing).cloned().collect()
    }
}

/// What is worth saying once, the first time a change calls for it. With
/// no app to run the code (`--no-app`), nothing is played against one: the
/// first apply once the app is made around it says it.
fn tips(l: &Loaded, plan: &Plan) -> Vec<String> {
    let mut out = Vec::new();
    if plan.lang != "php" && !l.app.routes.is_empty() && doctor::has_app(&l.project.root, &plan.lang) {
        let name = if plan.lang == "go" { "Go" } else { "Rust" };
        out.push(format!("Run `highlevel conform --lang {}` to hold the {name} app to the dry runs, as the PHP app is held.", plan.lang));
    }
    out
}

/// The steps a change calls for, in the language it was applied in.
fn changed_steps(l: &Loaded, plan: &Plan) -> Vec<String> {
    let mut out = Vec::new();
    // Written with no app to run it (`--no-app`): there is nothing to migrate, build or hold to the dry runs.
    if !doctor::has_app(&l.project.root, &plan.lang) {
        return out;
    }
    if plan.lang == "php" && l.app.search_engine() == Some("meilisearch") && l.app.entities.iter().any(|e| !e.searchable.is_empty()) {
        let config_changed = plan.files.iter().any(|f| f.path == "config/highlevel.php" && f.action != Action::Unchanged);
        if config_changed {
            out.push("Send the index settings to Meilisearch: `php artisan scout:sync-index-settings`. Records that exist already are indexed with `php artisan scout:import`.".into());
        }
    }
    // `highlevel dev` migrates by itself, right after this.
    if !plan.changes.is_empty() && !(plan.lang == "php" && std::env::var_os(dev::MIGRATES).is_some()) {
        out.push(format!("Run `{}` to apply the schema changes.", doctor::app_command(&plan.lang, "migrate")));
    }
    out
}

/// What the app needs around its code, as `doctor` finds it by reading
/// files, after what wiring the kit left to do by hand.
fn standing_steps(l: &Loaded, lang: &str, notes: Vec<String>) -> Vec<String> {
    let mut out = notes;
    for item in doctor::items(&l.project, &l.app, lang, false) {
        if item.state == doctor::State::Todo && item.standing && !out.contains(&item.fix) {
            out.push(item.fix);
        }
    }
    out
}

fn print_next(l: &Loaded, next: &Next) {
    for line in next.changed.iter().chain(&next.tips) {
        println!("Next: {line}");
    }
    let fresh = doctor::unsaid(&l.project, &next.standing);
    for line in &fresh {
        println!("Next: {line}");
    }
    let earlier = next.standing.len() - fresh.len();
    if earlier > 0 {
        println!(
            "Next: {} that an earlier apply listed {} still to do: `highlevel doctor` lists {}.",
            count(earlier, "step", "steps"),
            if earlier == 1 { "is" } else { "are" },
            if next.standing.len() == 1 { "it" } else { "every step" }
        );
    } else if !fresh.is_empty() {
        println!("(`highlevel doctor` lists what is still to do, and checks it again.)");
    }
}

/// After the Rust app is written: the kit's own files declare it, the
/// kit's shell follows the pages, and what is left to do is said.
fn applied_rust(cli: &Cli, l: &Loaded, plan: &Plan, new_stubs: &[String], unwritten: &[String], verbose: bool, upgrade: Option<&Upgrade>) -> u8 {
    // The app's own modules first: the shell's wiring finds them declared.
    let (wired, notes) = match wiring::wire(&l.project, &l.app, "rust") {
        Ok(w) => (w.done, w.notes),
        Err(e) => return fail(cli, &e),
    };
    let next = Next::new(l, plan, "rust", notes);
    if cli.json {
        let mut out = plan_json(plan);
        out["applied"] = json!(true);
        out["stubs_created"] = json!(new_stubs);
        wired_json(&mut out, plan, &wired);
        out["next"] = json!(next.all());
        upgraded_json(&mut out, upgrade);
        println!("{out}");
        return OK;
    }
    print_applied(l, plan, verbose, upgrade);
    for path in new_stubs {
        println!("Wrote stub {path}");
    }
    print_wired(plan, &wired);
    if !unwritten.is_empty() {
        println!("Warning: generated with stubs for: {}.", unwritten.join(", "));
    }
    print_next(l, &next);
    OK
}

fn uses_token_auth(app: &AppManifest) -> bool {
    app.apis.iter().any(|a| a.auth == "token")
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
    /// Generate into a folder that holds no app of the language.
    no_app: bool,
}

fn apply(cli: &Cli, l: &Loaded, target: &Target, consent: Consent, verbose: bool, upgrade: Option<&Upgrade>) -> u8 {
    let Consent { destructive, stubs, breaking, force, no_app } = consent;
    if let Err(code) = plannable(cli, l) {
        return code;
    }
    let lang = match lang_for(l, target) {
        Ok(lang) => lang,
        Err(e) => return fail(cli, &e),
    };
    // The first apply in a language writes its code into an app of that
    // language; with none here, it asks to be told that is meant.
    let first = l.project.manifest().map_or(true, |m| m.files.is_empty() || m.lang != lang);
    if first && !no_app && !doctor::has_app(&l.project.root, &lang) {
        let found = doctor::detect(&l.project.root).map(|k| format!(" It holds {}, a {} app.", k.name, k.lang)).unwrap_or_default();
        let make = match create::make_around(&l.project.root, &lang) {
            Some(command) => format!("Run `{command}` to make it from the {} kit around these entries, in this folder.", doctor::kit_name(&lang)),
            None => create::make_from_copy(&l.project.root, &lang),
        };
        let again = target.lang.as_ref().map(|lang| format!(" --lang {lang}")).unwrap_or_default();
        return fail(cli, &format!("this folder holds no {lang} app for the generated code to run in.{found} {make} Or run `highlevel apply{again} --no-app` to write the code here all the same: nothing runs it until the app is made, and `highlevel new` makes the app around it only while the files are as Highlevel wrote them. Nothing was changed."));
    }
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
            // What stands in the way and the ways on, as the command line says them.
            out["help"] = json!(in_terms_of(upgrade, refusal(&plan, if destructive { &[] } else { &losing }, if unbroken { &[] } else { &broken })).trim_end());
            upgraded_json(&mut out, upgrade);
            println!("{out}");
        } else {
            if verbose {
                print_plan(l, &plan, true);
                eprintln!();
            }
            eprint!("{}", in_terms_of(upgrade, refusal(&plan, if destructive { &[] } else { &losing }, if unbroken { &[] } else { &broken })));
            if !verbose {
                eprintln!("(`highlevel plan` shows the whole plan.)");
            }
        }
        return FAILED;
    }
    if let Err(e) = l.project.apply(&plan, upgrade.is_some()) {
        return fail(cli, &e);
    }
    // Written: a pin to an older Highlevel moves to this one.
    if let Some(Err(e)) = upgrade.filter(|u| u.pin.is_some()).map(|_| l.project.set_pin()) {
        return fail(cli, &e);
    }
    if lang == "go" {
        return applied_go(cli, l, &plan, &new_stubs, &unwritten, verbose, upgrade);
    }
    if lang == "rust" {
        return applied_rust(cli, l, &plan, &new_stubs, &unwritten, verbose, upgrade);
    }
    // The provider registered, and the kit's own files following the pages.
    let (kit_wired, kit_notes) = match wiring::wire(&l.project, &l.app, &lang) {
        Ok(w) => (w.done, w.notes),
        Err(e) => return fail(cli, &e),
    };

    let next = Next::new(l, &plan, "php", kit_notes);
    // A route of the developer's own on a generated route's address hides
    // one of the two; only the app itself, booted, can say which.
    let (clashes, unchecked) = if clash::can_run(&l.project.root) && has_php() {
        match clash::find(&l.project.root) {
            Ok(found) => (found, None),
            Err(why) => (Vec::new(), Some(why)),
        }
    } else {
        (Vec::new(), None)
    };
    if cli.json {
        let mut out = plan_json(&plan);
        out["applied"] = json!(true);
        out["route_clashes"] = json!(clashes);
        if let Some(why) = &unchecked {
            out["routes_unchecked"] = json!(why);
        }
        out["stubs_created"] = json!(new_stubs);
        out["provider_registered"] = json!(kit_wired.iter().any(|d| d.path == wiring::PROVIDERS));
        wired_json(&mut out, &plan, &kit_wired);
        out["next"] = json!(next.all());
        upgraded_json(&mut out, upgrade);
        println!("{out}");
        return OK;
    }
    print_applied(l, &plan, verbose, upgrade);
    for path in &new_stubs {
        println!("Wrote stub {path}");
    }
    print_wired(&plan, &kit_wired);
    if !unwritten.is_empty() {
        println!("Warning: generated with stubs for: {}.", unwritten.join(", "));
    }
    for c in &clashes {
        println!("Warning: {}", c.describe());
    }
    if let Some(why) = &unchecked {
        println!("Note: the app did not start, so its routes were not compared with the generated ones: {why}");
    }
    print_next(l, &next);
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
                "app_matches_source": in_step,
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
        println!("The app manifest matches the entries in highlevel/.");
    } else {
        println!("The entries have changed since the last apply. Run `highlevel plan` to see how.");
    }
    if ok {
        OK
    } else {
        FAILED
    }
}

// ------------------------------------------------------------ upgrade

/// A project moved to this Highlevel by `upgrade --apply`: the version that
/// last wrote its state, and what the answer in JSON says of the upgrade.
struct Upgrade {
    from: String,
    json: Value,
    /// The pin to an older Highlevel that the upgrade moves to this one.
    pin: Option<String>,
}

/// What the move of a pin to an older Highlevel says, once made.
fn pin_moved(was: &str) -> String {
    format!(
        "Pinned this project to Highlevel {}, from {was} (`{}` in {DIR}/app.json).",
        project::shown_minor(project::this_minor()),
        project::PIN
    )
}

/// `highlevel upgrade`: the Highlevel that last wrote the project's state
/// and this one, what arrived between them, and the plan of what this one
/// writes differently from the same entries. With --apply, it writes the
/// plan as `apply` does, which records this version in the state, and
/// moves a pin to an older Highlevel to this one.
fn upgrade_cmd(cli: &Cli, l: &Loaded, args: &UpgradeArgs) -> u8 {
    let manifest = match l.project.manifest() {
        Ok(m) => m,
        Err(e) => return fail(cli, &e),
    };
    let this = project::shown_minor(project::this_minor());
    // A pin to an older Highlevel, which the upgrade moves here.
    let pin = match l.project.pin() {
        Some(Ok(pin)) if pin < project::this_minor() => Some(project::shown_minor(pin)),
        _ => None,
    };
    // Nothing applied yet, or applied by this version or a newer one: there
    // is no code to move, and at most the pin.
    let applied = (!manifest.files.is_empty()).then(|| manifest.tool_version.clone());
    let newer = applied.as_ref().is_some_and(|from| project::Writer { version: from.clone(), format: manifest.state_format }.newer());
    if applied.as_ref().is_none_or(|from| newer || project::version(from) == project::version(VERSION)) {
        let said = match &applied {
            None => "nothing has been applied in this project yet".to_string(),
            Some(from) if newer => format!("{} was last applied with Highlevel {from}, which is newer than this one", app_name(l)),
            Some(from) => format!("{} was last applied with Highlevel {from}, this version", app_name(l)),
        };
        // A newer Highlevel's state is not written to, so its pin is not moved here either.
        let moves = pin.filter(|_| !newer);
        if let (Some(_), true) = (&moves, args.apply) {
            if let Err(e) = l.project.set_pin() {
                return fail(cli, &e);
            }
        }
        if cli.json {
            let mut upgrade = json!({ "from": applied, "to": VERSION, "needed": moves.is_some() });
            if let Some(was) = &moves {
                upgrade["pin"] = json!({ "from": was, "to": this });
            }
            println!("{}", json!({ "ok": true, "upgrade": upgrade }));
            return OK;
        }
        match &moves {
            Some(was) if args.apply => println!("{}", pin_moved(was)),
            Some(was) => println!(
                "Nothing to upgrade in the code: {said}. The project is pinned to Highlevel {was} (`{}` in {DIR}/app.json): run `highlevel upgrade --apply` to pin it to Highlevel {this}.",
                project::PIN
            ),
            None if applied.is_none() => println!("Nothing to upgrade: {said}. `highlevel plan` shows what Highlevel {VERSION} would write, and `highlevel apply` writes it."),
            None => println!("Nothing to upgrade: {said}."),
        }
        return OK;
    }
    let from = applied.unwrap_or_default();
    if let Err(code) = plannable(cli, l) {
        return code;
    }
    let applied = match l.project.app() {
        Ok(app) => app,
        Err(e) => return fail(cli, &e),
    };
    // Changes to the entries would be planned beside Highlevel's own.
    let changed = entry_changes(&applied, &l.app, false);
    let arrived = match changelog::between(&from, VERSION) {
        Ok(sections) => sections,
        Err(e) => return fail(cli, &e),
    };
    let mut info = json!({
        "from": from,
        "to": VERSION,
        "needed": true,
        "changelog": arrived,
        "entries_changed": changed,
        "with_entries": args.with_entries && !changed.is_empty(),
    });
    if let Some(was) = &pin {
        info["pin"] = json!({ "from": was, "to": this });
    }
    if !changed.is_empty() && !args.with_entries {
        let help = entries_in_the_way(&from, &changed);
        if cli.json {
            println!("{}", json!({ "ok": false, "error": "the entries have changed since the last apply", "upgrade": info, "help": help.trim_end() }));
        } else {
            eprint!("{help}");
        }
        return FAILED;
    }
    // In the language the state was written for, while the app is still generated in it.
    let target = Target { lang: Some(manifest.lang.clone()).filter(|lang| l.app.targets.contains(lang)) };
    let upgrade = Upgrade { from: from.clone(), json: info, pin: pin.clone() };
    if args.apply {
        let consent = Consent {
            destructive: args.allow_destructive,
            stubs: args.allow_stubs,
            breaking: args.allow_breaking,
            force: args.force,
            no_app: false,
        };
        return apply(cli, l, &target, consent, args.verbose, Some(&upgrade));
    }
    let plan = match make_plan(cli, l, &target, false) {
        Ok(plan) => plan,
        Err(code) => return code,
    };
    if cli.json {
        let mut out = plan_json(&plan);
        upgraded_json(&mut out, Some(&upgrade));
        println!("{out}");
        return OK;
    }
    println!("{} was last applied with Highlevel {from}, and this is Highlevel {VERSION}.\n", app_name(l));
    print_arrived(&from, &arrived, args.verbose);
    if changed.is_empty() {
        println!("\nWhat Highlevel {VERSION} writes differently from the same entries:\n");
    } else {
        println!("\nThe entries have changed since the last apply too, so the plan holds their changes beside what Highlevel {VERSION} writes differently:");
        println!("{}\n", entry_changes_shown(&changed));
    }
    show_plan(l, &plan, true);
    let both = if changed.is_empty() { "" } else { " --with-entries" };
    let mut what: Vec<String> = Vec::new();
    if !plan.is_empty() {
        what.push("write it".into());
    }
    what.push(format!("record Highlevel {VERSION} in {}/files.json", project::STATE));
    if let Some(was) = &pin {
        what.push(format!("move the pin in {DIR}/app.json from Highlevel {was} to {this}"));
    }
    let last = what.pop().unwrap_or_default();
    let what = if what.is_empty() { last } else { format!("{} and {last}", what.join(", ")) };
    println!("\nRun `highlevel upgrade --apply{both}` to {what}.");
    OK
}

/// What arrived after a version, from the changelog: each version's heading
/// and the headline of each change; with `verbose`, each change in full.
fn print_arrived(from: &str, arrived: &[changelog::Section], verbose: bool) {
    if arrived.is_empty() {
        println!("The changelog of Highlevel {VERSION} says nothing of what arrived after {from}.");
        return;
    }
    println!("What arrived after Highlevel {from}:");
    for s in arrived {
        match (verbose, s.lead()) {
            (true, _) | (_, "") => println!("  {}", s.heading),
            (false, lead) => println!("  {}: {lead}.", s.heading),
        }
        if verbose && !s.about.is_empty() {
            println!("    {}", s.about);
        }
        for item in &s.items {
            println!("    - {}", if verbose { &item.text } else { &item.headline });
        }
    }
    if !verbose {
        println!("  (`highlevel upgrade --verbose` gives each in full.)");
    }
}

/// Why `upgrade` stops while the entries have changed since the last apply:
/// those changes would be planned beside Highlevel's own. And the ways on.
fn entries_in_the_way(from: &str, changed: &[Value]) -> String {
    let n = changed.len();
    let (the_change, it, its) = if n == 1 { ("the change", "it", "its change") } else { ("the changes", "them", "their changes") };
    let mut out = format!(
        "error: {} changed since the last apply {} in the way: the plan would mix {its} with what Highlevel {VERSION} writes differently.\n",
        count(n, "entry", "entries"),
        if n == 1 { "stands" } else { "stand" }
    );
    out.push_str(&entry_changes_shown(changed));
    out.push_str(&format!(
        "\nTo go on, one of:\n  \
         - set {the_change} aside (with `git stash`, say), upgrade, then bring {it} back and apply {it};\n  \
         - upgrade with both, shown together in one plan: `highlevel upgrade --with-entries`;\n  \
         - if Highlevel {from}, which applied the entries last, is still installed: apply {the_change} with it first, then run `highlevel upgrade` again; its plan then holds what Highlevel {VERSION} writes differently, alone.\n\
         Nothing was changed.\n"
    ));
    out
}

/// Changes to the entries, a few by name, as lines: `diff` lists every one.
fn entry_changes_shown(changed: &[Value]) -> String {
    const SHOWN: usize = 6;
    let mut lines: Vec<String> = changed.iter().take(SHOWN).map(|c| format!("  {}", entry_change(c))).collect();
    if changed.len() > SHOWN {
        lines.push(format!("  and {} more: `highlevel diff` lists every one", changed.len() - SHOWN));
    }
    lines.join("\n")
}

// ------------------------------------------------------------ status

/// What `status` says of generated files edited by hand: that `apply`
/// stops at them, and the ways on, in the words `apply` uses for them.
fn escaped_help(escaped: &[String], yours: impl Fn(&str) -> Option<String>) -> Option<String> {
    if escaped.is_empty() {
        return None;
    }
    let paths: Vec<&str> = escaped.iter().map(String::as_str).collect();
    let them = if paths.len() == 1 { "this file" } else { "these files" };
    Some(format!("`apply` stops at {them}. {}", ways_on(&paths, yours)))
}

/// The files edited by hand, under their heading, with the ways on.
fn print_escaped(escaped: &[String], help: Option<&str>) {
    if escaped.is_empty() {
        return;
    }
    println!("\nEscaped (edited by hand since they were generated)");
    for path in escaped {
        println!("  ! {path}");
    }
    for line in help.unwrap_or_default().lines() {
        println!("  {line}");
    }
}

/// The minor version of Highlevel the project is pinned to, as written:
/// null with none.
fn pinned_to(p: &Project) -> Value {
    match p.pin() {
        Some(Ok(pin)) => json!(project::shown_minor(pin)),
        Some(Err(text)) => json!(text),
        None => Value::Null,
    }
}

/// The pin, as `status` and `doctor` say it.
fn pin_said(p: &Project) -> String {
    let this = project::this_minor();
    let at = format!("(`{}` in {DIR}/app.json)", project::PIN);
    match p.pin() {
        Some(Ok(pin)) if pin == this => format!("Highlevel {} {at}", project::shown_minor(pin)),
        Some(Ok(pin)) if pin < this => format!(
            "Highlevel {} {at}, an older one than this: `highlevel upgrade` shows what moving it to {} changes",
            project::shown_minor(pin),
            project::shown_minor(this)
        ),
        Some(Ok(pin)) => format!("Highlevel {} {at}, a newer one than this", project::shown_minor(pin)),
        Some(Err(text)) => format!("`{text}` {at} is not a minor version of Highlevel: `highlevel check` says what it should be"),
        None => format!("not yet (the next command that writes to the project pins it to Highlevel {})", project::shown_minor(this)),
    }
}

/// What `status` can still say while the entries are invalid: their
/// problems, what was generated, and the files edited by hand.
fn status_of_invalid(cli: &Cli, l: &Loaded) -> u8 {
    let p = &l.project;
    let manifest = p.manifest().unwrap_or_default();
    let escaped = p.escaped().unwrap_or_default();
    // No plan can be made: the classes of yours are those the last apply wrote.
    let help = escaped_help(&escaped, |path| yours_over_written(&manifest, path));
    let folder = p.root.canonicalize().ok().and_then(|r| r.file_name().map(|n| n.to_string_lossy().to_string()));
    let name = l.source.app.as_ref().map(|a| a.name.clone()).or(folder).unwrap_or_else(|| "app".into());
    let unread: std::collections::BTreeSet<&str> =
        l.diags.iter().filter(|d| d.code == "json").map(|d| d.span.file.as_str()).collect();
    if cli.json {
        println!(
            "{}",
            json!({
                "ok": false,
                "app": name,
                "version": VERSION,
                "root": p.root.display().to_string(),
                "diagnostics": l.diags.iter().map(diag_json).collect::<Vec<_>>(),
                "entry_files": l.files.len(),
                "unread_files": unread,
                "generated_files": manifest.files.len(),
                "ejected": manifest.ejected.keys().collect::<Vec<_>>(),
                "laravel": { "app": p.root.join("artisan").exists() },
                "escaped": escaped,
                "escaped_help": help,
                "pending": null,
                "plan_errors": [],
            })
        );
        return FAILED;
    }
    println!("{name} (Highlevel {VERSION})");
    println!("  folder     {}", p.root.display());
    let unread_note = if unread.is_empty() { String::new() } else { format!(" ({} could not be read)", unread.len()) };
    println!("  entries    {}{unread_note}", count(l.files.len(), "file", "files"));
    println!("  generated  {}", count(manifest.files.len(), "file", "files"));
    println!("\nProblems");
    for d in &l.diags {
        println!("  error: {}", d.message);
        println!("    --> {}", diag::place(&d.span));
    }
    println!("  `highlevel check` says more about each.");
    print_escaped(&escaped, help.as_deref());
    println!("\nPending");
    println!("  Nothing can be planned or applied until the entries are valid.");
    FAILED
}

fn status(cli: &Cli, l: &Loaded) -> u8 {
    if !l.diags.is_empty() {
        return status_of_invalid(cli, l);
    }
    let s = &l.app;
    let p = &l.project;
    let targets = s.targets.clone();
    let resources = s.controllers.len();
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
        .services
        .iter()
        .map(|n| {
            let mut row = json!({ "name": n.name });
            for lang in check::LANGUAGES {
                row[lang] = json!(p.body_state(&n.name, lang));
            }
            row
        })
        .collect();
    let (pending, unplanned) = pending_plan(l, &targets[0]);
    let escaped = p.escaped().unwrap_or_default();
    // The ways on, as `apply` would name them: from its plan when one can be made.
    let help = escaped_help(&escaped, |path| match &pending {
        Some(plan) => yours_over(plan, path).map(String::from),
        None => yours_over_written(&manifest, path),
    });
    let found = doctor::detect(&p.root);
    let pages = l.app.ui.as_ref().map(|ui| {
        let tokens: usize = ui::MODES.iter().filter_map(|m| ui.tokens.mode(m)).map(|m| m.len()).sum();
        json!({
            "kit": ui.kit,
            "api": ui.api,
            "prefix": ui.prefix,
            "screens": gen::screens::describe(&l.app).as_array().map_or(0, Vec::len),
            "tokens": tokens,
            "kit_found": found.as_ref().is_some_and(|k| k.components && targets.iter().any(|t| t == k.lang)),
        })
    });
    let laravel = json!({
        "app": doctor::has_app(&p.root, "php"),
        "provider_registered": p.read("bootstrap/providers.php").is_some_and(|t| t.contains("HighlevelServiceProvider")),
        "sanctum": if uses_token_auth(s) { json!(has_package(p, "laravel/sanctum")) } else { json!(null) },
    });
    // The app around the code, in each of the app's languages.
    let apps: Vec<Value> = targets
        .iter()
        .map(|lang| {
            let here = found.as_ref().filter(|k| k.lang == lang.as_str());
            let wired = here.map(|_| match lang.as_str() {
                "go" => ("wired into bootstrap/app.go", p.read("bootstrap/app.go").is_some_and(|t| t.contains("withHighlevel("))),
                "rust" => ("declared in src/lib.rs", p.read("src/lib.rs").is_some_and(|t| t.contains("pub mod highlevel;"))),
                _ => ("provider registered", laravel["provider_registered"] == json!(true)),
            });
            json!({
                "lang": lang,
                "here": here.is_some(),
                "kit": here.map(|k| k.name.clone()),
                "wired": wired.map(|(_, ok)| ok),
                "wired_as": wired.map(|(what, _)| what),
            })
        })
        .collect();

    if cli.json {
        println!(
            "{}",
            json!({
                "ok": true,
                "app": app_name(l),
                "version": VERSION,
                "pin": pinned_to(p),
                "root": p.root.display().to_string(),
                "targets": targets,
                "counts": {
                    "models": s.entities.len(), "controllers": resources, "jobs": s.jobs.len(),
                    "actions": s.actions.len(), "notifications": s.notifications.len(),
                    "schedules": s.schedules.len(), "native_functions": s.services.len(),
                },
                "generated_files": manifest.files.len(),
                "yours": manifest.files.iter().filter(|(_, m)| m.owned).map(|(p, _)| p).collect::<Vec<_>>(),
                "ejected": manifest.ejected.keys().collect::<Vec<_>>(),
                "languages": languages,
                "native_functions": natives,
                "laravel": laravel,
                "apps": apps,
                "pages": pages,
                "connections": l.app.connections,
                "domains": s.domains,
                "escaped": escaped,
                // What to do about them, as `apply` says it when it stops at them.
                "escaped_help": help,
                "pending": pending.as_ref().map(plan_json),
                // Why there is no plan, in `plan`'s own words.
                "plan_errors": unplanned.iter().map(diag_json).collect::<Vec<_>>(),
            })
        );
        return OK;
    }

    println!("{} (Highlevel {VERSION})", app_name(l));
    println!("  folder     {}", p.root.display());
    println!("  pinned     {}", pin_said(p));
    println!(
        "  app        {}, {}, {}, {}, {}{}",
        count(s.entities.len(), "model", "models"),
        count(resources, "API controller", "API controllers"),
        count(s.jobs.len(), "job", "jobs"),
        count(s.schedules.len(), "schedule", "schedules"),
        count(s.services.len(), "native function", "native functions"),
        more(s.actions.len(), s.notifications.len()),
    );
    println!("  targets    {}", targets.join(", "));
    let yours = manifest.files.values().filter(|m| m.owned).count();
    let mut also = Vec::new();
    if yours > 0 {
        also.push(format!("{yours} of them yours once written"));
    }
    if !manifest.ejected.is_empty() {
        also.push(format!("{} ejected", count(manifest.ejected.len(), "file", "files")));
    }
    let also = if also.is_empty() { String::new() } else { format!(" ({})", also.join("; ")) };
    println!("  generated  {}{also}", count(manifest.files.len(), "file", "files"));
    if let Some(pages) = &pages {
        let at = pages["prefix"].as_str().map(|p| format!("/{p}")).unwrap_or_else(|| "/".into());
        let screens = pages["screens"].as_u64().unwrap_or(0) as usize;
        let tokens = pages["tokens"].as_u64().unwrap_or(0) as usize;
        let kit = if pages["kit_found"].as_bool() == Some(true) { "" } else { " (the kit's files are not in the app yet)" };
        println!(
            "  pages      {} on the {} kit at {at}, {} over the kit's{kit}",
            count(screens, "model", "models"),
            pages["kit"].as_str().unwrap_or("react"),
            count(tokens, "design token", "design tokens"),
        );
    }

    println!("\nLanguages");
    for lang in check::LANGUAGES {
        let unwritten = p.unwritten(&l.app, lang);
        let state = if !gen::has_emitter(lang) {
            "not generated yet".to_string()
        } else if unwritten.is_empty() {
            "can be generated".to_string()
        } else {
            format!("blocked: {} not written ({})", count(unwritten.len(), "function", "functions"), unwritten.join(", "))
        };
        let mark = if targets.iter().any(|t| t == lang) { "*" } else { " " };
        println!("  {mark} {lang:<5} {state}");
    }
    println!("  (* = a target of this app)");

    if !s.services.is_empty() {
        let width = s.services.iter().map(|n| n.name.len()).max().unwrap_or(0).max(8);
        println!("\nNative functions");
        println!("  {:<width$}  {:<8} {:<8} {:<8}", "", "php", "go", "rust");
        for n in &s.services {
            let cell = |lang| match p.body_state(&n.name, lang) {
                BodyState::Written => "written",
                BodyState::Stub => "stub",
                BodyState::Missing => "missing",
            };
            println!("  {:<width$}  {:<8} {:<8} {:<8}", n.name, cell("php"), cell("go"), cell("rust"));
        }
    }

    let yes_no = |ok: bool| if ok { "yes" } else { "no" };
    for app in &apps {
        let lang = app["lang"].as_str().unwrap_or_default();
        let (heading, what) = match lang {
            "go" => ("Go app", "Go app in this folder"),
            "rust" => ("Rust app", "Rust app in this folder"),
            _ => ("Laravel app", "Laravel app in this folder"),
        };
        println!("\n{heading}");
        match app["kit"].as_str() {
            Some(kit) => println!("  {what:<30} yes: {kit}"),
            None => println!("  {what:<30} no"),
        }
        if let Some(wired) = app["wired"].as_bool() {
            println!("  {:<30} {}", app["wired_as"].as_str().unwrap_or_default(), yes_no(wired));
        }
        if lang == "php" && uses_token_auth(s) {
            println!("  {:<30} {}", "Sanctum installed (token auth)", yes_no(laravel["sanctum"] == json!(true)));
        }
    }
    println!("  `highlevel doctor` checks everything else the app needs around its code.");

    if !s.domains.is_empty() {
        println!("\nDomains");
        let mut names: Vec<Option<&str>> = s.domains.iter().map(|d| Some(d.as_str())).collect();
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
                count(entities, "model", "models"),
                count(jobs, "job", "jobs")
            );
        }
    }

    let connections = &l.app.connections;
    if connections.len() > 1 {
        println!("\nDatabase connections");
        for (name, driver) in connections {
            let tables = s.entities.iter().filter(|e| &e.connection == name).count();
            println!("  {name:<12} {driver:<8} {}", count(tables, "model", "models"));
        }
    }

    print_escaped(&escaped, help.as_deref());

    println!("\nPending");
    match &pending {
        Some(plan) if plan.is_empty() => println!("  Nothing. The generated code matches the app's entries."),
        Some(plan) => println!(
            "  {} to create, {} to update, {} to delete, {} in conflict. Run `highlevel plan` to see them.",
            plan.count(Action::Create),
            plan.count(Action::Update),
            plan.count(Action::Delete),
            plan.count(Action::Conflict)
        ),
        None => print_unplanned(&unplanned),
    }
    OK
}

/// The plan `status` shows, or why there is none, in `plan`'s own words.
fn pending_plan(l: &Loaded, lang: &str) -> (Option<Plan>, Vec<Diagnostic>) {
    let problems = l.project.plan_problems(&l.source, &l.app);
    if !problems.is_empty() {
        return (None, problems);
    }
    match l.project.plan(&l.app, lang, false) {
        Ok(plan) => (Some(plan), Vec::new()),
        Err(errors) => (None, errors.into_iter().map(|e| Diagnostic::new("plan", &diag::Span::default(), e)).collect()),
    }
}

/// Under Pending, why nothing can be planned.
fn print_unplanned(why: &[Diagnostic]) {
    println!("  The plan cannot be made, so nothing can be applied:");
    for d in why {
        println!("  error: {}", d.message);
        if !d.span.file.is_empty() {
            println!("    --> {}", diag::place(&d.span));
        }
    }
}

// ------------------------------------------------------------ add

fn add_cmd(cli: &Cli, l: &Loaded, add: &Add) -> u8 {
    edit_cmd(cli, l, "Added", |ctx| add_edit(ctx, add))
}

/// Make one edit to the entries: build it, check the app with it, write it.
fn edit_cmd(cli: &Cli, l: &Loaded, done: &str, build: impl FnOnce(&ops::Ctx) -> Result<ops::Edit, ops::Failure>) -> u8 {
    if let Err(code) = valid(cli, l) {
        return code;
    }
    edit_with(cli, l, done, build)
}

/// What `write` is given: one file's content, or a map of files.
fn written(file: Option<&str>, content: Option<&str>, delete: bool) -> Result<Vec<(String, Option<serde_json::Value>)>, String> {
    if let (Some(file), true) = (file, delete) {
        return Ok(vec![(file.to_string(), None)]);
    }
    let text = match content {
        Some(text) => text.to_string(),
        None => {
            let mut text = String::new();
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut text).map_err(|e| format!("cannot read standard input: {e}"))?;
            text
        }
    };
    let value: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("the content is not JSON: {e}"))?;
    match (file, value) {
        (Some(file), value) => Ok(vec![(file.to_string(), Some(value))]),
        (None, serde_json::Value::Object(map)) => {
            Ok(map.into_iter().map(|(path, value)| (path, (!value.is_null()).then_some(value))).collect())
        }
        (None, _) => Err("Without a file, the content is an object that maps each file to what it holds.".into()),
    }
}

/// `write` does not ask for valid entries first: it is also how invalid ones are put right.
fn write_cmd(cli: &Cli, l: &Loaded, file: Option<&str>, content: Option<&str>, delete: bool) -> u8 {
    match written(file, content, delete) {
        Ok(files) => edit_with(cli, l, "Written", |ctx| ops::write_files(ctx, &files)),
        Err(e) => fail(cli, &e),
    }
}

fn edit_with(cli: &Cli, l: &Loaded, done: &str, build: impl FnOnce(&ops::Ctx) -> Result<ops::Edit, ops::Failure>) -> u8 {
    let ctx = ops::Ctx { project: &l.project, files: &l.files, source: &l.source };
    let result = build(&ctx).and_then(|edit| ops::commit(&ctx, &edit).map(|_| edit));
    match result {
        Ok(edit) => {
            let done = edit.verb.unwrap_or(done);
            let files: Vec<&str> = edit.files.iter().chain(&edit.other).map(|(path, _)| path.as_str()).collect();
            if cli.json {
                let mut out = json!({ "ok": true, "files": files, "deleted": edit.delete, done.to_lowercase(): edit.summary, "notes": edit.notes });
                if !edit.dropped.is_empty() {
                    out["dropped"] = edit.dropped.iter().map(|(entry, fields)| (entry.clone(), json!(fields))).collect();
                }
                println!("{out}");
            } else {
                println!("{done} {}", edit.summary);
                for file in files {
                    println!("  {file}");
                }
                for file in &edit.delete {
                    println!("  - {file}");
                }
                for note in &edit.notes {
                    println!("Note: {note}");
                }
                println!("Run `highlevel plan` to see what it changes.");
            }
            OK
        }
        Err(ops::Failure::Usage(message)) => fail(cli, &message),
        Err(ops::Failure::Invalid { diags }) => {
            if cli.json {
                let list: Vec<_> = diags.iter().map(diag_json).collect();
                println!("{}", json!({ "ok": false, "diagnostics": list }));
            } else {
                print_diags(&diags);
            }
            FAILED
        }
    }
}

fn add_edit(ctx: &ops::Ctx, add: &Add) -> Result<ops::Edit, ops::Failure> {
    match add {
        Add::Model { name, fields, domain } => ops::add_model(ctx, name, domain.as_deref(), fields),
        Add::Field { model, field, show, no_show, ask, no_ask } => {
            let reach = ops::Reach { show: tristate(*show, *no_show).unwrap_or(true), ask: tristate(*ask, *no_ask).unwrap_or(true) };
            ops::add_field(ctx, model, field, reach)
        }
        Add::Policy { model, rules } => ops::add_policy(ctx, model, rules),
        Add::Resource { model, api, fields, ask, only, filter, sort } => ops::add_resource(
            ctx,
            &ops::ResourceArgs { model, api, fields, ask, only, filter, sort },
        ),
        Add::Ui { kit, api, prefix } => ops::add_ui(ctx, &ops::UiArgs { kit: kit.as_deref(), api: api.as_deref(), prefix: prefix.as_deref() }),
        Add::Api { version, auth, register, no_register } => {
            let register = if *register { Some(true) } else if *no_register { Some(false) } else { None };
            ops::add_api(ctx, version, auth.as_deref(), register)
        }
        Add::Native { name, params, returns, uses } => ops::add_native(
            ctx,
            &ops::NativeArgs { name, params, returns: returns.as_deref(), uses },
        ),
        Add::Job { name, params, sync, timeout, queue, retries, steps, domain } => ops::add_job(
            ctx,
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
        Add::Action { name, params, returns, steps, no_transaction, domain } => ops::add_action(
            ctx,
            &ops::ActionArgs {
                name,
                domain: domain.as_deref(),
                params,
                returns: returns.as_deref(),
                no_transaction: *no_transaction,
                steps,
            },
        ),
        Add::Notification { name, to, params, via, subject, lines, action_text, action_url, data, notice_title, notice_body, notice_url, tone, queued, domain } => ops::add_notification(
            ctx,
            &ops::NotificationArgs {
                name,
                domain: domain.as_deref(),
                to: to.as_deref(),
                params,
                via,
                subject: subject.as_deref(),
                lines,
                action: action_text.as_deref().zip(action_url.as_deref()),
                data,
                notice: [notice_title.as_deref(), notice_body.as_deref(), notice_url.as_deref(), tone.as_deref()],
                queued: *queued,
            },
        ),
        Add::Endpoint { model, name, action, api, method, collection, allow } => ops::add_endpoint(
            ctx,
            &ops::EndpointArgs {
                model,
                name,
                action,
                api,
                method: method.as_deref(),
                collection: *collection,
                allow: allow.as_deref(),
            },
        ),
        Add::Search { model, fields, engine } => ops::add_search(ctx, model, fields, engine.as_deref()),
        Add::Hook { model, on, job, sync } => ops::add_hook(ctx, model, on, job, *sync),
        Add::Schedule { cadence, job, sync, timezone } => ops::add_schedule(
            ctx,
            &ops::ScheduleArgs { cadence, job, sync: *sync, timezone: timezone.as_deref() },
        ),
        Add::Term { term, text } => ops::add_term(ctx, term, text),
        Add::Page { name, title, path, icon, range, allow, no_nav, domain } => ops::add_page(
            ctx,
            &ops::PageArgs {
                name,
                title: title.as_deref(),
                path: path.as_deref(),
                icon: icon.as_deref(),
                range: range.as_deref(),
                allow,
                nav: no_nav.then_some(false),
                domain: domain.as_deref(),
            },
        ),
        Add::Block { page, block, into, tab, before } => match ops::block(block) {
            Ok(b) => ops::add_block(ctx, page, b, &ops::Place { into: into.as_deref(), tab: tab.as_deref(), before: before.as_deref(), last: false }),
            Err(message) => Err(ops::Failure::Usage(message)),
        },
        Add::Module { name, force } => modules::add(ctx, name, *force),
        Add::Test { action, name, given, who, records, pretend, now, returns, fails, status, leaves, tells, starts, sends } => ops::add_test(
            ctx,
            &ops::TestArgs {
                action,
                name,
                given: given.as_deref(),
                who: who.as_deref(),
                records: records.as_deref(),
                pretend: pretend.as_deref(),
                now: now.as_deref(),
                returns: returns.as_deref(),
                fails: fails.as_deref(),
                status: *status,
                leaves: leaves.as_deref(),
                tells,
                starts,
                sends,
            },
        ),
    }
}

// ------------------------------------------------------------ routes, schedules

/// A JSON flag as written, or the file it names with `@`.
fn json_flag(text: Option<&str>, flag: &str) -> Result<Option<serde_json::Value>, String> {
    let Some(text) = text else { return Ok(None) };
    let text = match text.strip_prefix('@') {
        Some(file) => std::fs::read_to_string(file).map_err(|e| format!("cannot read {file}: {e}"))?,
        None => text.to_string(),
    };
    serde_json::from_str(&text).map(Some).map_err(|e| format!("{flag} is not JSON: {e}"))
}

fn scenario_of(entry: Vec<String>, who: Option<&str>, json_args: [Option<&str>; 3], now: Option<&str>) -> Result<dry::Scenario, String> {
    let [data, records, pretend] = json_args;
    Ok(dry::Scenario {
        entry,
        who: who.map(str::to_string),
        data: json_flag(data, "--data")?,
        records: json_flag(records, "--records")?,
        pretend: json_flag(pretend, "--pretend")?,
        now: now.map(str::to_string),
        sync_queue: false,
    })
}

/// `highlevel try`: play one way into the app without touching anything.
fn try_cmd(cli: &Cli, l: &Loaded, entry: &[String], who: Option<&str>, json_args: [Option<&str>; 3], now: Option<&str>) -> u8 {
    if let Err(code) = valid(cli, l) {
        return code;
    }
    match scenario_of(entry.to_vec(), who, json_args, now).and_then(|scenario| dry::play(&l.app, &scenario)) {
        Ok(result) => {
            if cli.json {
                println!("{result}");
            } else {
                print!("{}", dry::render(&result));
            }
            OK
        }
        Err(message) => fail(cli, &message),
    }
}

/// `highlevel conform`: the dry runs, played against the running app.
fn conform(cli: &Cli, l: &Loaded, host: Option<&str>, only: Option<&str>, lang: Option<&str>) -> u8 {
    if let Err(code) = valid(cli, l) {
        return code;
    }
    // The language last applied, unless another of the app's targets is asked for.
    let applied = l.project.manifest().ok().map(|m| m.lang).filter(|lang| l.app.targets.contains(lang));
    let lang = match lang.map(str::to_string).or(applied).map_or_else(|| lang_for(l, &Target { lang: None }), |lang| lang_for(l, &Target { lang: Some(lang) })) {
        Ok(lang) => lang,
        Err(e) => return fail(cli, &e),
    };
    let mut server: Option<std::process::Child> = None;
    let address = match host {
        Some(address) => address.to_string(),
        None => {
            let served = match lang.as_str() {
                "go" => serve_go(l),
                "rust" => serve_rust(l, !cli.json),
                _ => serve_php(l),
            };
            match served {
                Ok((address, child)) => {
                    server = Some(child);
                    address
                }
                Err(e) => return fail(cli, &e),
            }
        }
    };
    // Go builds the app before it serves it; Rust's is built by then, and migrates first.
    let wait = std::time::Duration::from_secs(match (&server, lang.as_str()) {
        (None, _) => 2,
        (Some(_), "go") => 300,
        (Some(_), "rust") => 60,
        (Some(_), _) => 20,
    });
    let aside = |_: &conform::Case| -> Option<String> { None };
    // A host that stops before it answers, as Go's does when the app does not build, says why.
    if let Some(child) = server.as_mut() {
        let until = std::time::Instant::now() + wait;
        while std::net::TcpStream::connect(&address).is_err() && std::time::Instant::now() < until {
            if let Ok(Some(_)) = child.try_wait() {
                let log = match lang.as_str() {
                    "go" => "go-test.log",
                    "rust" => "rust-test.log",
                    _ => "server.log",
                };
                let said = log_tail(&l.project.root.join("storage/framework/testing/highlevel").join(log), 20);
                return fail(cli, &format!("the {lang} host stopped before it answered:\n{said}"));
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    }
    let report = conform::Host::reach(&address, wait).and_then(|mut h| {
        conform::run(&l.app, &mut h, only, aside, |case| {
            if !cli.json {
                eprint!("{}", if case["ok"] == true { "." } else { "F" });
            }
        })
    });
    if let Some(mut child) = server {
        // Go's host is the test binary `go test` starts, and Rust's a test
        // binary too: the whole group is asked to stop, so that the test
        // ends as tests do, then made to.
        #[cfg(unix)]
        {
            dev::signal(&child, false);
            let until = std::time::Instant::now() + std::time::Duration::from_secs(5);
            while matches!(child.try_wait(), Ok(None)) && std::time::Instant::now() < until {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            dev::signal(&child, true);
        }
        let _ = child.kill();
        let _ = child.wait();
    }
    match report {
        Ok(mut report) => {
            stubs_named(l, &lang, &mut report);
            if cli.json {
                println!("{report}");
            } else {
                eprintln!();
                print!("{}", conform::render(&report));
            }
            if report["ok"] == true {
                OK
            } else {
                FAILED
            }
        }
        Err(message) => fail(cli, &message),
    }
}

/// A case that answered 500 having called a native function that is still a
/// stub in this language failed because of the stub: say so beside it.
fn stubs_named(l: &Loaded, lang: &str, report: &mut Value) {
    let stubs: Vec<&str> = l.app.services.iter().map(|n| n.name.as_str()).filter(|name| l.project.body_state(name, lang) == BodyState::Stub).collect();
    let Some(cases) = report["cases"].as_array_mut() else { return };
    for case in cases.iter_mut().filter(|c| c["ok"] != true) {
        let errored = case["problems"].as_array().is_some_and(|p| p.iter().filter_map(Value::as_str).any(|p| p.starts_with("it answered 500 ")));
        let named: Vec<String> = case["pretended"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|f| stubs.contains(f)).map(String::from).collect();
        if !errored || named.is_empty() {
            continue;
        }
        if let Some(problems) = case["problems"].as_array_mut() {
            for name in &named {
                problems.push(json!(format!(
                    "{name} is still a stub in {lang}, and a stub fails when it is called: write it in {}, then run `highlevel apply --lang {lang}`",
                    Project::body_path(name, lang)
                )));
            }
        }
        case["stubs"] = json!(named);
    }
}

/// The secrets the steps read, each as a dry run stands it in (`<NAME>`), so
/// that a case that reads one answers as its dry run did; the app's name and
/// address as the host sets them, where the steps read them as secrets too.
fn stood_in_secrets(app: &AppManifest) -> Vec<(String, String)> {
    let host = conform::host_secrets(app);
    app.secrets()
        .into_iter()
        .map(|name| match host.get(&name).and_then(|value| value.as_str()) {
            Some(value) => (name, value.to_string()),
            None => (name.clone(), format!("<{name}>")),
        })
        .collect()
}

/// PHP's conformance host, on a free port of this machine, its errors kept
/// beside its databases.
fn serve_php(l: &Loaded) -> Result<(String, std::process::Child), String> {
    let root = &l.project.root;
    if !root.join("tests/Highlevel/host.php").is_file() {
        return Err("tests/Highlevel/host.php is missing: run `highlevel apply` first".into());
    }
    let port = std::net::TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).map_err(|e| e.to_string())?.port();
    let address = format!("127.0.0.1:{port}");
    let dir = root.join("storage/framework/testing/highlevel");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let log = std::fs::File::create(dir.join("server.log")).map_err(|e| e.to_string())?;
    let named: Vec<&str> = l.app.named_connections().into_iter().map(|(name, _)| name).collect();
    let child = Command::new("php")
        // The server is one process: compiled code is kept between requests.
        .args(["-d", "opcache.enable_cli=1", "-S", &address, "-t", "public", "tests/Highlevel/host.php"])
        .current_dir(root)
        .envs([
            ("APP_ENV", "testing"),
            ("APP_DEBUG", "false"),
            // The app an email is from, as the dry run names it.
            ("APP_NAME", "Laravel"),
            ("APP_URL", "http://localhost"),
            ("QUEUE_CONNECTION", "sync"),
            ("MAIL_MAILER", "array"),
            ("CACHE_STORE", "array"),
            ("SESSION_DRIVER", "array"),
            ("SCOUT_DRIVER", "collection"),
            ("BROADCAST_CONNECTION", "null"),
            // As Laravel's own tests hash: what a hash costs is not held.
            ("BCRYPT_ROUNDS", "4"),
        ])
        .env("HIGHLEVEL_CONNECTIONS", named.join(","))
        .envs(stood_in_secrets(&l.app))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(log)
        .spawn()
        .map_err(|e| format!("php could not be started: {e}"))?;
    Ok((address, child))
}

/// Go's conformance host: a `go test` that serves the app on a free port of
/// this machine, its errors kept beside its databases.
fn serve_go(l: &Loaded) -> Result<(String, std::process::Child), String> {
    let root = &l.project.root;
    if !root.join("tests/highlevel/host_test.go").is_file() {
        return Err("tests/highlevel/host_test.go is missing: run `highlevel apply --lang go` first".into());
    }
    let port = std::net::TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).map_err(|e| e.to_string())?.port();
    let dir = root.join("storage/framework/testing/highlevel");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dir = dir.canonicalize().map_err(|e| e.to_string())?;
    let log = std::fs::File::create(dir.join("go-test.log")).map_err(|e| e.to_string())?;
    let named: Vec<&str> = l.app.named_connections().into_iter().map(|(name, _)| name).collect();
    let mut command = Command::new("go");
    // A group of its own, so that stopping it stops the test binary it starts too.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let child = command
        .args(["test", "-tags", "conformance", "-run", "^TestServe$", "-timeout", "0", "-count", "1", "./tests/highlevel"])
        .current_dir(root)
        .env("PORT", port.to_string())
        .env("HIGHLEVEL_DIR", &dir)
        .env("HIGHLEVEL_CONNECTIONS", named.join(","))
        .envs(stood_in_secrets(&l.app))
        .stdin(std::process::Stdio::null())
        .stdout(log.try_clone().map_err(|e| e.to_string())?)
        .stderr(log)
        .spawn()
        .map_err(|e| format!("go could not be started: {e}"))?;
    Ok((format!("127.0.0.1:{port}"), child))
}

/// Rust's conformance host: the app's `highlevel` test, built first, then
/// serving the app on a free port of this machine, the build and its errors
/// kept beside its databases. `say` tells the person waiting what the wait is.
fn serve_rust(l: &Loaded, say: bool) -> Result<(String, std::process::Child), String> {
    let root = &l.project.root;
    if !root.join("tests/highlevel/main.rs").is_file() {
        return Err("tests/highlevel/main.rs is missing: run `highlevel apply --lang rust` first".into());
    }
    if say {
        eprintln!("Building the app's conformance host (cargo test --no-run --test highlevel); a first build takes minutes.");
    }
    let dir = root.join("storage/framework/testing/highlevel");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dir = dir.canonicalize().map_err(|e| e.to_string())?;
    let log_path = dir.join("rust-test.log");
    let log = std::fs::File::create(&log_path).map_err(|e| e.to_string())?;
    // Cargo says what it built on stdout and how the build went, warnings and errors, in the log.
    let built = Command::new("cargo")
        .args(["test", "--no-run", "--test", "highlevel", "--message-format=json-render-diagnostics"])
        .current_dir(root)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(log.try_clone().map_err(|e| e.to_string())?)
        .output()
        .map_err(|e| format!("cargo could not be started: {e}"))?;
    if !built.status.success() {
        return Err(format!("the Rust host did not build (the whole build is in {}):\n{}", log_path.display(), log_tail(&log_path, 30)));
    }
    let Some(host) = conform::built_test(&String::from_utf8_lossy(&built.stdout), "highlevel") else {
        return Err(format!("cargo built no `highlevel` test (the build is in {})", log_path.display()));
    };
    let port = std::net::TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).map_err(|e| e.to_string())?.port();
    let named: Vec<&str> = l.app.named_connections().into_iter().map(|(name, _)| name).collect();
    // The test binary itself, as `cargo test --test highlevel -- --ignored --exact serve` runs it,
    // in a group of its own, so that stopping it stops all of it.
    let mut command = Command::new(host);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let child = command
        .args(["--ignored", "--exact", "serve", "--nocapture"])
        .current_dir(root)
        .env("PORT", port.to_string())
        .env("HIGHLEVEL_DIR", &dir)
        .env("HIGHLEVEL_CONNECTIONS", named.join(","))
        // Where the app tells the jobs it starts and the events it announces, as the host reads them.
        .env("HIGHLEVEL_TOLD", dir.join("told.jsonl"))
        .envs(stood_in_secrets(&l.app))
        .stdin(std::process::Stdio::null())
        .stdout(log.try_clone().map_err(|e| e.to_string())?)
        .stderr(log)
        .spawn()
        .map_err(|e| format!("the Rust host could not be started: {e}"))?;
    Ok((format!("127.0.0.1:{port}"), child))
}

/// The last lines of a log, as a host left it.
fn log_tail(path: &Path, lines: usize) -> String {
    conform::tail(&std::fs::read_to_string(path).unwrap_or_default(), lines)
}

/// `highlevel fn test`: play the tests of the actions.
fn fn_test(cli: &Cli, l: &Loaded, name: Option<&str>) -> u8 {
    if let Err(code) = valid(cli, l) {
        return code;
    }
    match dry::test(&l.app, name) {
        Ok(result) => {
            if cli.json {
                println!("{result}");
            } else {
                print!("{}", dry::render_tests(&result));
            }
            if result["ok"] == true {
                OK
            } else {
                FAILED
            }
        }
        Err(message) => fail(cli, &message),
    }
}

/// `highlevel fn call`: one function, with arguments, in a dry run.
fn fn_call(cli: &Cli, l: &Loaded, name: &str, args: &[String], who: Option<&str>, json_args: [Option<&str>; 3], now: Option<&str>) -> u8 {
    if let Err(code) = valid(cli, l) {
        return code;
    }
    let args: Vec<serde_json::Value> = args.iter().map(|text| serde_json::from_str(text).unwrap_or_else(|_| json!(text))).collect();
    match scenario_of(Vec::new(), who, json_args, now).and_then(|scenario| dry::call(&l.app, name, &args, &scenario)) {
        Ok(result) => {
            if cli.json {
                println!("{result}");
            } else {
                print!("{}", dry::render_call(&result));
            }
            OK
        }
        Err(message) => fail(cli, &message),
    }
}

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
        println!("The app defines no API endpoints. Add some with `highlevel add resource <Model>`.");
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

/// The OpenAPI document is the output itself, so it can be piped to a file or a tool.
/// A Postman collection is made from it, so the two always say the same.
fn openapi(cli: &Cli, l: &Loaded, version: Option<&str>, postman: bool) -> u8 {
    if let Err(code) = valid(cli, l) {
        return code;
    }
    let apis = &l.app.apis;
    let api = match version {
        Some(version) => apis.iter().find(|a| a.version == version),
        None if apis.len() == 1 => apis.first(),
        None => apis.iter().find(|a| a.version == "v1"),
    };
    let Some(api) = api else {
        let known: Vec<&str> = apis.iter().map(|a| a.version.as_str()).collect();
        return fail(cli, &match (version, known.is_empty()) {
            (_, true) => "The app declares no API version. Add one with `highlevel add api v1`.".to_string(),
            (Some(version), _) => format!("There is no API version `{version}`. Versions: {}.", known.join(", ")),
            (None, _) => format!("Say which version with `--api`: {}.", known.join(", ")),
        });
    };
    let document = gen::openapi::document(&l.app, api);
    let printed = if postman { gen::postman::collection(&document) } else { document };
    match serde_json::to_string_pretty(&printed) {
        Ok(text) => {
            println!("{text}");
            OK
        }
        Err(e) => fail(cli, &e.to_string()),
    }
}

/// What a registry holds, and where each entry's code was written.
/// Files out of Highlevel's hands, by name or by the entry they come from;
/// or, with `--all`, every one of them, and Highlevel's state with them.
fn eject(cli: &Cli, l: &Loaded, targets: &[String], all: bool, yes: bool, base: bool) -> u8 {
    let manifest = match l.project.manifest() {
        Ok(m) => m,
        Err(e) => return fail(cli, &e),
    };
    if all {
        if !targets.is_empty() {
            return fail(cli, "--all ejects every file: name no files with it");
        }
        let count = manifest.files.keys().chain(manifest.ejected.keys()).filter(|p| !p.starts_with(project::STATE)).count();
        if !yes {
            let what = format!(
                "This takes all {count} files Highlevel wrote out of its hands: none says it is generated any more, and highlevel/state, which records what was written, goes. The code stays as it is and keeps working. The entries in highlevel/ stay, and so do the bodies in highlevel/native, which the code loads. Pass --yes to go ahead."
            );
            if cli.json {
                println!("{}", json!({ "ok": false, "error": "needs --yes", "files": count, "message": what }));
            } else {
                eprintln!("{what}\nNothing was changed.");
            }
            return FAILED;
        }
        return match l.project.leave() {
            Ok(changed) => {
                if cli.json {
                    println!("{}", json!({ "ok": true, "left": true, "files": count, "headers_removed": changed }));
                } else {
                    println!("Highlevel has let go of this app: {count} files are now plain code, and highlevel/state is gone.");
                    println!("The entries in highlevel/ are left as they were; highlevel/native holds the native functions' bodies, which the code loads.");
                }
                OK
            }
            Err(e) => fail(cli, &e),
        };
    }
    if targets.is_empty() {
        return fail(cli, "name a file, or an entry such as `models/Order`; or pass --all to leave Highlevel altogether");
    }
    // Each generated base under a class of yours, and that class.
    let bases: std::collections::BTreeMap<String, String> = manifest
        .files
        .iter()
        .filter(|(_, m)| m.owned)
        .filter_map(|(own, _)| project::base_of(own).filter(|b| manifest.files.contains_key(b)).map(|b| (b, own.clone())))
        .collect();
    let mut paths: Vec<String> = Vec::new();
    // Files of yours already: Highlevel wrote them once and leaves them be.
    let mut yours: Vec<String> = Vec::new();
    for target in targets {
        let target = target.trim_start_matches("./");
        let found: Vec<String> = if manifest.files.contains_key(target) {
            vec![target.to_string()]
        } else {
            manifest.files.iter().filter(|(_, m)| m.from.as_deref() == Some(target)).map(|(p, _)| p.clone()).collect()
        };
        if found.is_empty() {
            let why = if manifest.ejected.contains_key(target) {
                format!("{target} is ejected already")
            } else {
                let near: std::collections::BTreeSet<&str> = manifest
                    .files
                    .iter()
                    .flat_map(|(p, m)| [Some(p.as_str()), m.from.as_deref()])
                    .flatten()
                    .filter(|x| x.to_lowercase().contains(&target.to_lowercase()))
                    .take(6)
                    .collect();
                let hint = if near.is_empty() { String::new() } else { format!(": {}", near.into_iter().collect::<Vec<_>>().join(", ")) };
                format!("`{target}` is neither a file Highlevel writes nor an entry it writes files from{hint}")
            };
            return fail(cli, &why);
        }
        for path in found {
            if path.starts_with(project::STATE) {
                return fail(cli, &format!("{path} is Highlevel's own record of the app, not code"));
            }
            if manifest.files.get(&path).is_some_and(|m| m.frozen) {
                return fail(
                    cli,
                    &format!("{path} is a migration, written once and run against a database already. Change the schema in the entries: the next batch's migration does it"),
                );
            }
            if manifest.files.get(&path).is_some_and(|m| m.owned) {
                if !yours.contains(&path) {
                    yours.push(path);
                }
            } else if !paths.contains(&path) {
                paths.push(path);
            }
        }
    }
    let mine = |path: &String| format!("{path} is yours already: Highlevel wrote it once and never writes it again, so your code goes there as it is.");
    // A base keeps the class of yours over it in step with the entries:
    // taken out of Highlevel's hands, it stops following them.
    let held: Vec<(&String, &String)> = paths.iter().filter_map(|p| bases.get(p).map(|own| (p, own))).collect();
    if !held.is_empty() && !base {
        let rest: Vec<&String> = paths.iter().filter(|p| !bases.contains_key(*p)).collect();
        let mut lines: Vec<String> = Vec::new();
        for (b, own) in &held {
            lines.push(mine(own));
            lines.push(format!(
                "{b} is the generated base it extends, which keeps it in step with the entries. Ejected, it would stop following them: a field renamed or removed later would leave it reaching for a column that is gone."
            ));
        }
        let mut way = "Pass --base to eject the base all the same.".to_string();
        if !rest.is_empty() {
            way.push_str(&format!(" To eject only the other files, name them: highlevel eject {}.", rest.iter().map(|p| p.as_str()).collect::<Vec<_>>().join(" ")));
        }
        if cli.json {
            println!(
                "{}",
                json!({
                    "ok": false,
                    "error": "a generated base under a class of yours is ejected only with --base",
                    "yours": held.iter().map(|(_, own)| own).collect::<Vec<_>>(),
                    "bases": held.iter().map(|(b, _)| b).collect::<Vec<_>>(),
                    "others": rest,
                    "message": format!("{} {way}", lines.join(" ")),
                })
            );
        } else {
            eprintln!("error: {}", lines.join("\n"));
            eprintln!("{way}\nNothing was changed.");
        }
        return FAILED;
    }
    if let Err(e) = if paths.is_empty() { Ok(()) } else { l.project.eject(&paths) } {
        return fail(cli, &e);
    }
    if cli.json {
        println!("{}", json!({ "ok": true, "ejected": paths, "yours": yours }));
    } else {
        for path in &yours {
            println!("{}", mine(path));
        }
        for path in &paths {
            println!("Ejected {path}");
        }
        if paths.is_empty() {
            println!("Nothing to eject.");
        } else {
            println!("Highlevel no longer writes {}. When what it would write changes, `highlevel plan` says so.", if paths.len() == 1 { "it" } else { "them" });
        }
    }
    OK
}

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
            .filter(|(_, m)| {
                let from = m.from.as_deref();
                // A route's files are those of its API version: `routes/v1`
                // holds every route under /api/v1/, `routes/v1/auth` those under /api/v1/auth/.
                let of_route = kind == "routes"
                    && from.and_then(|f| f.strip_prefix("routes/")).is_some_and(|under| {
                        name.split(' ').nth(1).is_some_and(|path| path.starts_with(&format!("/api/{under}/")))
                    });
                from == Some(exact.as_str()) || from == Some(whole.as_str()) || of_route
            })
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

/// What names an entry inside its registry.
fn entry_key(entry: &serde_json::Value) -> String {
    let text = |key: &str| entry[key].as_str().unwrap_or_default();
    match (text("name"), text("method"), text("when")) {
        ("", "", "") => entry.to_string(),
        ("", "", when) => format!("{when} -> {}", text("job")),
        ("", method, _) => format!("{method} {}", text("path")),
        (name, _, _) => name.to_string(),
    }
}

/// How the entries differ from the app as last applied, entry by entry.
fn diff_cmd(cli: &Cli, l: &Loaded) -> u8 {
    if let Err(code) = valid(cli, l) {
        return code;
    }
    let applied = match l.project.app() {
        Ok(app) => app,
        Err(e) => return fail(cli, &e),
    };
    let first = l.project.read(&format!("{DIR}/state/app.json")).is_none();
    let changes = entry_changes(&applied, &l.app, first);
    if cli.json {
        println!("{}", json!({ "ok": true, "changes": changes }));
        return OK;
    }
    if changes.is_empty() {
        println!("The entries match the app as last applied.");
        return OK;
    }
    println!("{}", if first { "Nothing has been applied yet. To be generated:" } else { "Since the last apply:" });
    for c in &changes {
        println!("  {}", entry_change(c));
    }
    println!("\nRun `highlevel plan` to see the files, schema and API changes this makes.");
    OK
}

/// How the entries, as the app `now` comes to, differ from the app as last
/// applied (`was`), entry by entry: each a change (`added`, `changed`,
/// `removed`), the registry, the entry's name, and which of its keys
/// changed. The app's own settings are compared only once it was applied.
fn entry_changes(applied: &AppManifest, now_app: &AppManifest, first: bool) -> Vec<Value> {
    let was = serde_json::to_value(applied).unwrap_or_default();
    let now = serde_json::to_value(now_app).unwrap_or_default();
    let mut changes: Vec<serde_json::Value> = Vec::new();
    for key in ["name", "targets", "timezone", "connections", "primitives", "apis", "ui"] {
        if !first && was[key] != now[key] {
            changes.push(json!({ "change": "changed", "registry": "app", "name": key }));
        }
    }
    for registry in app::REGISTRIES.iter().copied().chain(["pages"]) {
        let rows = |v: &serde_json::Value| -> Vec<(String, serde_json::Value)> {
            v[registry].as_array().into_iter().flatten().map(|e| (entry_key(e), e.clone())).collect()
        };
        let (old, new) = (rows(&was), rows(&now));
        for (name, entry) in &new {
            match old.iter().find(|(n, _)| n == name) {
                None => changes.push(json!({ "change": "added", "registry": registry, "name": name })),
                Some((_, before)) if before != entry => {
                    // Say which parts of the entry are different.
                    let keys: Vec<&String> = entry
                        .as_object()
                        .into_iter()
                        .flat_map(|m| m.keys())
                        .chain(before.as_object().into_iter().flat_map(|m| m.keys()))
                        .filter(|k| before.get(k.as_str()) != entry.get(k.as_str()))
                        .collect::<std::collections::BTreeSet<_>>()
                        .into_iter()
                        .collect();
                    changes.push(json!({ "change": "changed", "registry": registry, "name": name, "keys": keys }));
                }
                Some(_) => {}
            }
        }
        for (name, _) in &old {
            if !new.iter().any(|(n, _)| n == name) {
                changes.push(json!({ "change": "removed", "registry": registry, "name": name }));
            }
        }
    }
    // The glossary by term, and each model's form by model.
    for (registry, before, after) in [
        ("glossary", was["glossary"].as_object(), now["glossary"].as_object()),
        ("forms", was["forms"].as_object(), now["forms"].as_object()),
    ] {
        let (before, after) = (before.cloned().unwrap_or_default(), after.cloned().unwrap_or_default());
        for (name, entry) in &after {
            match before.get(name) {
                None => changes.push(json!({ "change": "added", "registry": registry, "name": name })),
                Some(old) if old != entry => changes.push(json!({ "change": "changed", "registry": registry, "name": name })),
                Some(_) => {}
            }
        }
        for name in before.keys().filter(|name| !after.contains_key(*name)) {
            changes.push(json!({ "change": "removed", "registry": registry, "name": name }));
        }
    }
    changes
}

/// One change to the entries, as `diff` lists it: `~ models/Order  (fields)`.
fn entry_change(c: &Value) -> String {
    let mark = match c["change"].as_str() {
        Some("added") => '+',
        Some("removed") => '-',
        _ => '~',
    };
    let keys: Vec<&str> = c["keys"].as_array().into_iter().flatten().filter_map(|k| k.as_str()).collect();
    let detail = if keys.is_empty() { String::new() } else { format!("  ({})", keys.join(", ")) };
    format!("{mark} {}/{}{detail}", c["registry"].as_str().unwrap_or_default(), c["name"].as_str().unwrap_or_default())
}

/// The class of yours over a generated base, when the file is one.
fn yours_over<'a>(plan: &'a Plan, path: &str) -> Option<&'a str> {
    plan.files.iter().find(|f| f.owned && project::base_of(&f.path).as_deref() == Some(path)).map(|f| f.path.as_str())
}

/// The same from what the last apply wrote, for when there is no plan.
fn yours_over_written(manifest: &project::Manifest, path: &str) -> Option<String> {
    manifest.files.iter().find(|(own, m)| m.owned && project::base_of(own).as_deref() == Some(path)).map(|(own, _)| own.clone())
}

/// How a file Highlevel writes differs from what it last wrote there: a
/// hand edit, alone. With `next`, from what the next apply would write,
/// changes to the entries included; an ejected file, which Highlevel no
/// longer writes, is always compared with that. `-` lines are Highlevel's,
/// `+` lines the file's as it is.
fn diff_file(cli: &Cli, l: &Loaded, file: &str, next: bool, target: &Target) -> u8 {
    let plan = match make_plan(cli, l, target, false) {
        Ok(plan) => plan,
        Err(code) => return code,
    };
    let path = file.trim_start_matches("./");
    let Some(planned) = plan.files.iter().find(|f| f.path == path) else {
        let name = path.rsplit('/').next().unwrap_or(path).to_lowercase();
        let near: Vec<&str> = plan.files.iter().map(|f| f.path.as_str()).filter(|p| p.to_lowercase().contains(&name)).take(6).collect();
        let hint = if near.is_empty() { String::new() } else { format!(": {}", near.join(", ")) };
        return fail(cli, &format!("`{path}` is not a file Highlevel writes in {}{hint}", plan.lang));
    };
    let Some(on_disk) = l.project.read(path) else {
        return fail(cli, &format!("{path} is not there yet: `highlevel apply` writes it"));
    };
    let manifest = l.project.manifest().unwrap_or_default();
    // What Highlevel last wrote, rebuilt from the state, unless asked for
    // the next apply or it cannot be rebuilt. Which one is said plainly.
    let last = if next || planned.ejected || manifest.lang != plan.lang { None } else { l.project.last_written(path) };
    // A file of yours is never written again, so only Highlevel's own can be behind the entries.
    let pending = !planned.owned && planned.content.as_deref().is_some_and(|now| last.as_deref().is_some_and(|last| last != now));
    let (against, theirs, generated, why) = match (&last, planned.content.as_deref()) {
        (Some(last), _) if planned.owned => ("last", "as Highlevel wrote it first; it is yours", last.as_str(), None),
        (Some(last), _) => ("last", "as Highlevel last wrote it", last.as_str(), None),
        (None, Some(now)) => {
            let why = if next || planned.ejected {
                None
            } else if !manifest.files.contains_key(path) {
                Some(format!("Highlevel has not written {path} yet"))
            } else if manifest.lang != plan.lang {
                Some(format!("Highlevel last wrote {path} for {}, not {}", manifest.lang, plan.lang))
            } else if manifest.tool_version != project::VERSION {
                Some(format!("Highlevel {} last wrote {path}, and this is {}: what it wrote then cannot be rebuilt", manifest.tool_version, project::VERSION))
            } else {
                Some(format!("what Highlevel last wrote to {path} cannot be rebuilt from its state"))
            };
            let theirs = if planned.ejected {
                "as Highlevel would write it now; it is ejected, so Highlevel leaves it as it is"
            } else {
                "as Highlevel would write it now, with changes to the entries not yet applied"
            };
            ("next", theirs, now, why)
        }
        (None, None) => {
            return fail(cli, &format!("Highlevel no longer writes {path}: {}", planned.note.as_deref().unwrap_or("the app does not call for it")));
        }
    };
    let hunks = textdiff::unified(generated, &on_disk, 3);
    let escaped = planned.action == Action::Conflict && manifest.files.contains_key(path);
    let more = pending.then(|| format!("Changes to the entries not yet applied change {path} too: `highlevel diff {path} --next` compares it with what Highlevel would write now."));
    if cli.json {
        println!(
            "{}",
            json!({ "ok": true, "path": path, "against": against, "compared_with": theirs, "same": hunks.is_empty(), "escaped": escaped, "ejected": planned.ejected, "diff": hunks, "pending": pending, "note": why })
        );
        return OK;
    }
    if let Some(why) = &why {
        println!("Note: {why}, so this compares it with what Highlevel would write now.");
    }
    if hunks.is_empty() {
        println!("{path} is {}.", theirs.split(';').next().unwrap_or(theirs).trim_end_matches(", with changes to the entries not yet applied"));
        if let Some(more) = &more {
            println!("{more}");
        }
        return OK;
    }
    println!("--- {path}   ({theirs})");
    println!("+++ {path}   (as it is)");
    for line in &hunks {
        println!("{line}");
    }
    if let Some(more) = &more {
        println!("\n{more}");
    }
    if escaped {
        // The change is shown above: what is left is the ways on.
        let ways = ways_on(&[path], |p| yours_over(&plan, p).map(String::from));
        println!("\n`apply` stops at this file until {}", ways.split_once(" Then ").map_or(ways.as_str(), |(_, rest)| rest));
    }
    OK
}

/// What to do about generated files edited by hand, which `apply` will
/// not overwrite: the three ways on, and where to see each change. `yours`
/// names the class of yours over a file that is a generated base. `apply`,
/// `diff` and `status` all say it so.
fn ways_on(paths: &[&str], yours: impl Fn(&str) -> Option<String>) -> String {
    let file = if paths.len() == 1 { paths[0].to_string() } else { "<file>".to_string() };
    let mut keep = String::from("into the entries or a native function");
    let owners: Vec<String> = paths.iter().filter_map(|p| yours(p).map(|own| format!("{own}, the class of yours over {p}"))).collect();
    if !owners.is_empty() {
        keep = format!("into {}; or {keep}", owners.join("; "));
    }
    // A base under a class of yours is ejected only when asked for by name,
    // so the command that does it is given whole.
    let eject = match (owners.len(), paths.len()) {
        (0, _) => format!("`highlevel eject {file}`"),
        (_, 1) => format!("`highlevel eject {file} --base` (a generated base, which then no longer follows the entries)"),
        _ => format!("`highlevel eject {file}`, or `highlevel eject {file} --base` for a generated base, which then no longer follows the entries"),
    };
    let see = if paths.len() == 1 {
        format!("`highlevel diff {file}` shows the change by hand.")
    } else {
        "`highlevel diff <file>` shows each change by hand.".to_string()
    };
    format!(
        "{see} Then one of:\n  - move the change where Highlevel does not write, {keep}, and apply again;\n  - eject the file, to keep it as it is and write it yourself from now on: {eject};\n  - overwrite the change with what Highlevel writes: `highlevel apply --force`."
    )
}

/// A refusal of `apply` as said under `upgrade --apply`, whose own command
/// takes the same flags: `highlevel upgrade --apply --force`.
fn in_terms_of(upgrade: Option<&Upgrade>, refusal: String) -> String {
    match upgrade {
        Some(_) => refusal.replace("`highlevel apply --", "`highlevel upgrade --apply --"),
        None => refusal,
    }
}

/// Why `apply` stops: each problem with what is in the way, one to a line,
/// and the ways on, as lines.
fn refusal(plan: &Plan, losing: &[String], broken: &[&str]) -> String {
    let mut out = String::new();
    let mut say = |line: String| {
        out.push_str(&line);
        out.push('\n');
    };
    let conflicts: Vec<&project::FilePlan> = plan.files.iter().filter(|f| f.action == Action::Conflict).collect();
    if !conflicts.is_empty() {
        let n = conflicts.len();
        say(format!("error: {} changed by hand {} in the way (marked `!`):", count(n, "file", "files"), if n == 1 { "stands" } else { "stand" }));
        for f in &conflicts {
            say(format!("  ! {}   ({})", f.path, f.note.as_deref().unwrap_or_default()));
        }
        // A generated file edited by hand: the three ways on.
        let edited: Vec<&str> =
            conflicts.iter().filter(|f| f.content.is_some() && f.note.as_deref().is_some_and(|n| n.starts_with("escaped: edited by hand"))).map(|f| f.path.as_str()).collect();
        if !edited.is_empty() {
            say(ways_on(&edited, |p| yours_over(plan, p).map(String::from)));
        }
        if conflicts.iter().any(|f| f.note.as_deref().is_some_and(|n| n.starts_with("already exists"))) {
            say("A file Highlevel did not write: move or rename it if it is yours, or overwrite it with what Highlevel writes: `highlevel apply --force`.".to_string());
        }
    }
    if !losing.is_empty() {
        say("error: this would lose data:".to_string());
        for c in losing {
            say(format!("  {c}"));
        }
        say(consent("--allow-destructive", "Drop the tables and columns listed, and the data in them"));
    }
    if !broken.is_empty() {
        say("error: this would break clients of the API as it was last applied:".to_string());
        for c in broken {
            say(format!("  {c}"));
        }
        say(consent("--allow-breaking", "Change the API in ways that break existing clients"));
    }
    say("Nothing was changed.".to_string());
    out
}

/// How to give a consent `apply` asks for: the flag, or, under `dev`,
/// which a flag cannot reach, the console's Review or another terminal.
fn consent(flag: &str, tick: &str) -> String {
    let Ok(console) = std::env::var(dev::CONSOLE) else {
        return format!("Pass {flag} to go ahead.");
    };
    let migrates = std::env::var_os(dev::MIGRATES).is_some();
    let by_hand = if migrates { format!("`highlevel apply {flag}`, then `php artisan migrate`,") } else { format!("`highlevel apply {flag}`") };
    let review = if console.is_empty() {
        String::new()
    } else {
        let then = if migrates { ", which migrates the database too" } else { "" };
        format!("in the console's Review ({console}), tick \"{tick}\" and press Apply{then}; or ")
    };
    // `dev` takes only this consent as a flag of its own; it gives the others.
    let restart = if flag == "--allow-destructive" { format!(" Or restart dev with {flag} to allow it as you go.") } else { String::new() };
    format!("`highlevel dev` asks first. To go ahead, {review}run {by_hand} in another terminal.{restart}")
}

/// Rewrite every source file the way `add` writes them.
fn format_cmd(cli: &Cli, l: &Loaded) -> u8 {
    let mut changed = Vec::new();
    for (path, text) in &l.files {
        // A file that is not JSON is left for `check` to report.
        let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else { continue };
        let formatted = source::pretty(&value);
        if &formatted != text {
            if let Err(e) = l.project.write(path, &formatted) {
                return fail(cli, &e);
            }
            changed.push(path.as_str());
        }
    }
    if cli.json {
        println!("{}", json!({ "ok": true, "formatted": changed }));
    } else if changed.is_empty() {
        println!("Every source file is already in the standard layout.");
    } else {
        for path in &changed {
            println!("  {path}");
        }
        println!("Formatted {}.", count(changed.len(), "file", "files"));
    }
    OK
}

/// What a step can call: the standard functions, the app's native ones and its actions.
/// The catalogue of modules, each with how it stands in the project when
/// there is one: there need not be, to see what can be added.
fn modules_cmd(cli: &Cli, name: Option<&str>) -> u8 {
    let loaded = load(cli.project.as_deref()).ok();
    let env = loaded.as_ref().and_then(|l| l.project.read(".env"));
    let list = modules::list(loaded.as_ref().map(|l| &l.source), loaded.as_ref().map(|l| &l.files), env.as_deref());
    match name {
        Some(name) => {
            let Some(one) = list["modules"].as_array().and_then(|all| all.iter().find(|m| m["name"] == name)) else {
                return fail(cli, &modules::no_such(name));
            };
            if cli.json {
                println!("{}", json!({ "ok": true, "module": one }));
            } else {
                print!("{}", modules::render_one(one));
            }
        }
        None if cli.json => println!("{list}"),
        None => print!("{}", modules::render(&list)),
    }
    OK
}

fn functions(cli: &Cli, l: &Loaded, prefix: Option<&str>) -> u8 {
    if let Err(code) = valid(cli, l) {
        return code;
    }
    let wanted = |name: &str| prefix.is_none_or(|p| name.starts_with(p));
    let standard: Vec<&stdlib::StdFn> = stdlib::FUNCTIONS.iter().filter(|f| wanted(f.name)).collect();
    let native: Vec<&app::ServiceInfo> = l.app.services.iter().filter(|s| wanted(&s.name)).collect();
    let actions: Vec<&app::ActionInfo> = l.app.actions.iter().filter(|a| wanted(&a.name)).collect();
    if cli.json {
        // One list, so a caller need not know where a function comes from to find it.
        let mut rows: Vec<serde_json::Value> = standard
            .iter()
            .map(|f| {
                let params: Vec<serde_json::Value> =
                    f.params.iter().map(|(name, ty)| json!({ "name": name, "type": ty })).collect();
                json!({ "name": f.name, "kind": "standard", "params": params, "returns": f.returns, "uses": f.uses, "about": f.about })
            })
            .collect();
        for s in &native {
            let params: Vec<serde_json::Value> =
                s.params.iter().map(|p| json!({ "name": p.name, "type": p.ty().text() })).collect();
            rows.push(json!({
                "name": s.name, "kind": "native", "params": params,
                "returns": s.returns.as_ref().map(|t| t.text()), "uses": s.uses, "about": l.app.term(&s.name),
            }));
        }
        for a in &actions {
            let params: Vec<serde_json::Value> =
                a.params.iter().map(|p| json!({ "name": p.name, "type": p.ty().text() })).collect();
            rows.push(json!({
                "name": a.name, "kind": "action", "params": params,
                "returns": a.returns.as_ref().map(|t| t.text()), "uses": null, "about": l.app.term(&a.name),
            }));
        }
        println!("{}", json!({ "ok": true, "functions": rows }));
        return OK;
    }
    let signature = |params: Vec<String>, returns: Option<String>| {
        format!("({}){}", params.join(", "), returns.map(|r| format!(" -> {r}")).unwrap_or_default())
    };
    let mut rows: Vec<(String, String, String)> = Vec::new();
    for f in &standard {
        let params = f.params.iter().map(|(n, t)| format!("{n}: {t}")).collect();
        let needs = f.uses.map(|u| format!(" (needs {u})")).unwrap_or_default();
        rows.push((f.name.to_string(), signature(params, f.returns.map(str::to_string)), format!("{}{needs}", f.about)));
    }
    for s in &native {
        let params = s.params.iter().map(|p| format!("{}: {}", p.name, p.ty().text())).collect();
        rows.push((s.name.clone(), signature(params, s.returns.as_ref().map(|t| t.text())), format!("{} (native)", l.app.term(&s.name).unwrap_or("Written in highlevel/native/"))));
    }
    for a in &actions {
        let params = a.params.iter().map(|p| format!("{}: {}", p.name, p.ty().text())).collect();
        rows.push((a.name.clone(), signature(params, a.returns.as_ref().map(|t| t.text())), format!("{} (action)", l.app.term(&a.name).unwrap_or("Steps in highlevel/"))));
    }
    if rows.is_empty() {
        println!("No function starts with `{}`.", prefix.unwrap_or_default());
        return OK;
    }
    let (w_name, w_sig) = (
        rows.iter().map(|r| r.0.len()).max().unwrap_or(0),
        rows.iter().map(|r| r.1.len()).max().unwrap_or(0),
    );
    for (name, sig, about) in &rows {
        println!("{name:<w_name$}  {sig:<w_sig$}  {about}");
    }
    println!("\nA step calls one by name: {{\"call\": \"str.upper\", \"args\": [\"$order.number\"], \"as\": \"code\"}}");
    OK
}

fn schedule_list(cli: &Cli, l: &Loaded) -> u8 {
    if let Err(code) = valid(cli, l) {
        return code;
    }
    let rows: Vec<serde_json::Value> =
        l.app.schedules.iter().map(|s| serde_json::to_value(s).unwrap_or_default()).collect();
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

/// Whether PHP can be started at all.
fn has_php() -> bool {
    setup::command("php").arg("--version").stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().is_ok()
}

const NO_APP: &str = "This folder is not a Laravel app (there is no `artisan` file), so there is nothing to run.";
const NO_PHP: &str = "php was not found. Install PHP, or add it to PATH.";

/// Why a command that runs the PHP app cannot run here: no app, or an app in Go or Rust.
fn no_php_app(root: &Path, command: &str, instead: &str) -> String {
    match doctor::detect(root) {
        Some(kit) if kit.lang != "php" => {
            format!("`highlevel {command}` runs a PHP app, and this is a {} app ({}). {instead}", kit.lang, kit.name)
        }
        _ => format!("{NO_APP} {}", doctor::make_app(root, "php")),
    }
}

fn schedule_run(cli: &Cli, l: &Loaded, name: &str, queue: bool) -> u8 {
    if let Err(code) = valid(cli, l) {
        return code;
    }
    let Some(job) = l.app.job(name) else {
        let known: Vec<&str> = l.app.jobs.iter().filter(|j| j.params.is_empty()).map(|j| j.name.as_str()).collect();
        let hint = if known.is_empty() { String::new() } else { format!(" Jobs that can be run: {}.", known.join(", ")) };
        return fail(cli, &format!("There is no job `{name}`.{hint}"));
    };
    if !job.params.is_empty() {
        let params: Vec<String> = job.params.iter().map(|p| format!("{}: {}", p.name, p.kind)).collect();
        return fail(
            cli,
            &format!("`{name}` takes parameters ({}). Only a job that takes none can be run this way, as on a schedule.", params.join(", ")),
        );
    }
    // What runs is the code, and the code is the app as last applied.
    let applied = l.project.app().ok();
    let Some(built) = applied.as_ref().and_then(|a| a.job(name)) else {
        return fail(cli, &format!("`{name}` has not been generated yet. Run `highlevel apply` first."));
    };
    if !l.project.root.join("artisan").exists() {
        let instead = format!("`highlevel try job {name}` plays it as a dry run.");
        return fail(cli, &no_php_app(&l.project.root, "schedule run", &instead));
    }
    let class = gen::php::job_class_name(built);
    let call = if queue { "dispatch" } else { "dispatchSync" };
    // Laravel's own handler would report a failure and still exit with 0.
    let script = format!(
        "require 'vendor/autoload.php'; $app = require 'bootstrap/app.php'; \
         $app->make(Illuminate\\Contracts\\Console\\Kernel::class)->bootstrap(); \
         try {{ \\{class}::{call}(); }} catch (\\Throwable $e) {{ fwrite(STDERR, get_class($e).': '.$e->getMessage().PHP_EOL); exit(1); }}"
    );
    let started = std::time::Instant::now();
    let mut command = setup::command("php");
    command.arg("-r").arg(&script).current_dir(&l.project.root);
    let (ok, output) = if cli.json {
        match command.output() {
            Ok(out) => {
                let mut text = String::from_utf8_lossy(&out.stdout).to_string();
                text.push_str(&String::from_utf8_lossy(&out.stderr));
                (out.status.success(), text.trim().to_string())
            }
            Err(_) => return fail(cli, NO_PHP),
        }
    } else {
        match command.status() {
            Ok(status) => (status.success(), String::new()),
            Err(_) => return fail(cli, NO_PHP),
        }
    };
    let ms = started.elapsed().as_millis() as u64;
    let ran = if queue { "queued" } else { "sync" };
    if cli.json {
        println!("{}", json!({ "ok": ok, "job": name, "ran": ran, "duration_ms": ms, "output": output }));
    } else if !ok {
        eprintln!("error: {name} failed; see above.");
    } else if queue {
        println!("{name} was handed to the queue. A worker runs it: `php artisan queue:work`, or `highlevel dev`.");
    } else {
        println!("{name} ran in {:.2}s.", ms as f64 / 1000.0);
    }
    if ok { OK } else { FAILED }
}

fn dev_cmd(cli: &Cli, l: &Loaded, args: &DevArgs) -> u8 {
    let root = &l.project.root;
    // The app made here: a PHP app's processes are Laravel's own; a Go or Rust app's, its kit's `npm run dev`.
    let lang = match doctor::detect(root) {
        Some(kit) => kit.lang.to_string(),
        None => {
            let lang = l.app.targets.first().map(|t| t.to_string()).unwrap_or_else(|| "php".into());
            let unfinished = create::unfinished(root).map(|u| format!(" Making it stopped part-way ({} of {} steps done); `highlevel new` carries on from `{}`.", u.done, u.total, u.next)).unwrap_or_default();
            let can_make = !unfinished.is_empty() || create::make_around(root, &lang).is_some();
            let why = format!("There is no app here to run yet.{unfinished} {}", if unfinished.is_empty() { doctor::make_app(root, &lang) } else { String::new() }).trim_end().to_string();
            if args.no_console || cli.json {
                return fail(cli, &why);
            }
            // The console alone, until there is an app: the entries, their dry runs, and the button that makes it.
            println!("{why}");
            println!("{}", if can_make { "Until then the console is served alone: its Make the app button makes the app, as `highlevel new` does." } else { "Until then the console is served alone, for the entries and their dry runs." });
            let opts = console::Options { host: "127.0.0.1".into(), port: args.console_port, open: args.open, app: None, migrate: false, allows: Vec::new(), workspace: false };
            let ask = !args.open && wizard::terminal();
            return match console::serve_asking(root, &opts, ask) {
                Ok(()) => OK,
                Err(e) => fail(cli, &e),
            };
        }
    };
    if lang == "php" && !has_php() {
        return fail(cli, NO_PHP);
    }
    if lang != "php" && (args.port != 8000 || args.host != "127.0.0.1") {
        println!("A {lang} app listens where APP_URL in its .env says; --host and --port are for PHP apps.");
    }
    let opts = dev::Options {
        lang,
        host: args.host.clone(),
        port: args.port,
        queue: !args.no_queue,
        schedule: !args.no_schedule,
        vite: !args.no_vite,
        migrate: !args.no_migrate,
        destructive: args.allow_destructive,
        console: (!args.no_console).then_some(args.console_port),
        open: args.open,
        verbose: args.verbose,
    };
    match dev::run(&l.project.root, &l.project.dir(), &opts) {
        Ok(()) => OK,
        Err(e) => fail(cli, &e),
    }
}

/// `dev` outside a project: the console of a work directory, where the
/// projects are listed and new ones made. Run in the home folder, the work
/// directory is ~/Highlevel rather than the home folder itself.
fn workspace_cmd(cli: &Cli, args: &DevArgs) -> u8 {
    let here = match &cli.project {
        Some(dir) if dir.is_dir() => dir.clone(),
        Some(dir) => return fail(cli, &format!("{} is not a folder.", dir.display())),
        None => match std::env::current_dir() {
            Ok(dir) => dir,
            Err(e) => return fail(cli, &e.to_string()),
        },
    };
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
    let at_home = home.as_ref().is_some_and(|h| h.canonicalize().ok() == here.canonicalize().ok());
    let root = if at_home { here.join("Highlevel") } else { here };
    if let Err(e) = std::fs::create_dir_all(&root) {
        return fail(cli, &format!("cannot make the work directory {}: {e}", root.display()));
    }
    let opts = console::Options { host: "127.0.0.1".into(), port: args.console_port, open: args.open, app: None, migrate: false, allows: Vec::new(), workspace: true };
    let ask = !args.open && !cli.json && wizard::terminal();
    match console::serve_asking(&root, &opts, ask) {
        Ok(()) => OK,
        Err(e) => fail(cli, &e),
    }
}

fn console_cmd(cli: &Cli, args: &ConsoleArgs) -> u8 {
    // The console also starts a project: a folder without one is where its wizard begins.
    let root = match Project::locate(cli.project.as_deref()) {
        Ok(project) => {
            if let Err(e) = project.state_version() {
                return fail(cli, &e);
            }
            project.root
        }
        Err(_) => match &cli.project {
            Some(dir) if dir.is_dir() => dir.clone(),
            Some(dir) => return fail(cli, &format!("{} is not a folder.", dir.display())),
            None => match std::env::current_dir() {
                Ok(dir) => dir,
                Err(e) => return fail(cli, &e.to_string()),
            },
        },
    };
    let opts = console::Options { host: args.host.clone(), port: args.port, open: args.open, app: None, migrate: false, allows: Vec::new(), workspace: false };
    match console::serve(&root, &opts) {
        Ok(()) => OK,
        Err(e) => fail(cli, &e),
    }
}

// ---------------------------------------------------------------- deploy

/// The folder a deploy is about: the project's, else where this was run.
fn deploy_root(cli: &Cli) -> PathBuf {
    Project::locate(cli.project.as_deref()).map(|p| p.root).unwrap_or_else(|_| cli.project.clone().unwrap_or_else(|| PathBuf::from(".")))
}

fn deploy_cmd(cli: &Cli, args: &DeployArgs) -> u8 {
    let root = deploy_root(cli);
    let app = console::is_app(&root);
    match &args.what {
        None => deploy_now(cli, &root, app),
        Some(DeployCmd::Status) => deploy_status(cli, &root, app),
        Some(DeployCmd::Logs { id }) => deploy_logs(cli, &root, id.as_deref()),
        Some(DeployCmd::Ship { name, region, database }) => deploy_ship(cli, &root, app, name.as_deref(), region.as_deref(), database.as_deref()),
    }
}

/// What Cloud holds of the app, or the words for why it cannot be had.
fn deploy_remote(root: &Path) -> Result<Value, String> {
    let remote = deploy::remote(root);
    if remote["ok"] != true {
        return Err(remote["message"].as_str().unwrap_or("Laravel Cloud could not be asked.").to_string());
    }
    if remote["signed_in"] == false {
        return Err("This computer is not signed in to Laravel Cloud. Run `cloud auth`, which signs in with the browser, or set LARAVEL_CLOUD_TOKEN to an API token.".to_string());
    }
    Ok(remote)
}

fn deploy_status(cli: &Cli, root: &Path, app: bool) -> u8 {
    let local = deploy::local(root, app);
    let remote = if local["blocked"].is_null() { Some(deploy::remote(root)) } else { None };
    if cli.json {
        let ok = remote.as_ref().is_none_or(|r| r["ok"] == true);
        println!("{}", json!({ "ok": ok, "target": "laravel-cloud", "local": local, "cloud": remote }));
        return if ok { OK } else { FAILED };
    }
    println!("Laravel Cloud");
    if let Some(why) = local["blocked"]["why"].as_str() {
        println!("  Not ready to deploy. {why}");
        return OK;
    }
    let Some(remote) = remote else { return OK };
    if remote["ok"] != true {
        return fail(cli, remote["message"].as_str().unwrap_or("Laravel Cloud could not be asked."));
    }
    if remote["signed_in"] == false {
        println!("  Not signed in. Run `cloud auth`, which signs in with the browser, or set LARAVEL_CLOUD_TOKEN to an API token.");
        return OK;
    }
    if remote["application"].is_null() {
        let repository = local["git"]["repository"].as_str().unwrap_or("this repository");
        println!("  Nothing deploys {repository} yet. `highlevel deploy ship` makes its application, with a database, and deploys it.");
        return OK;
    }
    let a = &remote["application"];
    let e = &remote["environment"];
    println!("  Application  {} ({}), from {}", a["name"].as_str().unwrap_or(""), a["region"].as_str().unwrap_or(""), a["repository"].as_str().unwrap_or(""));
    if !e.is_null() {
        println!("  Environment  {}, from `{}`", e["name"].as_str().unwrap_or(""), e["branch"].as_str().unwrap_or(""));
        if let Some(url) = e["url"].as_str() {
            println!("  Address      {url}");
        }
    }
    if let Some(dashboard) = remote["dashboard"].as_str() {
        println!("  Dashboard    {dashboard}");
    }
    if let Some(note) = local["left_behind"].as_str() {
        println!("  Left out     {note}");
    }
    let deployments = remote["deployments"].as_array().cloned().unwrap_or_default();
    if deployments.is_empty() {
        println!("  No deployments yet: `highlevel deploy` deploys it.");
        return OK;
    }
    println!();
    for d in deployments.iter().take(10) {
        let started = d["started"].as_str().map(|t| t.replace('T', " ").chars().take(16).collect::<String>()).unwrap_or_default();
        let took = d["seconds"].as_i64().map(|s| format!(" in {}", took_words(s))).unwrap_or_default();
        let commit = format!("{} {}", d["commit"].as_str().unwrap_or("-------"), d["message"].as_str().unwrap_or(""));
        println!("  {:<18} {:<46} {started}{took}{}", d["words"].as_str().unwrap_or(""), clip(&commit, 46), if d["live"] == true { "  live" } else { "" });
        println!("  {:<18} {}", "", d["id"].as_str().unwrap_or(""));
    }
    OK
}

fn clip(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_string();
    }
    text.chars().take(most - 1).collect::<String>() + "…"
}

fn took_words(seconds: i64) -> String {
    if seconds < 60 {
        format!("{seconds}s")
    } else {
        format!("{}m {}s", seconds / 60, seconds % 60)
    }
}

/// Run `cloud` with what it says as it goes put in words, a line at a time;
/// with `--json`, kept for the answer instead. Once Cloud names the
/// deployment, its record is begun and kept, and its build and deploy logs
/// are printed as they grow. Whether it ended well, its last word on
/// stdout, the lines, and the deployment's record.
fn deploy_follow(cli: &Cli, root: &Path, args: &[String], remote: &Value) -> Result<(bool, Value, Vec<String>, Option<Value>), String> {
    use std::io::BufRead;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    let git = deploy::git_state(root);
    let from = if std::env::var_os("HIGHLEVEL_MCP").is_some() { "agent" } else { "terminal" };
    let follow: Arc<Mutex<Option<deploy::Follow>>> = Arc::new(Mutex::new(None));
    let done = Arc::new(AtomicBool::new(false));
    let quiet = cli.json;
    // The logs, asked for every few seconds while the deploy runs.
    let poller = {
        let (follow, done) = (follow.clone(), done.clone());
        std::thread::spawn(move || {
            while !done.load(Ordering::Relaxed) {
                for _ in 0..30 {
                    if done.load(Ordering::Relaxed) {
                        return;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                let fresh = follow.lock().unwrap_or_else(|e| e.into_inner()).as_mut().map(|f| f.poll()).unwrap_or_default();
                if !quiet {
                    for line in fresh {
                        println!("    {line}");
                    }
                }
            }
        })
    };
    if !cli.json {
        println!("$ {}", deploy::shown(args));
    }
    let mut child = Command::new(deploy::program())
        .args(args)
        .current_dir(root)
        .env("PATH", setup::path())
        .env("NO_COLOR", "1")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("Laravel Cloud's CLI could not be started: {e}."))?;
    let stderr = child.stderr.take();
    let errors = std::thread::spawn(move || stderr.map(|s| std::io::BufReader::new(s).lines().map_while(Result::ok).collect::<Vec<_>>()).unwrap_or_default());
    let mut lines = Vec::new();
    let mut last = Value::Null;
    // How it ended is said once the last of its log is out.
    let mut ending: Option<String> = None;
    if let Some(out) = child.stdout.take() {
        for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
            let mut over = false;
            if let Ok(v) = serde_json::from_str::<Value>(line.trim()) {
                let mut following = follow.lock().unwrap_or_else(|e| e.into_inner());
                if let (None, Some(id)) = (following.as_ref(), v["deployment_id"].as_str().filter(|id| deploy::plain_word(id))) {
                    *following = Some(deploy::Follow::begun(root, id, from, remote, &git));
                }
                over = v["status"] == "failed" || v["status"] == "cancelled" || (v["url"].is_string() && v["duration"].is_string());
                // Ctrl-C stops the watching, not the deployment: where it is cancelled is said as it starts.
                if let (false, "initiated", Some(words)) = (cli.json, v["status"].as_str().unwrap_or(""), deploy::said(&line)) {
                    let dashboard = following.as_ref().and_then(|f| f.record["dashboard"].as_str()).map(|d| format!(": {d}")).unwrap_or_default();
                    println!("  {words}\n  It can be cancelled while it builds, on Laravel Cloud's dashboard{dashboard}.");
                    if let Some(f) = following.as_mut() {
                        f.event(&words);
                    }
                    lines.push(words);
                    last = v;
                    continue;
                }
                last = v;
            }
            if let Some(words) = deploy::said(&line) {
                if over {
                    ending = Some(words.clone());
                } else if !cli.json {
                    println!("  {words}");
                }
                if let Some(f) = follow.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                    f.event(&words);
                }
                lines.push(words);
            }
        }
    }
    let ok = child.wait().map(|s| s.success()).unwrap_or(false);
    done.store(true, Ordering::Relaxed);
    let _ = poller.join();
    let mut follow = follow.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(f) = follow.as_mut() {
        for line in f.finish() {
            if !cli.json {
                println!("    {line}");
            }
        }
    }
    if let (Some(words), false) = (&ending, cli.json) {
        println!("  {words}");
    }
    for line in errors.join().unwrap_or_default() {
        if let Some(words) = deploy::said(&line) {
            // What the record holds already, as why it failed, is not said twice.
            let fresh = match follow.as_mut() {
                Some(f) => {
                    let said = |f: &deploy::Follow| f.record["events"].as_array().map_or(0, Vec::len);
                    let before = said(f);
                    f.event(&words);
                    said(f) > before
                }
                None => true,
            };
            if fresh && !cli.json {
                eprintln!("  {words}");
            }
            lines.push(words);
        }
    }
    let record = follow.map(|f| {
        if !cli.json {
            println!("The deployment's record and logs are kept in {}/{}.json.", deploy::RECORDS, f.id());
        }
        f.record
    });
    Ok((ok, last, lines, record))
}

fn deploy_now(cli: &Cli, root: &Path, app: bool) -> u8 {
    let git = deploy::git_state(root);
    if let Some((_, why)) = deploy::blocked(app, &deploy::found(), &git) {
        return fail(cli, &why);
    }
    let remote = match deploy_remote(root) {
        Ok(remote) => remote,
        Err(why) => return fail(cli, &why),
    };
    let (Some(application), Some(environment)) = (remote["application"]["id"].as_str(), remote["environment"]["name"].as_str()) else {
        let repository = git.repository.as_deref().unwrap_or("this repository");
        return fail(cli, &format!("Nothing on Laravel Cloud deploys {repository} yet. `highlevel deploy ship` makes its application, with a database, and deploys it."));
    };
    let args = match deploy::deploy_args(application, environment) {
        Ok(args) => args,
        Err(why) => return fail(cli, &why),
    };
    if !cli.json {
        println!("Deploying {} to {environment} on Laravel Cloud, from {}.", remote["application"]["name"].as_str().unwrap_or(application), git.repository.as_deref().unwrap_or("its repository"));
        if let Some(note) = deploy::left_behind(&git) {
            println!("Note: {note}");
        }
    }
    match deploy_follow(cli, root, &args, &remote) {
        Ok((ok, last, lines, record)) => {
            if cli.json {
                let deployment = record.as_ref().map(|r| json!({ "id": r["id"], "status": r["status"], "words": r["words"], "commit": r["commit"], "message": r["message"], "seconds": r["seconds"], "failure": r["failure"], "kept": format!("{}/{}.json", deploy::RECORDS, r["id"].as_str().unwrap_or("")) }));
                println!("{}", json!({ "ok": ok, "application": remote["application"], "environment": remote["environment"], "deployment": deployment, "status": last["status"], "url": last["url"].as_str().or(remote["environment"]["url"].as_str()), "duration": last["duration"], "lines": lines }));
            }
            if ok {
                OK
            } else {
                if !cli.json {
                    if last["status"] == "cancelled" {
                        eprintln!("error: the deploy was cancelled, so it did not go live.");
                    } else {
                        eprintln!("error: the deploy did not go live. `highlevel deploy logs` shows each step and what it printed.");
                    }
                }
                FAILED
            }
        }
        Err(why) => fail(cli, &why),
    }
}

fn deploy_ship(cli: &Cli, root: &Path, app: bool, name: Option<&str>, region: Option<&str>, database: Option<&str>) -> u8 {
    let git = deploy::git_state(root);
    if let Some((_, why)) = deploy::blocked(app, &deploy::found(), &git) {
        return fail(cli, &why);
    }
    let database = database.unwrap_or(deploy::database_for(root));
    // A Go or Rust app reaches only the databases its build has a driver for: said before Cloud is asked.
    if deploy::DATABASES.iter().any(|(key, _)| *key == database) {
        if let Some(why) = deploy::unusable(&deploy::build_of(root), database) {
            return fail(cli, &why);
        }
    }
    let remote = match deploy_remote(root) {
        Ok(remote) => remote,
        Err(why) => return fail(cli, &why),
    };
    if let Some(named) = remote["application"]["name"].as_str() {
        return fail(cli, &format!("{} is on Laravel Cloud already, as {named}: `highlevel deploy` deploys it.", git.repository.as_deref().unwrap_or("This repository")));
    }
    let folder = root.canonicalize().ok().and_then(|r| r.file_name().map(|n| n.to_string_lossy().to_string())).unwrap_or_else(|| "app".to_string());
    let args = match deploy::ship_args(name.unwrap_or(&folder), region.unwrap_or(deploy::REGIONS[0].0), database, &git.prefix) {
        Ok(args) => args,
        Err(why) => return fail(cli, &why),
    };
    match deploy_follow(cli, root, &args, &Value::Null) {
        Ok((ok, last, lines, record)) => {
            if cli.json {
                println!("{}", json!({ "ok": ok, "said": last, "lines": lines, "deployment": record.as_ref().map(|r| r["id"].clone()) }));
            }
            if ok {
                OK
            } else {
                FAILED
            }
        }
        Err(why) => fail(cli, &why),
    }
}

fn deploy_logs(cli: &Cli, root: &Path, id: Option<&str>) -> u8 {
    let id = match id {
        Some(id) => id.to_string(),
        None => {
            let remote = match deploy_remote(root) {
                Ok(remote) => remote,
                Err(why) => return fail(cli, &why),
            };
            match remote["deployments"][0]["id"].as_str() {
                Some(id) => id.to_string(),
                None => return fail(cli, "There is no deployment yet to show the logs of."),
            }
        }
    };
    let record = match deploy::recorded(root, &id) {
        Ok(record) => record,
        Err(refusal) => return fail(cli, &refusal.message),
    };
    if cli.json {
        println!("{}", json!({ "ok": true, "deployment": record }));
        return OK;
    }
    let logs = &record["logs"];
    let commit = [record["commit"].as_str(), record["message"].as_str()].iter().flatten().copied().collect::<Vec<_>>().join(" ");
    println!("Deployment {id}: {}", record["words"].as_str().unwrap_or(""));
    for (label, value) in [
        ("Application", record["application"]["name"].as_str().map(str::to_string)),
        ("Environment", record["environment"]["name"].as_str().map(str::to_string)),
        ("Branch", record["branch"].as_str().map(str::to_string)),
        ("Commit", Some(commit).filter(|c| !c.is_empty())),
        ("Started", record["started"].as_str().map(|t| t.replace('T', " ").chars().take(19).collect())),
        ("Took", record["seconds"].as_i64().map(took_words)),
        ("Failed", record["failure"].as_str().map(str::to_string)),
    ] {
        if let Some(value) = value {
            println!("  {label:<12} {value}");
        }
    }
    for (label, phase) in [("Build", &logs["build"]), ("Deploy", &logs["deploy"])] {
        if phase["available"] != true {
            let over = record["state"] != "running";
            let why = if !over {
                "no logs yet"
            } else if label == "Deploy" && record["state"] == "failed" && logs["build"]["available"] == true {
                "did not run, as the build failed"
            } else if label == "Deploy" && record["state"] == "cancelled" {
                "did not run, as it was cancelled"
            } else {
                "no logs kept"
            };
            println!("\n{label}: {why}.");
            continue;
        }
        let cancelled = record["state"] == "cancelled";
        for step in phase["steps"].as_array().cloned().unwrap_or_default() {
            let mark = match step["status"].as_str() {
                Some("finished") => "✓",
                Some("failed") => "✗",
                // Where a cancel stopped it, or a step it never reached.
                _ if cancelled => "■",
                Some("running") => "…",
                _ => "·",
            };
            let took = step["durationMs"].as_i64().map(|ms| format!("  {}", took_words(ms / 1000))).unwrap_or_default();
            println!("\n{mark} {label} · {}{took}", step["description"].as_str().unwrap_or(""));
            for line in step["output"].as_str().unwrap_or("").lines() {
                println!("    {line}");
            }
        }
    }
    OK
}
