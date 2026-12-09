//! `highlevel mcp`: the operations, served to coding agents over the Model
//! Context Protocol on standard input and output.
//!
//! Each tool is one CLI command. A call runs this same binary with `--json`,
//! so an agent gets exactly what the command line gives: the same checks,
//! the same refusals, the same output.

use serde_json::{json, Map, Value};
use std::io::{BufRead, Write};
use crate::project::{Project, DIR};
use std::path::Path;
use std::process::{Command, Stdio};

/// Protocol revisions this server speaks, newest first.
const PROTOCOLS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

mod brief;
mod reference;
mod words;

/// What an agent is told once, when it connects: the rules that matter first.
const INSTRUCTIONS: &str = "Highlevel keeps an app as JSON entries in the project's highlevel/ folder and writes ordinary Laravel code from them.
1. Change the app only through its entries: the add_*, change_*, remove, rename and write tools. Never edit generated files.
2. After a change, call `check`: it names each problem's file and place, and how to fix it.
3. `plan` shows what `apply` would write. Call `apply` only when the person wants the change made.
4. Never pass allow_destructive or allow_breaking unless the person said so.
5. `try`, `fn_call` and `fn_test` are dry runs that touch nothing: use them to see that logic does what was meant.
No project yet: call `init`. The entry reference: the `reference` tool (one kind, step or function at a time) or the resources under highlevel://reference. Large answers are summaries; `verbose: true` gives all of it.";

/// One argument of a tool, and where it goes on the command line.
enum Arg {
    /// A value in place.
    Pos(&'static str, &'static str),
    /// Several values in place.
    PosList(&'static str, &'static str),
    /// `--flag value`.
    Opt(&'static str, &'static str, &'static str),
    /// `--flag a,b,c`.
    Joined(&'static str, &'static str, &'static str),
    /// `--flag a --flag b`.
    Repeated(&'static str, &'static str, &'static str),
    /// `--flag step --flag step`, where a step is a text or an object.
    Steps(&'static str, &'static str, &'static str),
    /// `--flag {…}`, where the value is a JSON object.
    Json(&'static str, &'static str, &'static str),
    /// A JSON object in place.
    PosJson(&'static str, &'static str),
    /// `--flag` when true.
    Flag(&'static str, &'static str, &'static str),
    /// `--flag` when true, `--no-flag` when false, nothing when left out.
    Switch(&'static str, &'static str, &'static str, &'static str),
    /// One of a few words, in place.
    Choice(&'static str, &'static str, &'static [&'static str]),
    /// One of a few words that continue the command: `remove field`.
    Sub(&'static str, &'static str, &'static [&'static str]),
    /// A string too long for a command line (an image as a data: URL): it
    /// goes on standard input, in a JSON object with the others, and the
    /// command is given `--from-stdin`.
    Piped(&'static str, &'static str),
}

struct Tool {
    name: &'static str,
    about: &'static str,
    command: &'static [&'static str],
    args: &'static [Arg],
    required: &'static [&'static str],
    /// The tool only reads; it changes nothing in the project.
    reads: bool,
}

const FIELD: &str = "A field: name:type, then rules, then a default: `sku:text:unique`, `quantity:integer:min(1)=1`, `status:enum(draft,paid)=draft`, `note:text?` (optional). Types: text, longtext, richtext, email, integer, decimal, money, boolean, date, datetime, enum(a,b), tags or tags(a,b), keyvalue, file, image. A capitalised type is a relation: `customer:Customer` belongs to one, `items:OrderItem[]` has many. Rules: unique, min(n), max(n), accept(pdf,docx). `reference` with `field` says more.";

/// A field where `add_model` has said what one is.
const ONE_FIELD: &str = "A field as add_model takes one: `gift:boolean=false`, `customer:Customer`, `note:text?`, or its entry as JSON.";

const STEPS: &str = "Steps in order. A call can be written short: `fn(arg)`, `result = fn(arg)`, `fn(arg) when result`. Any step can be the JSON object it is stored as: {\"find\": \"Order\", \"id\": \"$id\", \"as\": \"order\"}, {\"if\": \"$order.paid\", \"then\": [...], \"else\": [...]}, {\"return\": \"$order\"}. Verbs: call, if, each, find, first, query, count, sum, avg, min, max, create, update, delete, dispatch, notify, return, stop, fail. `reference` explains each verb, `when` and each function; `functions` lists what `call` can name.";

const AS_TRY: &str = "As in `try`.";
const RECORDS: &str = "The records to start from, by model, instead of the samples: {\"Order\": [{\"id\": 1, \"status\": \"paid\", \"customer\": 1}]}. A relation is the id it points to.";
const PRETEND: &str = "What a function the dry run cannot run returns, by name: {\"prune_drafts\": 4}: native functions, cache.get, http.get, http.post, storage.get, storage.exists.";
const NOW: &str = "When it is played: 2026-03-14 or `2026-03-14 09:30`. Default: now.";
const PAGE: &str = "The page: `Overview`, `Order.list`, `Order.record`.";
const DOMAIN: &str = "A domain, such as Sales.";
const PARAMS: &str = "Parameters as name:type.";
const LANG: &str = "A target other than the first.";

const TOOLS: &[Tool] = &[
    Tool {
        name: "init",
        about: "Start a project here: writes highlevel/app.json, in the language of the kit in the folder. Needs nothing installed. Making the app itself is left to the person (`highlevel new`).",
        command: &["init"],
        args: &[
            Arg::Opt("name", "--name", "The app's name. Default: the folder's."),
            Arg::Opt("lang", "--lang", "php, go or rust. Default: the kit's, or php."),
        ],
        required: &[],
        reads: false,
    },
    Tool {
        name: "reference",
        about: "The entry reference, a part at a time: a kind of entry (`model`, `policy`, `page`), a step (`find`, `when`), a standard function (`str.slug`, or `str.` for a family) or a section. Without a topic, the topics.",
        command: &[],
        args: &[Arg::Pos("topic", "What to look up.")],
        required: &[],
        reads: true,
    },
    Tool { name: "check", about: "Check the entries and report every problem, each with its file, its place in the entry and a suggested fix.", command: &["check"], args: &[], required: &[], reads: true },
    Tool { name: "status", about: "What is built, what can be generated and what is pending: models, APIs, native functions, the app around them.", command: &["status"], args: &[], required: &[], reads: true },
    Tool {
        name: "doctor",
        about: "What the app needs around its generated code (toolchain, packages, .env): each step done, to do with its fix, or not checked.",
        command: &["doctor"],
        args: &[Arg::Opt("lang", "--lang", "Only this language.")],
        required: &[],
        reads: true,
    },
    Tool {
        name: "target",
        about: "Add or remove a language the app is generated in.",
        command: &["target"],
        args: &[Arg::Sub("do", "", &["add", "remove"]), Arg::Choice("lang", "", &["php", "go", "rust"])],
        required: &["do", "lang"],
        reads: false,
    },
    Tool {
        name: "plan",
        about: "What `apply` would change, without changing anything: files, schema and API changes, and which of them need consent.",
        command: &["plan"],
        args: &[Arg::Opt("lang", "--lang", LANG)],
        required: &[],
        reads: true,
    },
    Tool {
        name: "apply",
        about: "Generate the code, migrations and state from the entries. Refuses changes that lose data or break API clients unless allowed.",
        command: &["apply"],
        args: &[
            Arg::Flag("allow_destructive", "--allow-destructive", "Allow dropping tables or columns, or narrowing a column."),
            Arg::Flag("allow_breaking", "--allow-breaking", "Allow API changes that break existing clients."),
            Arg::Flag("allow_stubs", "--allow-stubs", "Generate although some native functions are still stubs."),
            Arg::Flag("no_app", "--no-app", "Write with no app of the language to run it; a first apply refuses without it."),
            Arg::Opt("lang", "--lang", LANG),
        ],
        required: &[],
        reads: false,
    },
    Tool {
        name: "diff",
        about: "How the entries differ from the app as last applied. With `file`: how a file Highlevel writes differs from what it last wrote there (`-` Highlevel's lines, `+` the file's).",
        command: &["diff"],
        args: &[Arg::Pos("file", "Such as one `apply` refused to overwrite."), Arg::Flag("next", "--next", "With `file`: compare with what it would write now.")],
        required: &[],
        reads: true,
    },
    Tool {
        name: "eject",
        about: "Stop Highlevel writing generated files, for code the entries cannot say. Prefer the developer's own class beside each generated one, or the `custom` page block: neither needs ejecting.",
        command: &["eject"],
        args: &[
            Arg::Pos("target", "A generated file (`routes/highlevel/api_v1.php`), or an entry (`models/Order`) for every file written from it."),
            Arg::Flag("all", "--all", "Every file and highlevel/state: the app leaves Highlevel. Needs `yes`."),
            Arg::Flag("yes", "--yes", "Go ahead with `all`. Only when the person asked to leave Highlevel."),
            Arg::Flag("base", "--base", "Also the generated base under a class of the developer's own; refused without it. Only when the person asked."),
        ],
        required: &[],
        reads: false,
    },
    Tool { name: "routes", about: "Every API endpoint: method, path, model, operation and who is allowed; with `verbose`, its fields, filters and sorts.", command: &["routes"], args: &[], required: &[], reads: true },
    Tool {
        name: "try",
        about: "Dry-run one way into the app against sample records in memory (three of each model; a user per role and one with none). Gives each check and step (`trace`), the answer (`outcome`), what would be written, sent, queued and logged (`effects`) and what was mocked (`pretended`).",
        command: &["try"],
        args: &[
            Arg::Pos("entry", "`POST /api/v1/orders/1/pay` (with any query), `job <Name>`, `action <Name>`, `event <Name> <id>`, `command <name>` (`--queue` to queue it) or `schedule` (what is due at `now`)."),
            Arg::Opt("as", "--as", "Who is calling: `guest`, a user's id, or a role. Default: the first user the policy lets in."),
            Arg::Json("data", "--data", "What is sent: the body or query, or the arguments by name. Default: values that fit."),
            Arg::Json("records", "--records", RECORDS),
            Arg::Json("pretend", "--pretend", PRETEND),
            Arg::Opt("now", "--now", NOW),
        ],
        required: &["entry"],
        reads: true,
    },
    Tool {
        name: "openapi",
        about: "The OpenAPI 3.1 document of an API version, as the entries define it now; by default its paths and schema names.",
        command: &["openapi"],
        args: &[Arg::Opt("api", "--api", "The API version, such as v1."), Arg::Flag("postman", "--postman", "A Postman collection of it instead.")],
        required: &[],
        reads: true,
    },
    Tool {
        name: "deployments",
        about: "The app on Laravel Cloud: its application, address and latest deployments, or what stops a deploy.",
        command: &["deploy", "status"],
        args: &[],
        required: &[],
        reads: true,
    },
    Tool {
        name: "deployment_logs",
        about: "A deployment's steps and what each printed.",
        command: &["deploy", "logs"],
        args: &[Arg::Pos("id", "Its id (default: the latest).")],
        required: &[],
        reads: true,
    },
    Tool {
        name: "deploy",
        about: "Deploy what origin holds to Laravel Cloud, until it is live. Only when the person asks.",
        command: &["deploy"],
        args: &[],
        required: &[],
        reads: false,
    },
    Tool {
        name: "registry",
        about: "A registry of the app manifest, with the files written from each entry. Without a name, every registry and its size.",
        command: &["registry"],
        args: &[Arg::Pos("name", "models, policies, jobs, routes, …")],
        required: &[],
        reads: true,
    },
    Tool { name: "functions", about: "Everything a step can call: standard functions, native ones and actions, with parameters, what each returns and is for.", command: &["functions"], args: &[Arg::Pos("prefix", "Only names that start with this, such as `str`.")], required: &[], reads: true },
    Tool {
        name: "modules",
        about: "The catalogue of modules: prebuilt, tested actions for Stripe, Slack, Claude and other services, with the .env settings each reads, and in a project whether it is added (`project`). Use one before writing requests to such a service by hand.",
        command: &["modules"],
        args: &[Arg::Pos("name", "One module, such as `stripe`.")],
        required: &[],
        reads: true,
    },
    Tool {
        name: "add_module",
        about: "Add a module: its actions and their tests, in highlevel/modules/<name>/. Again, to update it. Files changed by hand are kept unless `force`.",
        command: &["add", "module"],
        args: &[Arg::Pos("name", "As `modules` lists it: `stripe`."), Arg::Flag("force", "--force", "Write over the files changed since it was added.")],
        required: &["name"],
        reads: false,
    },
    Tool {
        name: "fn_test",
        about: "Play the tests of the app's actions and say which pass: dry runs held to what each expects (result or refusal, records left, notifications sent, jobs started). `untested` names actions with none. Run it after changing an action's steps.",
        command: &["fn", "test"],
        args: &[Arg::Pos("name", "Only this action's tests.")],
        required: &[],
        reads: true,
    },
    Tool {
        name: "fn_call",
        about: "Call one function with arguments and see what it gives back: a standard one (`str.slug`), a native one or an action, in a dry run as `try` is.",
        command: &["fn", "call"],
        args: &[
            Arg::Pos("name", "`num.round`, `prune_drafts`, `PayOrder`."),
            Arg::PosList("args", "Its arguments in order, each as text: JSON when it is JSON (`2`, `true`, `[1, 2]`), text otherwise. A record is its id."),
            Arg::Opt("as", "--as", AS_TRY),
            Arg::Json("data", "--data", "The arguments by name, in place of `args`."),
            Arg::Json("records", "--records", AS_TRY),
            Arg::Json("pretend", "--pretend", AS_TRY),
            Arg::Opt("now", "--now", AS_TRY),
        ],
        required: &["name"],
        reads: true,
    },
    Tool { name: "schedule_list", about: "Every schedule: its cadence, the job it runs and how.", command: &["schedule", "list"], args: &[], required: &[], reads: true },
    Tool {
        name: "schedule_run",
        about: "Run a job that takes no parameters once, now, in the app as last applied. Needs PHP and the Laravel app.",
        command: &["schedule", "run"],
        args: &[Arg::Pos("job", ""), Arg::Flag("queue", "--queue", "Hand it to the queue workers instead.")],
        required: &["job"],
        reads: false,
    },
    Tool { name: "format", about: "Rewrite the entry files in the standard layout, changing nothing they say. Run it after editing entries by hand.", command: &["format"], args: &[], required: &[], reads: false },
    Tool {
        name: "add_model",
        about: "Add a model.",
        command: &["add", "model"],
        args: &[Arg::Pos("name", "Capitalised: Order."), Arg::PosList("fields", FIELD), Arg::Opt("domain", "--domain", DOMAIN)],
        required: &["name"],
        reads: false,
    },
    Tool {
        name: "add_field",
        about: "Add a field to a model, shown in its responses and table and asked for in its requests and forms.",
        command: &["add", "field"],
        args: &[
            Arg::Pos("model", ""),
            Arg::Pos("field", ONE_FIELD),
            Arg::Switch("show", "--show", "--no-show", "In responses and the table. Default true."),
            Arg::Switch("ask", "--ask", "--no-ask", "In requests and forms. Default true."),
        ],
        required: &["model", "field"],
        reads: false,
    },
    Tool {
        name: "add_policy",
        about: "Say who may do what with a model, or add rules to its policy.",
        command: &["add", "policy"],
        args: &[Arg::Pos("model", ""), Arg::PosList("rules", "Rules as operations=who: `list,show=authenticated`, `delete=role:admin`, `update=owner:owner,role:admin`. Operations: list, show, create, update, delete. Who: public, authenticated, role:<name>, owner:<field>.")],
        required: &["model", "rules"],
        reads: false,
    },
    Tool {
        name: "add_api",
        about: "Add an API version, or change how one is signed in to.",
        command: &["add", "api"],
        args: &[
            Arg::Pos("version", "v1, v2, …"),
            Arg::Opt("auth", "--auth", "token (the default) or none."),
            Arg::Flag("register", "--register", "Let anyone create an account at auth/register."),
            Arg::Flag("no_register", "--no-register", "Close auth/register again."),
        ],
        required: &["version"],
        reads: false,
    },
    Tool {
        name: "add_resource",
        about: "Expose a model through the API: its requests, resource and controller. Each operation needs a policy rule first (add_policy). For one already served, each list given replaces its own.",
        command: &["add", "resource"],
        args: &[
            Arg::Pos("model", ""),
            Arg::Opt("api", "--api", "The API version (default v1)."),
            Arg::Joined("fields", "--fields", "Fields a response shows, so the table (default: id and every stored one). `customer.name` reaches into a relation. [\"+gift\", \"-note\"] changes the list there is."),
            Arg::Joined("ask", "--ask", "Fields the requests take, so the forms (default: every writable one). +name and -name as in `fields`."),
            Arg::Joined("only", "--only", "Operations to expose (default: list, show, create, update, delete)."),
            Arg::Joined("filter", "--filter", "Fields clients may filter by."),
            Arg::Joined("sort", "--sort", "Fields clients may sort by."),
        ],
        required: &["model"],
        reads: false,
    },
    Tool {
        name: "add_search",
        about: "Make a model searchable: its lists take ?search=.",
        command: &["add", "search"],
        args: &[Arg::Pos("model", ""), Arg::PosList("fields", "The text fields a search looks in."), Arg::Opt("engine", "--engine", "database, collection or meilisearch.")],
        required: &["model", "fields"],
        reads: false,
    },
    Tool {
        name: "add_native",
        about: "Declare a native function, written by hand in highlevel/native/, and reserve its name with a stub.",
        command: &["add", "native"],
        args: &[
            Arg::Pos("name", "Lowercase with underscores."),
            Arg::Repeated("params", "--param", PARAMS),
            Arg::Opt("returns", "--returns", "The return type."),
            Arg::Joined("uses", "--uses", "Primitives it needs: http, mail, storage, …"),
        ],
        required: &["name"],
        reads: false,
    },
    Tool {
        name: "add_job",
        about: "Add a job: steps run on a queue worker, or in place with sync. A job gives nothing back; for steps that return something, add an action.",
        command: &["add", "job"],
        args: &[
            Arg::Pos("name", "Capitalised: SendReceipt."),
            Arg::Repeated("params", "--param", PARAMS),
            Arg::Steps("steps", "--do", "Steps in order, as add_action takes them."),
            Arg::Flag("sync", "--sync", "Run in the calling process (needs a timeout)."),
            Arg::Opt("timeout", "--timeout", "Seconds before it is stopped."),
            Arg::Opt("queue", "--queue", "The queue to run on."),
            Arg::Opt("retries", "--retries", "Times to retry after a failure."),
            Arg::Opt("domain", "--domain", DOMAIN),
        ],
        required: &["name"],
        reads: false,
    },
    Tool {
        name: "add_action",
        about: "Add an action: steps that other steps call by name and an endpoint can serve. It takes parameters, gives something back, and writes in one transaction.",
        command: &["add", "action"],
        args: &[
            Arg::Pos("name", "Capitalised: PayOrder."),
            Arg::Repeated("params", "--param", "Parameters as name:type. `Order[]` is a list, `text?` may be nothing."),
            Arg::Opt("returns", "--returns", "What it gives back: `Order`, `Order[]`, `decimal`, `Order?`."),
            Arg::Steps("steps", "--do", STEPS),
            Arg::Flag("no_transaction", "--no-transaction", "Do not keep its writes in one transaction."),
            Arg::Opt("domain", "--domain", DOMAIN),
        ],
        required: &["name"],
        reads: false,
    },
    Tool {
        name: "add_notification",
        about: "Add a notification: a message a `notify` step sends to a user, or to a record with an email address. Texts take values: `Order {order.number}`, and `recipient`.",
        command: &["add", "notification"],
        args: &[
            Arg::Pos("name", "Capitalised: OrderShipped."),
            Arg::Opt("to", "--to", "The model it is sent to (default User)."),
            Arg::Repeated("params", "--param", PARAMS),
            Arg::Joined("via", "--via", "mail (the default), database."),
            Arg::Opt("subject", "--subject", "The mail's subject."),
            Arg::Repeated("lines", "--line", "The mail's lines, in order."),
            Arg::Opt("action_text", "--action-text", "The text of a button under the lines."),
            Arg::Opt("action_url", "--action-url", "Where the button leads."),
            Arg::Repeated("data", "--data", "What a stored one keeps, as key=value: `order_id=order.id`."),
            Arg::Opt("notice_title", "--notice-title", "Its title in the app's bell (default: the subject)."),
            Arg::Opt("notice_body", "--notice-body", "The lines under it (default: the mail's)."),
            Arg::Opt("notice_url", "--notice-url", "Where it leads (default: the button's link, else the record's page)."),
            Arg::Opt("tone", "--tone", "In the bell: info, success, warning or danger."),
            Arg::Flag("queued", "--queued", "Send it from a queue worker."),
            Arg::Opt("domain", "--domain", DOMAIN),
        ],
        required: &["name"],
        reads: false,
    },
    Tool {
        name: "add_endpoint",
        about: "Serve an action from a model's API beside its CRUD routes: `POST /orders/{id}/pay`. On a record the action gets the record first, then what the caller sends; what it returns is the answer.",
        command: &["add", "endpoint"],
        args: &[
            Arg::Pos("model", "The model whose controller serves it."),
            Arg::Pos("name", "Lowercase with underscores: pay, mark_shipped."),
            Arg::Pos("action", "The action it runs."),
            Arg::Opt("api", "--api", "The API version (default v1)."),
            Arg::Opt("method", "--method", "get, post (the default), put, patch or delete."),
            Arg::Flag("collection", "--collection", "Serve it on the collection (/orders/summary), not on one record."),
            Arg::Opt("allow", "--allow", "Who may call it, separated by commas: public, authenticated, role:<name>, owner:<field>. It needs one to be served."),
        ],
        required: &["model", "name", "action"],
        reads: false,
    },
    Tool {
        name: "add_hook",
        about: "Start a job when a record is created, updated or deleted.",
        command: &["add", "hook"],
        args: &[Arg::Pos("model", ""), Arg::Choice("on", "", &["created", "updated", "deleted"]), Arg::Pos("job", "It takes the record as its one parameter."), Arg::Flag("sync", "--sync", "Run the job in place.")],
        required: &["model", "on", "job"],
        reads: false,
    },
    Tool {
        name: "add_schedule",
        about: "Run a job on a schedule.",
        command: &["add", "schedule"],
        args: &[Arg::Pos("cadence", "`daily at 02:00`, `every 5 minutes`, `hourly`, `weekly on monday at 08:00`, …"), Arg::Pos("job", "A job without parameters."), Arg::Flag("sync", "--sync", "Run the job in place."), Arg::Opt("timezone", "--timezone", "The cadence's time zone.")],
        required: &["cadence", "job"],
        reads: false,
    },
    Tool {
        name: "add_ui",
        about: "Turn on the app's own pages, on the shadcn Laravel starter kit: for each model of an API a list, a create form and a record page, its endpoints as buttons. Or change their kit, API or path.",
        command: &["add", "ui"],
        args: &[
            Arg::Opt("kit", "--kit", "react (vue and svelte are planned)."),
            Arg::Opt("api", "--api", "The API the pages use (default: the first)."),
            Arg::Opt("prefix", "--prefix", "A path to serve the pages under, such as admin; `/` for none."),
        ],
        required: &[],
        reads: false,
    },
    Tool { name: "ui_show", about: "The app's pages (model, path, pages, endpoints, icon) and its design: tokens, navigation, appearance, brand, shape and icons.", command: &["ui", "show"], args: &[], required: &[], reads: true },
    Tool {
        name: "ui_token",
        about: "Set a design token over the kit's, or give it back to the kit. Names are shadcn's, without `--`: background, primary, primary-foreground, border, chart-1…5, sidebar, radius, font-sans, …",
        command: &["ui", "token"],
        args: &[
            Arg::Pos("name", "Such as primary or radius."),
            Arg::Pos("value", "Any CSS value: oklch(0.55 0.22 263), #2563eb, 0.5rem, 'Inter', sans-serif. Left out with `reset`."),
            Arg::Opt("mode", "--mode", "light (the default), dark, or theme (fonts and other tokens that hold in both)."),
            Arg::Flag("reset", "--reset", "Give the token back to the kit."),
        ],
        required: &["name"],
        reads: false,
    },
    Tool {
        name: "ui_import",
        about: "Bring in a shadcn theme (from tweakcn or ui.shadcn.com/themes): a registry:theme item or its cssVars ({theme, light, dark}). It replaces the app's tokens, unless `merge`.",
        command: &["ui", "import"],
        args: &[Arg::Json("theme", "--theme", "The registry item or its cssVars."), Arg::Flag("merge", "--merge", "Keep the app's tokens and lay the theme's over them.")],
        required: &["theme"],
        reads: false,
    },
    Tool { name: "ui_export", about: "The design tokens as a shadcn registry item (registry:theme), whole, for `npx shadcn add` in another project.", command: &["ui", "export"], args: &[], required: &[], reads: true },
    Tool {
        name: "ui_icon",
        about: "What marks a slot: Order, Order.pay, Order.status=paid, domain:Sales, notification:OrderPaid. None given: lists them.",
        command: &["ui", "icon"],
        args: &[
            Arg::Pos("slot", ""),
            Arg::Pos("icon", "lucide-react's name, or the app's own."),
            Arg::Flag("reset", "--reset", "Back to its default."),
            Arg::Opt("add", "--add", "Own icon's name, for `data`."),
            Arg::Piped("data", "An SVG data: URL."),
            Arg::Opt("remove", "--remove", "An own icon to take out."),
        ],
        required: &[],
        reads: false,
    },
    Tool {
        name: "ui_nav",
        about: "How the app is navigated: a sidebar (vertical) or a header (horizontal); the kit has both. Leave out what stays; alone, it says how the app is navigated and where each link is.",
        command: &["ui", "nav"],
        args: &[
            Arg::Choice("layout", "", &["sidebar", "header"]),
            Arg::Opt("variant", "--variant", "inset, sidebar or floating."),
            Arg::Opt("collapsible", "--collapsible", "When closed: icon (shrinks to its icons), offcanvas (slides away) or none (stays open)."),
            Arg::Switch("groups", "--groups", "--no-groups", "true: a sidebar heading and a header menu per domain. false: every page a link of its own."),
            Arg::Repeated("bottom", "--bottom", "To the sidebar's foot (last in a header): a model (Order), a page (Overview) or a domain (domain:Sales)."),
            Arg::Repeated("top", "--top", "Back to the top."),
        ],
        required: &[],
        reads: false,
    },
    Tool {
        name: "ui_appearance",
        about: "Light and dark: whether the app has a dark mode, a switch between modes, and what a first visit gets. Leave out what stays; with nothing given it says how the app is set.",
        command: &["ui", "appearance"],
        args: &[
            Arg::Opt("default", "--default", "What a visitor sees before choosing: system, light or dark."),
            Arg::Switch("dark", "--dark", "--no-dark", "Whether the app has a dark mode."),
            Arg::Switch("toggle", "--toggle", "--no-toggle", "Whether the navigation has a light, dark and system switch."),
        ],
        required: &[],
        reads: false,
    },
    Tool {
        name: "ui_shape",
        about: "The pages' shape: how round the corners are, how close things sit and how shadows fall. Leave out what stays; alone, it says what the shape is.",
        command: &["ui", "shape"],
        args: &[
            Arg::Opt("radius", "--radius", "A length such as `0.5rem` or `8px`. The kit's is 0.625rem; 0 is square."),
            Arg::Opt("density", "--density", "compact (0.9), default, comfortable (1.1), or a share from 0.75 to 1.25."),
            Arg::Opt("shadows", "--shadows", "flat (cards, fields and buttons lie flat), kit (Tailwind's) or raised (softer, wider)."),
        ],
        required: &[],
        reads: false,
    },
    Tool {
        name: "ui_brand",
        about: "The brand: the mark in the sidebar, header and sign-in pages, the name beside it, and the browser icon. Leave out what stays; alone, it says what the brand is.",
        command: &["ui", "brand"],
        args: &[
            Arg::Opt("name", "--name", "The name beside the mark."),
            Arg::Flag("no_name", "--no-name", "The mark alone, for a logo that holds the name."),
            Arg::Flag("app_name", "--app-name", "The app's own name (APP_NAME) beside the mark again."),
            Arg::Opt("letters", "--letters", "One or two letters: `S`, `Hl`."),
            Arg::Opt("icon", "--icon", "An icon: `ShoppingBag`."),
            Arg::Piped("image", "A data: URL of up to 1 MB: `data:image/png;base64,…`."),
            Arg::Piped("image_dark", "An image for dark mode, as a data: URL."),
            Arg::Flag("no_image_dark", "--no-image-dark", "The same image in both modes."),
            Arg::Flag("kit_mark", "--kit-mark", "The kit's own mark again."),
            Arg::Switch("tile", "--tile", "--no-tile", "true: on a tile of the brand colour. false: the mark alone."),
            Arg::Switch("favicon", "--favicon", "--no-favicon", "true: the browser's icon drawn from the mark. false: the kit's."),
            Arg::Flag("reset", "--reset", "The kit's brand again; with other arguments, start from it."),
        ],
        required: &[],
        reads: false,
    },
    Tool { name: "add_term", about: "Say what something means: a docblock or comment in the code, and a description in OpenAPI.", command: &["add", "term"], args: &[Arg::Pos("term", "An entry's name, `Model.field` or `Job.<step number>`."), Arg::Pos("text", "One or two plain sentences.")], required: &["term", "text"], reads: false },
    Tool {
        name: "add_test",
        about: "Add a test to an action, or replace the one of that name; `fn_test` plays it. Give only what matters: missing record fields get plausible values, and only what is given is compared.",
        command: &["add", "test"],
        args: &[
            Arg::Pos("action", ""),
            Arg::Pos("name", "What it shows, in a few words: `a paid order takes no more lines`."),
            Arg::Json("given", "--given", "The arguments by name. A record is its id: {\"order\": 1}."),
            Arg::Opt("as", "--as", AS_TRY),
            Arg::Json("records", "--records", AS_TRY),
            Arg::Json("pretend", "--pretend", AS_TRY),
            Arg::Opt("now", "--now", AS_TRY),
            Arg::Opt("returns", "--returns", "What it gives back, as text: JSON when it is JSON (`50.5`, `{\"status\": \"paid\"}`)."),
            Arg::Opt("fails", "--fails", "The message it refuses with, exactly."),
            Arg::Opt("status", "--status", "With `fails`: the status, such as 409."),
            Arg::Json("leaves", "--leaves", "The records as left, by model, each found by its id."),
            Arg::Repeated("tells", "--tells", "The notifications it sends, in order; [\"none\"] for none."),
            Arg::Repeated("starts", "--starts", "The jobs it starts, in order; [\"none\"] for none."),
            Arg::Steps("sends", "--sends", "The requests it sends with http.send, in order, each {\"method\", \"url\", \"headers\"?, \"body\"?}; only the headers and body fields written are compared. [\"none\"] for none. `pretend` stands in for the replies: {\"http.send\": [{\"status\": 201, \"json\": {…}}, …]}, answered in turn."),
        ],
        required: &["action", "name"],
        reads: false,
    },
    Tool {
        name: "remove",
        about: "Remove something, with what exists only for it. Anything else that still refers to it stops the removal and is named.",
        command: &["remove"],
        args: &[
            Arg::Sub("what", "", &["model", "field", "policy", "resource", "api", "search", "native", "job", "action", "notification", "endpoint", "hook", "schedule", "term", "test", "ui", "page", "block", "module"]),
            Arg::PosList("names", "ui → [] (the pages and their tokens); model, job, action, notification → [Name]; module → [name]; field → [Model, field]; policy → [Model, operations…]; resource → [Model]; api → [version]; search → [Model, fields…]; native → [name]; endpoint → [Model, name]; hook → [Model, created|updated|deleted, Job]; schedule → [Job, cadence?]; term → [term]; test → [Action, test name]; page → [Name] (a model's page, `Order.list`, gets its default blocks back); block → [Page, block id]."),
            Arg::Opt("api", "--api", "With resource or endpoint: the API version (default v1)."),
            Arg::Flag("force", "--force", "With module: take out the files changed since it was added too."),
        ],
        required: &["what", "names"],
        reads: false,
    },
    Tool {
        name: "rename",
        about: "Rename something everywhere it is named. A renamed model, field or value keeps its data: the next apply renames the table, the column or the value in its rows.",
        command: &["rename"],
        args: &[
            Arg::Sub("what", "", &["model", "field", "job", "native", "action", "notification", "endpoint", "value", "domain"]),
            Arg::PosList("names", "model, job, action, notification, domain → [Old, New]; native → [old, new]; field, endpoint → [Model, old, new]; value → [Model, field, old, new]."),
        ],
        required: &["what", "names"],
        reads: false,
    },
    Tool {
        name: "write",
        about: "Write an entry file as given, for an edit no other tool makes: a job's steps, a resource's fields, a policy's rules. Nothing is written unless the app is valid with it. Read the file first (highlevel/models/Order.json is the resource highlevel://project/models/Order.json) and send it back whole.",
        command: &["write"],
        args: &[
            Arg::Pos("file", "Such as highlevel/models/Order.json."),
            Arg::Opt("content", "--content", "The new content as JSON text: one entry, or a list of entries."),
            Arg::Flag("delete", "--delete", "Delete the file instead."),
        ],
        required: &["file"],
        reads: false,
    },
    Tool {
        name: "page_list",
        about: "Every page: each model's list, create and record views (`Order.list`) and the custom ones, with its address, its blocks, and whether they are written or the defaults.",
        command: &["page", "list"],
        args: &[],
        required: &[],
        reads: true,
    },
    Tool {
        name: "page_show",
        about: "One page and its blocks with every default filled in: each block's type, id and props. Use the ids with add_block, change_block and remove.",
        command: &["page", "show"],
        args: &[Arg::Pos("name", PAGE)],
        required: &["name"],
        reads: true,
    },
    Tool {
        name: "page_data",
        about: "What each block of a page would read from sample records (about a hundred of each model over the past year, or the records given): `blocks.<id>.data`, or why a block is hidden.",
        command: &["page", "data"],
        args: &[
            Arg::Pos("name", PAGE),
            Arg::Opt("block", "--block", "Only this block, by id."),
            Arg::Opt("record", "--record", "A record page's record, by id. Default: the first."),
            Arg::Opt("range", "--range", "7d, 30d, 90d, 12m or all. Default: the page's own."),
            Arg::Opt("as", "--as", "Who opens it, as in `try`. Default: the first user the page lets in."),
            Arg::Json("query", "--query", "What blocks are asked, by id: {\"orders\": {\"search\": \"ada\", \"filter\": {\"status\": [\"paid\"]}, \"sort\": \"-total\", \"page\": 2}}."),
            Arg::Json("records", "--records", AS_TRY),
            Arg::Opt("now", "--now", AS_TRY),
        ],
        required: &["name"],
        reads: true,
    },
    Tool {
        name: "components",
        about: "The components pages are made of: layout (header, grid, section, tabs, text, callout, divider), data (stat, progress, chart, table, list, timeline, kanban, details), input (form, action). Without a name, what each is for; with one, its props.",
        command: &["components"],
        args: &[Arg::Pos("name", "One component, such as `chart`.")],
        required: &[],
        reads: true,
    },
    Tool {
        name: "add_page",
        about: "Add a custom page, with a header to start from; then add blocks with add_block. A model's list, create and record pages are there already: change their blocks with add_block, change_block and remove.",
        command: &["add", "page"],
        args: &[
            Arg::Pos("name", "In StudlyCase: `Overview`."),
            Arg::Opt("title", "--title", "Default: its name in words."),
            Arg::Opt("path", "--path", "Under the pages' prefix. Default: from its name, `sales-report`."),
            Arg::Opt("icon", "--icon", "Its sidebar icon, a lucide-react name: `LayoutDashboard`."),
            Arg::Opt("range", "--range", "Where a date control above its blocks starts: 7d, 30d, 90d, 12m or all. Blocks with `\"range\": \"page\"` follow it."),
            Arg::Repeated("allow", "--allow", "Who may open it, as a policy says it: `authenticated`, `role:admin`, or `public` for anyone, signed in or not (such a page only shows). Default: signed-in users."),
            Arg::Flag("no_nav", "--no-nav", "Keep it out of the sidebar."),
            Arg::Opt("domain", "--domain", DOMAIN),
        ],
        required: &["name"],
        reads: false,
    },
    Tool {
        name: "add_block",
        about: "Add a block to a page: at the end, before a block, or into a grid, section or tab. The block is its props with its `type`: {\"type\": \"stat\", \"model\": \"Order\", \"measure\": \"sum:total\", \"label\": \"Revenue\"}; `components` gives the types and props. Its id comes from its title, label or type. A model's default page is written out first.",
        command: &["add", "block"],
        args: &[
            Arg::Pos("page", PAGE),
            Arg::PosJson("block", "The block: its `type` and props."),
            Arg::Opt("into", "--into", "Into a grid, a section or a tabs block, by id."),
            Arg::Opt("tab", "--tab", "With `into` a tabs block: the tab's label."),
            Arg::Opt("before", "--before", "Before another block, by id."),
        ],
        required: &["page", "block"],
        reads: false,
    },
    Tool {
        name: "change_block",
        about: "Set props of a block, or move it. Props are prop=value, read as JSON when they are JSON: `kind=line`, `range=90d`, `columns=[\"number\",\"total\"]`; `prop=null` takes one out. To move it, give `into`, `before` or `last` and no props.",
        command: &["change", "block"],
        args: &[
            Arg::Pos("page", PAGE),
            Arg::Pos("id", "The block's id, as page_show gives it."),
            Arg::PosList("props", "Props as prop=value."),
            Arg::Opt("into", "--into", "Move it into a grid, a section or a tabs block, by id."),
            Arg::Opt("tab", "--tab", "With `into` a tabs block: the tab's label."),
            Arg::Opt("before", "--before", "Move it before another block, by id."),
            Arg::Flag("last", "--last", "Move it to the end of the page, or of `into`."),
        ],
        required: &["page", "id"],
        reads: false,
    },
    Tool { name: "change_field", about: "Give a field a new definition; its column is changed in place at the next apply.", command: &["change", "field"], args: &[Arg::Pos("model", ""), Arg::Pos("field", "A field as add_field takes one.")], required: &["model", "field"], reads: false },
];

fn schema(tool: &Tool) -> Value {
    let mut properties = Map::new();
    for arg in tool.args {
        let (name, schema) = match arg {
            Arg::Pos(name, about) | Arg::Opt(name, _, about) | Arg::Piped(name, about) => (name, json!({ "type": "string", "description": about })),
            Arg::Json(name, _, about) | Arg::PosJson(name, about) => (name, json!({ "type": "object", "description": about })),
            Arg::PosList(name, about) | Arg::Joined(name, _, about) | Arg::Repeated(name, _, about) => {
                (name, json!({ "type": "array", "items": { "type": "string" }, "description": about }))
            }
            Arg::Steps(name, _, about) => {
                (name, json!({ "type": "array", "items": { "anyOf": [{ "type": "string" }, { "type": "object" }] }, "description": about }))
            }
            Arg::Flag(name, _, about) | Arg::Switch(name, _, _, about) => (name, json!({ "type": "boolean", "description": about })),
            Arg::Choice(name, about, values) | Arg::Sub(name, about, values) => {
                (name, json!({ "type": "string", "enum": values, "description": about }))
            }
        };
        let mut schema = schema;
        // A name that says it all needs no description.
        if schema["description"] == "" {
            schema.as_object_mut().map(|s| s.shift_remove("description"));
        }
        properties.insert(name.to_string(), schema);
    }
    if brief::BRIEF.contains(&tool.name) {
        properties.insert(VERBOSE.into(), json!({ "type": "boolean", "description": "The whole answer." }));
    }
    let mut out = json!({ "type": "object" });
    if !properties.is_empty() {
        out["properties"] = Value::Object(properties);
    }
    if !tool.required.is_empty() {
        out["required"] = json!(tool.required);
    }
    out
}

/// The argument that asks for a whole answer, not a summary. It is the
/// server's, not the command's.
const VERBOSE: &str = "verbose";

/// A value as command-line text. Numbers are taken too, since agents send them.
fn text(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn texts(name: &str, value: &Value) -> Result<Vec<String>, String> {
    let items = value.as_array().ok_or_else(|| format!("`{name}` is a list of strings"))?;
    items.iter().map(|v| text(v).ok_or_else(|| format!("`{name}` is a list of strings"))).collect()
}

/// The command line a tool call comes to.
fn argv(tool: &Tool, input: &Map<String, Value>) -> Result<Vec<String>, String> {
    let known: Vec<&str> = tool
        .args
        .iter()
        .map(|a| match a {
            Arg::Pos(n, _) | Arg::PosList(n, _) | Arg::PosJson(n, _) | Arg::Opt(n, _, _) | Arg::Joined(n, _, _) | Arg::Repeated(n, _, _) | Arg::Steps(n, _, _) | Arg::Json(n, _, _) | Arg::Flag(n, _, _) | Arg::Switch(n, _, _, _) | Arg::Choice(n, _, _) | Arg::Sub(n, _, _) | Arg::Piped(n, _) => *n,
        })
        .collect();
    if let Some(unknown) = input.keys().find(|k| !known.contains(&k.as_str())) {
        return Err(format!("`{}` takes no `{unknown}`; its arguments are: {}", tool.name, known.join(", ")));
    }
    if let Some(missing) = tool.required.iter().find(|name| input.get(**name).is_none_or(Value::is_null)) {
        return Err(format!("`{}` needs `{missing}`", tool.name));
    }
    let mut out: Vec<String> = tool.command.iter().map(|s| s.to_string()).collect();
    let mut options = Vec::new();
    let mut placed = Vec::new();
    for arg in tool.args {
        match arg {
            Arg::Pos(name, _) | Arg::Choice(name, _, _) | Arg::Sub(name, _, _) => {
                let Some(value) = input.get(*name).filter(|v| !v.is_null()) else { continue };
                let value = text(value).ok_or_else(|| format!("`{name}` is a string"))?;
                if let Arg::Choice(_, _, values) | Arg::Sub(_, _, values) = arg {
                    if !values.contains(&value.as_str()) {
                        return Err(format!("`{name}` is one of: {}", values.join(", ")));
                    }
                }
                if matches!(arg, Arg::Sub(..)) {
                    // A word of the command itself; its options come after it.
                    out.push(value);
                } else {
                    placed.push(value);
                }
            }
            Arg::PosList(name, _) => {
                if let Some(value) = input.get(*name).filter(|v| !v.is_null()) {
                    placed.extend(texts(name, value)?);
                }
            }
            Arg::PosJson(name, _) => {
                if let Some(value) = input.get(*name).filter(|v| !v.is_null()) {
                    match value {
                        Value::Object(_) => placed.push(value.to_string()),
                        _ => return Err(format!("`{name}` is an object")),
                    }
                }
            }
            Arg::Opt(name, flag, _) => {
                if let Some(value) = input.get(*name).filter(|v| !v.is_null()) {
                    options.push(flag.to_string());
                    options.push(text(value).ok_or_else(|| format!("`{name}` is a string"))?);
                }
            }
            Arg::Json(name, flag, _) => {
                if let Some(value) = input.get(*name).filter(|v| !v.is_null()) {
                    options.push(flag.to_string());
                    options.push(match value {
                        Value::Object(_) => value.to_string(),
                        // A file is read by the command line, never through a tool: `@path` is not taken here.
                        Value::String(written) if !written.trim_start().starts_with('@') => written.clone(),
                        _ => return Err(format!("`{name}` is an object")),
                    });
                }
            }
            Arg::Joined(name, flag, _) => {
                if let Some(value) = input.get(*name).filter(|v| !v.is_null()) {
                    let items = texts(name, value)?;
                    if !items.is_empty() {
                        options.push(flag.to_string());
                        options.push(items.join(","));
                    }
                }
            }
            Arg::Steps(name, flag, _) => {
                if let Some(value) = input.get(*name).filter(|v| !v.is_null()) {
                    let items = value.as_array().ok_or_else(|| format!("`{name}` is a list of steps"))?;
                    for item in items {
                        options.push(flag.to_string());
                        options.push(match item {
                            Value::Object(_) => item.to_string(),
                            other => text(other).ok_or_else(|| format!("a step in `{name}` is a text or an object"))?,
                        });
                    }
                }
            }
            Arg::Repeated(name, flag, _) => {
                if let Some(value) = input.get(*name).filter(|v| !v.is_null()) {
                    for item in texts(name, value)? {
                        options.push(flag.to_string());
                        options.push(item);
                    }
                }
            }
            Arg::Flag(name, flag, _) => match input.get(*name) {
                Some(Value::Bool(true)) => options.push(flag.to_string()),
                Some(Value::Bool(false)) | Some(Value::Null) | None => {}
                Some(_) => return Err(format!("`{name}` is true or false")),
            },
            Arg::Switch(name, on, off, _) => match input.get(*name) {
                Some(Value::Bool(true)) => options.push(on.to_string()),
                Some(Value::Bool(false)) => options.push(off.to_string()),
                Some(Value::Null) | None => {}
                Some(_) => return Err(format!("`{name}` is true or false")),
            },
            Arg::Piped(name, _) => {
                if let Some(value) = input.get(*name).filter(|v| !v.is_null()) {
                    if !value.is_string() {
                        return Err(format!("`{name}` is a string"));
                    }
                }
            }
        }
    }
    if !piped(tool, input).is_empty() {
        options.push("--from-stdin".into());
    }
    out.extend(options);
    // A value in place may start with a dash; nothing after `--` is read as an option.
    if placed.iter().any(|v| v.starts_with('-')) {
        out.push("--".into());
    }
    out.extend(placed);
    Ok(out)
}

/// What a tool's command reads on its standard input: its piped strings, as
/// one JSON object, or nothing.
fn piped(tool: &Tool, input: &Map<String, Value>) -> Vec<u8> {
    let mut out = Map::new();
    for arg in tool.args {
        if let Arg::Piped(name, _) = arg {
            if let Some(value) = input.get(*name).filter(|v| v.is_string()) {
                out.insert(name.to_string(), value.clone());
            }
        }
    }
    if out.is_empty() {
        Vec::new()
    } else {
        Value::Object(out).to_string().into_bytes()
    }
}

/// Run one tool: this binary, the same command, with `--json`.
/// What a tool's command said, and whether it succeeded.
pub struct Ran {
    pub ok: bool,
    pub out: String,
    pub err: String,
}

/// Run this binary with a command line, in a project, with `--json`.
pub fn run_command(root: Option<&Path>, args: &[String]) -> Result<Ran, String> {
    run_with_input(root, args, &[])
}

/// The same, with something for the command to read on its standard input.
pub fn run_with_input(root: Option<&Path>, args: &[String], input: &[u8]) -> Result<Ran, String> {
    run_with(root, args, input, &[])
}

/// The same, with variables set for the command: what `dev` tells its own applies.
pub fn run_with(root: Option<&Path>, args: &[String], input: &[u8], vars: &[(&str, &str)]) -> Result<Ran, String> {
    let exe = std::env::current_exe().map_err(|e| format!("cannot start highlevel: {e}"))?;
    let mut command = Command::new(exe);
    if let Some(root) = root {
        command.arg("-C").arg(root);
    }
    command.envs(vars.iter().copied());
    command.arg("--json").args(args).stdout(Stdio::piped()).stderr(Stdio::piped());
    command.stdin(if input.is_empty() { Stdio::null() } else { Stdio::piped() });
    let mut child = command.spawn().map_err(|e| format!("cannot start highlevel: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        // The command reads all of it before it answers, so this cannot fill up and wait.
        let _ = stdin.write_all(input);
    }
    let output = child.wait_with_output().map_err(|e| format!("cannot start highlevel: {e}"))?;
    Ok(Ran {
        ok: output.status.success(),
        out: String::from_utf8_lossy(&output.stdout).trim().to_string(),
        err: String::from_utf8_lossy(&output.stderr).trim().to_string(),
    })
}

/// Run a tool by name: the same command, with `--json`. An unknown tool or a
/// wrong argument is the `Err`.
pub fn run(root: Option<&Path>, name: &str, input: &Map<String, Value>) -> Result<Ran, String> {
    let tool = TOOLS.iter().find(|t| t.name == name && !t.command.is_empty()).ok_or_else(|| format!("unknown tool `{name}`"))?;
    // Said to the command, so that what it keeps can say an agent asked for it.
    run_with(root, &argv(tool, input)?, &piped(tool, input), &[("HIGHLEVEL_MCP", "1")])
}

/// What one connection agreed on when it began.
struct Session {
    protocol: &'static str,
}

impl Session {
    /// Structured results came with the 2025-06-18 revision. A client of an
    /// earlier one reads a result's text alone, so the data goes there.
    fn structured(&self) -> bool {
        self.protocol >= "2025-06-18"
    }
}

/// A tool's result: a few lines of text saying what happened, and the data
/// as `structuredContent`; never the same data twice.
fn result(session: &Session, text: String, data: Option<Value>, failed: bool) -> Value {
    match data {
        Some(data) if session.structured() => {
            json!({ "content": [{ "type": "text", "text": text }], "structuredContent": data, "isError": failed })
        }
        Some(data) => json!({ "content": [{ "type": "text", "text": format!("{text}\n\n{data}") }], "isError": failed }),
        None => json!({ "content": [{ "type": "text", "text": text }], "isError": failed }),
    }
}

fn refused(message: impl Into<String>) -> Value {
    json!({ "content": [{ "type": "text", "text": message.into() }], "isError": true })
}

/// What a tool says where there is no project: the way to start one.
fn no_project(root: Option<&Path>) -> String {
    let place = match root {
        Some(root) => format!("{} has no highlevel/ folder", root.display()),
        None => "neither this folder nor any above it has a highlevel/ folder".to_string(),
    };
    format!(
        "There is no Highlevel project here: {place}. Call `init` to start one. It writes highlevel/app.json and needs nothing installed; \
then add_model, add_policy and add_resource describe the app, and `try` and `plan` show what it would do."
    )
}

fn call(root: Option<&Path>, session: &Session, tool: &Tool, input: &Map<String, Value>) -> Value {
    let mut input = input.clone();
    let mut verbose = false;
    if brief::BRIEF.contains(&tool.name) {
        match input.shift_remove(VERBOSE) {
            None | Some(Value::Null) => {}
            Some(Value::Bool(v)) => verbose = v,
            Some(_) => return refused("`verbose` is true or false"),
        }
    }
    if let Err(message) = argv(tool, &input) {
        return refused(message);
    }
    match tool.name {
        "reference" => {
            let topic = input.get("topic").and_then(text).unwrap_or_default();
            return match reference::lookup(&topic) {
                Ok(text) => result(session, text, None, false),
                Err(message) => refused(message),
            };
        }
        "init" => return init(root, session, &input),
        _ => {}
    }
    if Project::locate(root).is_err() {
        return refused(no_project(root));
    }
    let ran = match argv(tool, &input).and_then(|args| run_with_input(root, &args, &piped(tool, &input))) {
        Ok(ran) => ran,
        Err(message) => return refused(message),
    };
    let Ran { ok, out, err } = ran;
    match serde_json::from_str::<Value>(&out).ok().filter(Value::is_object) {
        // `doctor` exits with 1 while a step is to do: that is its answer, not a failure.
        Some(data) if tool.name == "doctor" && data.get("languages").is_some() => {
            let mut data = data;
            words::translate(&mut data, Some(tool));
            // A warning beside the answer, such as a state a newer Highlevel wrote.
            let text = if err.is_empty() { brief::doctor(&data) } else { format!("{}\n{err}", brief::doctor(&data)) };
            result(session, words::in_terms_of(&text, Some(tool)), Some(data), false)
        }
        Some(data) => {
            let mut data = if verbose { data } else { brief::shape(tool.name, &input, data) };
            words::translate(&mut data, Some(tool));
            let mut text = brief::headline(tool.name, ok, &data);
            if !err.is_empty() {
                text = format!("{text}\n{err}");
            }
            let mut text = words::in_terms_of(&text, Some(tool));
            // A file's difference, as it is: the file's own lines.
            if let Some(hunks) = brief::hunks(&data).filter(|_| tool.name == "diff") {
                text = format!("{text}\n{hunks}");
            }
            result(session, text, Some(data), !ok)
        }
        None => {
            let said = match (out.is_empty(), err.is_empty()) {
                (false, true) => out,
                (true, _) => err,
                (false, false) => format!("{out}\n{err}"),
            };
            result(session, words::in_terms_of(&said, Some(tool)), None, !ok)
        }
    }
}

/// Start a project where the server works: the one command an agent may
/// begin from nothing with. What `init` says is told in tool terms.
fn init(root: Option<&Path>, session: &Session, input: &Map<String, Value>) -> Value {
    if let Ok(project) = Project::locate(root) {
        if project.dir().join("app.json").is_file() {
            return refused(format!(
                "There is a project here already, at {}; the tools work on it. `status` says what is in it.",
                project.root.display()
            ));
        }
    }
    let tool = TOOLS.iter().find(|t| t.name == "init").expect("the init tool");
    let ran = match argv(tool, input).and_then(|args| run_command(root, &args)) {
        Ok(ran) => ran,
        Err(message) => return refused(message),
    };
    if !ran.ok {
        let said = if ran.err.is_empty() { ran.out } else { ran.err };
        return refused(words::in_terms_of(said.trim_start_matches("error: "), Some(tool)));
    }
    // Each command it suggests, as the tool call that makes it.
    let mut next = Vec::new();
    let lines: Vec<String> = ran
        .out
        .lines()
        .map(|line| {
            // A suggestion may say what it is for, after a wide gap: `highlevel add ui   the app's own pages`.
            let (command, about) = match line.trim_start().split_once("  ") {
                Some((command, about)) => (command, format!("   {}", about.trim())),
                None => (line.trim_start(), String::new()),
            };
            match command.strip_prefix("highlevel ").and_then(words::as_call) {
                Some(call) => {
                    next.push(call.clone());
                    format!("  {call}{about}")
                }
                None => words::in_tool_terms(line),
            }
        })
        .collect();
    let base = root.unwrap_or(Path::new("."));
    let mut created = Vec::new();
    files_under(base, &base.join(DIR), &mut created);
    created.sort();
    let text = format!("{}\n\nThe entry reference: `reference`, or the resources under highlevel://reference.", lines.join("\n").trim_end());
    result(session, text, Some(json!({ "ok": true, "created": created, "next": next })), false)
}

fn files_under(base: &Path, dir: &Path, out: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            files_under(base, &path, out);
        } else if let Ok(rel) = path.strip_prefix(base) {
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

/// Whether the tools that deploy are left out: for an agent that is not to
/// deploy on its own, as the console's is.
static NO_DEPLOY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether a tool only reads: the console lets it run while the app is being made.
pub fn reads(name: &str) -> bool {
    TOOLS.iter().any(|t| t.name == name && t.reads)
}

fn offered(tool: &Tool) -> bool {
    !(tool.name == "deploy" && NO_DEPLOY.load(std::sync::atomic::Ordering::Relaxed))
}

fn tool_list() -> Value {
    let tools: Vec<Value> = TOOLS
        .iter()
        .filter(|t| offered(t))
        .map(|t| {
            let mut tool = json!({ "name": t.name, "description": t.about, "inputSchema": schema(t) });
            // Not reading is what a client assumes when nothing is said.
            if t.reads {
                tool["annotations"] = json!({ "readOnlyHint": true });
            }
            tool
        })
        .collect();
    json!({ "tools": tools })
}

/// The project's entry files are resources too, so that an agent with no
/// file tools can read one before it writes it back.
/// The project's entries, by their path under highlevel/: `highlevel://project/models/Order.json`.
const PROJECT: &str = "highlevel://project/";

fn entries(root: Option<&Path>) -> Vec<Value> {
    let Ok(files) = Project::locate(root).and_then(|p| p.sources()) else { return Vec::new() };
    files
        .iter()
        .map(|(path, text)| {
            let title = match serde_json::from_str::<Value>(text) {
                Ok(Value::Object(e)) => format!(
                    "{} ({})",
                    e.get("name").and_then(Value::as_str).unwrap_or(path),
                    e.get("kind").and_then(Value::as_str).unwrap_or("entry")
                ),
                Ok(Value::Array(list)) => format!("{} entries", list.len()),
                _ => path.clone(),
            };
            let under = path.strip_prefix(&format!("{DIR}/")).unwrap_or(path);
            json!({ "uri": format!("{PROJECT}{under}"), "name": path, "title": title, "mimeType": "application/json", "size": text.len() })
        })
        .collect()
}

fn read_resource(root: Option<&Path>, uri: &str) -> Result<Value, Value> {
    let not_found = || error(-32002, format!("no resource `{uri}`"));
    let (text, mime) = if let Some(under) = uri.strip_prefix(PROJECT) {
        let project = Project::locate(root).map_err(|_| not_found())?;
        let rel = &format!("{DIR}/{under}");
        if !Project::is_source(rel) {
            return Err(not_found());
        }
        (project.read(rel).ok_or_else(not_found)?, "application/json")
    } else {
        (reference::read(uri).ok_or_else(not_found)?, "text/markdown")
    };
    Ok(json!({ "contents": [{ "uri": uri, "mimeType": mime, "text": text }] }))
}

fn error(code: i64, message: impl Into<String>) -> Value {
    json!({ "code": code, "message": message.into() })
}

/// The answer to one request, or the error it comes to.
fn answer(root: Option<&Path>, session: &mut Session, method: &str, params: &Value) -> Result<Value, Value> {
    match method {
        "initialize" => {
            let asked = params.get("protocolVersion").and_then(Value::as_str).unwrap_or_default();
            session.protocol = PROTOCOLS.iter().find(|p| **p == asked).copied().unwrap_or(PROTOCOLS[0]);
            Ok(json!({
                "protocolVersion": session.protocol,
                "capabilities": { "tools": { "listChanged": false }, "resources": { "listChanged": false } },
                "serverInfo": { "name": "highlevel", "title": "Highlevel", "version": env!("CARGO_PKG_VERSION") },
                "instructions": INSTRUCTIONS,
            }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(tool_list()),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or_default();
            let Some(tool) = TOOLS.iter().find(|t| t.name == name && offered(t)) else {
                return Err(error(-32602, format!("unknown tool `{name}`")));
            };
            let empty = Map::new();
            let input = match params.get("arguments") {
                None | Some(Value::Null) => &empty,
                Some(Value::Object(input)) => input,
                Some(_) => return Err(error(-32602, "`arguments` is an object")),
            };
            Ok(call(root, session, tool, input))
        }
        "resources/list" => {
            let mut list = reference::resources();
            list.extend(entries(root));
            Ok(json!({ "resources": list }))
        }
        "resources/templates/list" => Ok(json!({ "resourceTemplates": [
            {
                "uriTemplate": format!("{}/{{topic}}", reference::URI),
                "name": "reference-topic",
                "title": "Entry reference: one topic",
                "description": "One kind of entry (model), step (find, when), standard function (str.slug) or section, as the `reference` tool gives it.",
                "mimeType": "text/markdown",
            },
            {
                "uriTemplate": format!("{PROJECT}{{path}}"),
                "name": "entry-file",
                "title": "An entry file",
                "description": "One of the project's entry files, by its path under highlevel/: highlevel://project/models/Order.json is highlevel/models/Order.json. Read it before `write`.",
                "mimeType": "application/json",
            },
        ] })),
        "resources/read" => {
            let uri = params.get("uri").and_then(Value::as_str).ok_or_else(|| error(-32602, "`uri` is a string"))?;
            read_resource(root, uri)
        }
        // A client may ask for these whatever the server offers.
        "prompts/list" => Ok(json!({ "prompts": [] })),
        _ => Err(error(-32601, format!("unknown method `{method}`"))),
    }
}

/// Answer one message. A notification has no answer.
fn handle(root: Option<&Path>, session: &mut Session, message: &Value) -> Option<Value> {
    let id = message.get("id").cloned();
    let Some(method) = message.get("method").and_then(Value::as_str) else {
        // A response to something this server never asked; nothing to do.
        return id.filter(|_| message.get("result").is_none() && message.get("error").is_none()).map(|id| {
            json!({ "jsonrpc": "2.0", "id": id, "error": error(-32600, "a request needs a `method`") })
        });
    };
    let id = id?;
    let params = message.get("params").cloned().unwrap_or(Value::Null);
    Some(match answer(root, session, method, &params) {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(error) => json!({ "jsonrpc": "2.0", "id": id, "error": error }),
    })
}

/// Serve until standard input closes: one JSON-RPC message per line, each way.
pub fn serve(root: Option<&Path>, no_deploy: bool) -> u8 {
    NO_DEPLOY.store(no_deploy, std::sync::atomic::Ordering::Relaxed);
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    let mut session = Session { protocol: PROTOCOLS[0] };
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(Value::Array(batch)) => {
                let replies: Vec<Value> = batch.iter().filter_map(|m| handle(root, &mut session, m)).collect();
                (!replies.is_empty()).then_some(Value::Array(replies))
            }
            Ok(message) => handle(root, &mut session, &message),
            Err(e) => Some(json!({ "jsonrpc": "2.0", "id": null, "error": error(-32700, format!("not JSON: {e}")) })),
        };
        if let Some(reply) = reply {
            // Standard output carries the protocol and nothing else.
            if writeln!(stdout, "{reply}").and_then(|_| stdout.flush()).is_err() {
                break;
            }
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(name: &str) -> &'static Tool {
        TOOLS.iter().find(|t| t.name == name).unwrap()
    }

    fn input(value: Value) -> Map<String, Value> {
        value.as_object().cloned().unwrap()
    }

    #[test]
    fn a_tool_call_becomes_a_command_line() {
        let args = argv(tool("add_resource"), &input(json!({ "model": "Order", "fields": ["id", "total"], "filter": ["status"] }))).unwrap();
        assert_eq!(args, ["add", "resource", "--fields", "id,total", "--filter", "status", "Order"]);
        let args = argv(tool("add_resource"), &input(json!({ "model": "Order", "ask": ["total"] }))).unwrap();
        assert_eq!(args, ["add", "resource", "--ask", "total", "Order"]);
        let args = argv(tool("add_resource"), &input(json!({ "model": "Order", "fields": ["-note", "+gift"] }))).unwrap();
        assert_eq!(args, ["add", "resource", "--fields", "-note,+gift", "Order"]);
        // A field goes where the console's form puts it unless told otherwise.
        assert_eq!(argv(tool("add_field"), &input(json!({ "model": "Order", "field": "gift:boolean" }))).unwrap(), ["add", "field", "Order", "gift:boolean"]);
        let args = argv(tool("add_field"), &input(json!({ "model": "Order", "field": "gift:boolean", "show": false, "ask": true }))).unwrap();
        assert_eq!(args, ["add", "field", "--no-show", "--ask", "Order", "gift:boolean"]);
        let args = argv(tool("add_job"), &input(json!({ "name": "Send", "params": ["order:Order"], "steps": ["a(order)", "b()"], "sync": true, "timeout": 30 }))).unwrap();
        assert_eq!(args, ["add", "job", "--param", "order:Order", "--do", "a(order)", "--do", "b()", "--sync", "--timeout", "30", "Send"]);
        let args = argv(tool("add_action"), &input(json!({ "name": "Pay", "returns": "Order", "steps": ["a(order)", {"return": "$order"}] }))).unwrap();
        assert_eq!(args, ["add", "action", "--returns", "Order", "--do", "a(order)", "--do", "{\"return\":\"$order\"}", "Pay"]);
        let args = argv(tool("remove"), &input(json!({ "what": "field", "names": ["Order", "note"] }))).unwrap();
        assert_eq!(args, ["remove", "field", "Order", "note"]);
        let args = argv(tool("remove"), &input(json!({ "what": "resource", "names": ["Order"], "api": "v2" }))).unwrap();
        assert_eq!(args, ["remove", "resource", "--api", "v2", "Order"]);
        let args = argv(tool("add_hook"), &input(json!({ "model": "Order", "on": "created", "job": "SendReceipt", "sync": true }))).unwrap();
        assert_eq!(args, ["add", "hook", "--sync", "Order", "created", "SendReceipt"]);
        assert_eq!(argv(tool("apply"), &input(json!({ "allow_breaking": false }))).unwrap(), ["apply"]);
        let args = argv(tool("add_term"), &input(json!({ "term": "Order.total", "text": "- what the customer pays" }))).unwrap();
        assert_eq!(args, ["add", "term", "--", "Order.total", "- what the customer pays"]);
        let args = argv(tool("add_block"), &input(json!({ "page": "Overview", "block": {"type": "stat", "model": "Order"}, "into": "stats" }))).unwrap();
        assert_eq!(args, ["add", "block", "--into", "stats", "Overview", "{\"type\":\"stat\",\"model\":\"Order\"}"]);
        assert_eq!(argv(tool("add_block"), &input(json!({ "page": "Overview", "block": "stat" }))).unwrap_err(), "`block` is an object");
        let args = argv(tool("change_block"), &input(json!({ "page": "Overview", "id": "sales", "props": ["kind=line", "range=90d"] }))).unwrap();
        assert_eq!(args, ["change", "block", "Overview", "sales", "kind=line", "range=90d"]);
        let args = argv(tool("change_block"), &input(json!({ "page": "Overview", "id": "goal", "last": true }))).unwrap();
        assert_eq!(args, ["change", "block", "--last", "Overview", "goal"]);
        let args = argv(tool("page_data"), &input(json!({ "name": "Order.list", "range": "90d", "query": {"records": {"search": "ada"}} }))).unwrap();
        assert_eq!(args, ["page", "data", "--range", "90d", "--query", "{\"records\":{\"search\":\"ada\"}}", "Order.list"]);
        let args = argv(tool("remove"), &input(json!({ "what": "block", "names": ["Overview", "sales"] }))).unwrap();
        assert_eq!(args, ["remove", "block", "Overview", "sales"]);
        let args = argv(tool("ui_nav"), &input(json!({ "layout": "header", "groups": false }))).unwrap();
        assert_eq!(args, ["ui", "nav", "--no-groups", "header"]);
        let args = argv(tool("ui_nav"), &input(json!({ "bottom": ["domain:Analytics", "Overview"], "top": ["Order"] }))).unwrap();
        assert_eq!(args, ["ui", "nav", "--bottom", "domain:Analytics", "--bottom", "Overview", "--top", "Order"]);
        let args = argv(tool("ui_appearance"), &input(json!({ "dark": true, "toggle": false, "default": "dark" }))).unwrap();
        assert_eq!(args, ["ui", "appearance", "--default", "dark", "--dark", "--no-toggle"]);
        assert_eq!(argv(tool("ui_appearance"), &input(json!({}))).unwrap(), ["ui", "appearance"]);
        let args = argv(tool("ui_shape"), &input(json!({ "radius": "8px", "density": "compact", "shadows": "flat" }))).unwrap();
        assert_eq!(args, ["ui", "shape", "--radius", "8px", "--density", "compact", "--shadows", "flat"]);
        // An image goes on standard input: a command line cannot hold a large one.
        let call = input(json!({ "letters": "S", "tile": false, "image": "data:image/svg+xml,x" }));
        assert_eq!(argv(tool("ui_brand"), &call).unwrap(), ["ui", "brand", "--letters", "S", "--no-tile", "--from-stdin"]);
        assert_eq!(String::from_utf8(piped(tool("ui_brand"), &call)).unwrap(), r#"{"image":"data:image/svg+xml,x"}"#);
        assert!(piped(tool("ui_brand"), &input(json!({ "letters": "S" }))).is_empty());
        // An icon of the app's own comes the same way.
        let call = input(json!({ "add": "Ledger", "data": "data:image/svg+xml,x" }));
        assert_eq!(argv(tool("ui_icon"), &call).unwrap(), ["ui", "icon", "--add", "Ledger", "--from-stdin"]);
        assert_eq!(String::from_utf8(piped(tool("ui_icon"), &call)).unwrap(), r#"{"data":"data:image/svg+xml,x"}"#);
        assert_eq!(argv(tool("ui_icon"), &input(json!({ "slot": "Order.pay", "reset": true }))).unwrap(), ["ui", "icon", "--reset", "Order.pay"]);
        assert_eq!(argv(tool("ui_icon"), &input(json!({}))).unwrap(), ["ui", "icon"]);
    }

    #[test]
    fn a_wrong_call_is_explained() {
        assert_eq!(argv(tool("add_field"), &input(json!({ "model": "Order" }))).unwrap_err(), "`add_field` needs `field`");
        assert!(argv(tool("check"), &input(json!({ "force": true }))).unwrap_err().contains("takes no `force`"));
        assert!(argv(tool("rename"), &input(json!({ "what": "table", "names": [] }))).unwrap_err().contains("one of: model, field, job, native, action, notification"));
    }

    #[test]
    fn every_tool_has_a_schema_and_a_unique_name() {
        let mut names: Vec<&str> = TOOLS.iter().map(|t| t.name).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), TOOLS.len());
        for t in TOOLS {
            let s = schema(t);
            for name in t.required {
                assert!(s["properties"].get(*name).is_some(), "{}: {name}", t.name);
            }
        }
    }

    #[test]
    fn the_handshake_and_the_tool_list() {
        let mut session = Session { protocol: PROTOCOLS[0] };
        let hello = handle(None, &mut session, &json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18" } })).unwrap();
        assert_eq!(hello["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(session.protocol, "2025-06-18");
        assert_eq!(hello["result"]["serverInfo"]["name"], "highlevel");
        assert!(hello["result"]["capabilities"]["resources"].is_object());
        // The rules that matter come first, one to a line.
        let instructions = hello["result"]["instructions"].as_str().unwrap();
        assert!(instructions.lines().nth(1).unwrap().starts_with("1. "), "{instructions}");
        assert!(instructions.len() < 1200, "{}", instructions.len());
        // A notification is never answered.
        assert!(handle(None, &mut session, &json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
        let list = handle(None, &mut session, &json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" })).unwrap();
        assert_eq!(list["result"]["tools"].as_array().unwrap().len(), TOOLS.len());
        // What every agent pays once, kept in bounds: 35 kB, 1 kB more for
        // the three deploy tools, which the console's own agent is not given,
        // and 1 kB for the two that list and add modules.
        assert!(list["result"].to_string().len() < 37_000, "tools/list is {} bytes", list["result"].to_string().len());
        let tools = list["result"]["tools"].as_array().unwrap();
        let named = |name: &str| tools.iter().find(|t| t["name"] == name).unwrap().clone();
        assert_eq!(named("status")["inputSchema"]["properties"]["verbose"]["type"], "boolean");
        assert!(named("check")["inputSchema"]["properties"].get("verbose").is_none());
        assert!(named("add_model")["annotations"].is_null() && named("check")["annotations"]["readOnlyHint"] == true);
        let unknown = handle(None, &mut session, &json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "nope" } })).unwrap();
        assert_eq!(unknown["error"]["code"], -32602);
    }

    #[test]
    fn with_no_project_the_answer_is_init() {
        let empty = std::env::temp_dir().join(format!("highlevel-mcp-empty-{}", std::process::id()));
        std::fs::create_dir_all(&empty).unwrap();
        let session = Session { protocol: PROTOCOLS[0] };
        let said = call(Some(&empty), &session, tool("status"), &Map::new());
        assert_eq!(said["isError"], true);
        let text = said["content"][0]["text"].as_str().unwrap();
        assert!(text.contains("has no highlevel/ folder. Call `init` to start one."), "{text}");
        assert!(!text.contains("highlevel init"), "{text}");
        // `verbose` belongs to the tools whose answers are summarised.
        let said = call(Some(&empty), &session, tool("check"), &input(json!({ "verbose": true })));
        assert!(said["content"][0]["text"].as_str().unwrap().contains("takes no `verbose`"), "{said}");
        // The reference needs no project.
        let said = call(Some(&empty), &session, tool("reference"), &input(json!({ "topic": "find" })));
        assert_eq!(said["isError"], false);
        assert!(said["content"][0]["text"].as_str().unwrap().starts_with("## The `find` step"));
        assert!(said.get("structuredContent").is_none());
        let _ = std::fs::remove_dir_all(&empty);
    }

    #[test]
    fn the_reference_is_a_resource() {
        let mut session = Session { protocol: PROTOCOLS[0] };
        let none = Some(Path::new("/nonexistent-highlevel-project"));
        let list = handle(none, &mut session, &json!({ "jsonrpc": "2.0", "id": 1, "method": "resources/list" })).unwrap();
        let resources = list["result"]["resources"].as_array().unwrap();
        assert!(resources.iter().any(|r| r["uri"] == "highlevel://reference/steps" && r["mimeType"] == "text/markdown"));
        let read = handle(none, &mut session, &json!({ "jsonrpc": "2.0", "id": 2, "method": "resources/read", "params": { "uri": "highlevel://reference/policy" } })).unwrap();
        assert!(read["result"]["contents"][0]["text"].as_str().unwrap().starts_with("## policy"));
        let missing = handle(none, &mut session, &json!({ "jsonrpc": "2.0", "id": 3, "method": "resources/read", "params": { "uri": "highlevel://project/../etc/passwd" } })).unwrap();
        assert_eq!(missing["error"]["code"], -32002);
        let templates = handle(none, &mut session, &json!({ "jsonrpc": "2.0", "id": 4, "method": "resources/templates/list" })).unwrap();
        assert_eq!(templates["result"]["resourceTemplates"][0]["uriTemplate"], "highlevel://reference/{topic}");
    }

    #[test]
    fn an_older_client_reads_the_data_in_the_text() {
        let old = Session { protocol: "2025-03-26" };
        let data = json!({ "ok": true, "routes": [] });
        let said = result(&old, "0 routes".into(), Some(data.clone()), false);
        assert!(said.get("structuredContent").is_none());
        assert_eq!(said["content"][0]["text"], format!("0 routes\n\n{data}"));
        let new = Session { protocol: "2025-11-25" };
        let said = result(&new, "0 routes".into(), Some(data.clone()), false);
        assert_eq!((said["content"][0]["text"].as_str(), &said["structuredContent"]), (Some("0 routes"), &data));
    }
}
