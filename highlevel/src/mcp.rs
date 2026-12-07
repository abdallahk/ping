//! `highlevel mcp`: the operations, served to coding agents over the Model
//! Context Protocol on standard input and output.
//!
//! Each tool is one CLI command. A call runs this same binary with `--json`,
//! so an agent gets exactly what the command line gives: the same checks,
//! the same refusals, the same output.

use serde_json::{json, Map, Value};
use std::io::{BufRead, Write};
use std::path::Path;
use std::process::{Command, Stdio};

/// Protocol revisions this server speaks, newest first.
const PROTOCOLS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

const INSTRUCTIONS: &str = "Highlevel keeps an app as JSON entries in the project's `highlevel/` folder and writes ordinary Laravel code from them. \
Never edit generated files; change the entries. Use the add_*, remove, rename and change_field tools, or edit the JSON files and run `format`. \
After any change: `check` reports every problem with the file and place, `plan` shows what `apply` would write, and `apply` writes it. \
`apply` refuses changes that lose data or break API clients unless the matching allow flag is set; ask the user before setting one. \
`status`, `diff`, `routes`, `registry`, `functions`, `openapi`, `ui_show` and `ui_export` only read. \
The app's own pages sit on the shadcn Laravel starter kit: `add_ui` turns them on, and `ui_token`, `ui_import` and `ui_icon` tweak their design tokens and icons. \
`try` plays an endpoint, a job, an action or an event against sample records and changes nothing: use it to see that the logic does what was meant. \
Pages are made of components (`components` lists them): every model the pages' API serves has a list, a create and a record page with default blocks, and custom pages hold whatever blocks they are given. `page_show` gives a page's blocks and their ids, `add_page`, `add_block`, `change_block` and `remove` change them, and `page_data` shows what each block would read from sample records.";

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

const FIELD: &str = "A field as name:type, then any rules, then an optional default: `sku:text:unique`, `quantity:integer:min(1)=1`, `status:enum(draft,paid)=draft`. Types: text, longtext, richtext (formatted, cleaned when stored), email, integer, decimal, money, boolean, date, datetime, enum(a,b), tags or tags(a,b), keyvalue, file, image. A `?` after the type makes the field optional: `note:text?`. A capitalised type is a relation: `customer:Customer` belongs to one, `items:OrderItem[]` has many. Rules: unique, min(n), max(n), accept(pdf,docx). For tags, min and max count them; for a file or image, max is its size in kilobytes and accept lists its extensions. A file field needs `storage` among the app's primitives.";

const FIELD_OR_ENTRY: &str = "A field as name:type, then any rules, then an optional default: `sku:text:unique`, `quantity:integer:min(1)=1`, `status:enum(draft,paid)=draft`. Or the field as its entry, a JSON object in a string: {\"name\": \"note\", \"type\": \"text\", \"optional\": true}. Types: text, longtext, richtext (formatted, cleaned when stored), email, integer, decimal, money, boolean, date, datetime, enum(a,b), tags or tags(a,b), keyvalue, file, image. A `?` after the type makes the field optional: `note:text?`. A capitalised type is a relation: `customer:Customer` belongs to one, `items:OrderItem[]` has many. Rules: unique, min(n), max(n), accept(pdf,docx). For tags, min and max count them; for a file or image, max is its size in kilobytes and accept lists its extensions. A file field turns on the app's `storage` when it has none.";

const STEPS: &str = "Steps in order. A call can be written short: `fn(arg)`, `result = fn(arg)`, `fn(arg) when result`. Any step can be given as an object, as it is stored: {\"find\": \"Order\", \"id\": \"$id\", \"as\": \"order\"}, {\"if\": \"$order.paid\", \"then\": [...], \"else\": [...]}, {\"each\": \"$orders\", \"as\": \"order\", \"do\": [...]}, {\"update\": \"$order\", \"set\": {...}}, {\"return\": \"$order\"}. Verbs: call, if, each, find, first, query, count, sum, avg, min, max, create, update, delete, dispatch, notify, return, stop, fail. See the `functions` tool for what `call` can name.";

const TOOLS: &[Tool] = &[
    Tool { name: "check", about: "Check the app's entries and report every problem, each with its file, the place inside the entry and a suggested fix.", command: &["check"], args: &[], required: &[], reads: true },
    Tool { name: "status", about: "What is built, what can be generated and what is pending: models, APIs, native functions, the Laravel app around them.", command: &["status"], args: &[], required: &[], reads: true },
    Tool { name: "plan", about: "What `apply` would change, without changing anything: files, schema changes, API changes and which of them need consent.", command: &["plan"], args: &[], required: &[], reads: true },
    Tool {
        name: "apply",
        about: "Generate the code, migrations and state from the entries. Refuses changes that lose data or break API clients unless allowed.",
        command: &["apply"],
        args: &[
            Arg::Flag("allow_destructive", "--allow-destructive", "Allow changes that drop tables or columns, or narrow a column."),
            Arg::Flag("allow_breaking", "--allow-breaking", "Allow API changes that would break existing clients."),
            Arg::Flag("allow_stubs", "--allow-stubs", "Generate although some native functions are still stubs."),
        ],
        required: &[],
        reads: false,
    },
    Tool {
        name: "diff",
        about: "How the entries differ from the app as last applied, entry by entry. Given a `file` Highlevel writes, how that file differs from what Highlevel writes: a hand edit that blocks `apply`, or an ejected file Highlevel would now write otherwise (`-` lines are Highlevel's, `+` lines the file's).",
        command: &["diff"],
        args: &[Arg::Pos("file", "A file Highlevel writes, such as one `apply` refused to overwrite.")],
        required: &[],
        reads: true,
    },
    Tool {
        name: "eject",
        about: "Take generated files out of Highlevel's hands, for code that cannot be said in the entries: it stops writing them, their header goes, and `plan` notes when what it would write for them changes. Prefer the class of the developer's own beside each generated one (models, policies, requests, resources) and the `custom` page block: neither needs ejecting. With `all` and `yes`, leave Highlevel altogether.",
        command: &["eject"],
        args: &[
            Arg::Pos("target", "A file Highlevel writes (`routes/highlevel/api_v1.php`), or an entry as the registry names it (`models/Order`), for every file written from it."),
            Arg::Flag("all", "--all", "Every file, and highlevel/state with them: the app leaves Highlevel. Needs `yes`."),
            Arg::Flag("yes", "--yes", "Go ahead with `all`. Only when the person has asked to leave Highlevel."),
            Arg::Flag("base", "--base", "Eject the generated base under a class of the developer's own too. Without it such a base is refused: ejected, it no longer follows the entries, so a field renamed or removed later leaves the model reaching for a column that is gone. Only when the person has asked for it."),
        ],
        required: &[],
        reads: false,
    },
    Tool { name: "routes", about: "Every API endpoint: method, path, model, operation, who is allowed, the fields it shows, its filters and sorts.", command: &["routes"], args: &[], required: &[], reads: true },
    Tool {
        name: "try",
        about: "Dry-run one way into the app and see what happens, without touching anything: no database, no queue, no mail, no PHP. Plays an endpoint, a job, an action, a record's event, a command or the scheduler from the entries, against sample records held in memory (three of each model; a user per role and one with none). Reports every check and step in order (`trace`), the answer (`outcome`: the status and body an endpoint would give), what would have been written, sent, queued and logged (`effects`), what was stood in for (`pretended`), and the records before (`scenario.records`) and after (`records`). Use it after changing steps, policies or inputs to see that they do what was meant.",
        command: &["try"],
        args: &[
            Arg::Pos("entry", "What to try: `POST /api/v1/orders/1/pay` (a method and a path, with a query if any), `job <Name>`, `action <Name>`, `event <Name> <id>`, `command <name>` or `command <name> --queue` (a console command, by the name artisan knows it by), or `schedule` (the tasks due at `now`, each run)."),
            Arg::Opt("as", "--as", "Who is calling: `guest`, a user's id, or a role. Left out, the first user the policy lets in."),
            Arg::Json("data", "--data", "What is sent: the body of the request, its query, or the arguments of the job or action by name. Left out, values that fit are sent."),
            Arg::Json("records", "--records", "The records to start from, by model, in place of the sample ones: {\"Order\": [{\"id\": 1, \"status\": \"paid\", \"customer\": 1}]}. A relation is given as the id it points to."),
            Arg::Json("pretend", "--pretend", "What a function that cannot run in a dry run returns, by its name: {\"prune_drafts\": 4}. That is every native function, and cache.get, http.get, http.post, storage.get and storage.exists."),
            Arg::Opt("now", "--now", "The moment it is played at: 2026-03-14 or `2026-03-14 09:30`. Left out, now."),
        ],
        required: &["entry"],
        reads: true,
    },
    Tool { name: "openapi", about: "The OpenAPI 3.1 document of an API version, as the entries define it now.", command: &["openapi"], args: &[Arg::Opt("api", "--api", "The API version, such as v1.")], required: &[], reads: true },
    Tool {
        name: "registry",
        about: "List a registry of the app manifest with the files written from each entry. Without a name, every registry and its size.",
        command: &["registry"],
        args: &[Arg::Pos("name", "models, observers, policies, events, listeners, jobs, commands, notifications, services, actions, middleware, requests, resources, controllers, routes or schedules.")],
        required: &[],
        reads: true,
    },
    Tool { name: "functions", about: "The function library: everything a step can call. The standard functions, the app's native ones and its actions, each with parameters, what it returns and what it is for.", command: &["functions"], args: &[Arg::Pos("prefix", "Only functions whose name starts with this, such as `str`.")], required: &[], reads: true },
    Tool {
        name: "fn_test",
        about: "Play the tests written with the app's actions and say which pass. Each test is a dry run of the action from given arguments and records, held against what it expects: what it gives back or the message it refuses with, the records as they are left, the notifications it sends and the jobs it starts. Nothing is touched and no PHP is run. `functions` lists each action with its tests; `untested` names the actions that have none. Run it after changing an action's steps.",
        command: &["fn", "test"],
        args: &[Arg::Pos("name", "Only the tests of this action.")],
        required: &[],
        reads: true,
    },
    Tool {
        name: "fn_call",
        about: "Call one function with arguments and see what it gives back: a standard function (`str.slug`), a native one, or an action. A dry run, as `try` is: an action reports its steps and effects in the same shape. Use it to learn what a function does before writing a step that calls it.",
        command: &["fn", "call"],
        args: &[
            Arg::Pos("name", "The function: `num.round`, `prune_drafts`, `PayOrder`."),
            Arg::PosList("args", "Its arguments, in order, each as text: JSON when it is JSON (`2`, `true`, `[1, 2]`), text otherwise. A record is its id."),
            Arg::Opt("as", "--as", "Who is calling: `guest`, a user's id, or a role."),
            Arg::Json("data", "--data", "The arguments by name, in place of giving them in order."),
            Arg::Json("records", "--records", "The records to start from, by model, in place of the sample ones."),
            Arg::Json("pretend", "--pretend", "What a function that cannot run in a dry run returns, by its name."),
            Arg::Opt("now", "--now", "The moment it is played at: 2026-03-14 or `2026-03-14 09:30`."),
        ],
        required: &["name"],
        reads: true,
    },
    Tool { name: "schedule_list", about: "Every schedule: its cadence, the job it runs and how.", command: &["schedule", "list"], args: &[], required: &[], reads: true },
    Tool {
        name: "schedule_run",
        about: "Run a job that takes no parameters once, now, in the app as last applied. Needs PHP and the Laravel app.",
        command: &["schedule", "run"],
        args: &[Arg::Pos("job", "The job."), Arg::Flag("queue", "--queue", "Hand the job to the queue workers instead of running it here.")],
        required: &["job"],
        reads: false,
    },
    Tool { name: "format", about: "Rewrite the entry files in the standard layout, changing nothing they say. Run it after editing entries by hand.", command: &["format"], args: &[], required: &[], reads: false },
    Tool {
        name: "add_model",
        about: "Add a model.",
        command: &["add", "model"],
        args: &[Arg::Pos("name", "The model's name, capitalised: Order."), Arg::PosList("fields", FIELD), Arg::Opt("domain", "--domain", "File the model under a domain, such as Sales.")],
        required: &["name"],
        reads: false,
    },
    Tool {
        name: "add_field",
        about: "Add a field to a model. As the console's Add field form does, it is also shown in the model's responses (and so its table) and asked for in its create and update requests (and so its forms), in every API that serves the model; the answer says which entries it reached.",
        command: &["add", "field"],
        args: &[
            Arg::Pos("model", "The model."),
            Arg::Pos("field", FIELD_OR_ENTRY),
            Arg::Switch("show", "--show", "--no-show", "Show it in the responses and the table. Default true."),
            Arg::Switch("ask", "--ask", "--no-ask", "Ask for it in the requests and the forms. Default true."),
        ],
        required: &["model", "field"],
        reads: false,
    },
    Tool {
        name: "add_policy",
        about: "Say who may do what with a model, or add rules to its policy.",
        command: &["add", "policy"],
        args: &[Arg::Pos("model", "The model."), Arg::PosList("rules", "Rules as operations=who: `list,show=authenticated`, `delete=role:admin`, `update=owner:owner,role:admin`. Operations: list, show, create, update, delete. Who: public, authenticated, role:<name>, owner:<field>.")],
        required: &["model", "rules"],
        reads: false,
    },
    Tool {
        name: "add_api",
        about: "Add an API version, or change how an existing one is signed in to.",
        command: &["add", "api"],
        args: &[
            Arg::Pos("version", "The version: v1, v2, …"),
            Arg::Opt("auth", "--auth", "token (the default) or none."),
            Arg::Flag("register", "--register", "Let anyone create an account at auth/register."),
            Arg::Flag("no_register", "--no-register", "Close auth/register again."),
        ],
        required: &["version"],
        reads: false,
    },
    Tool {
        name: "add_resource",
        about: "Expose a model through the API: its requests, its resource and its controller. Every operation exposed needs a rule in the model's policy first (add_policy). For a model the API serves already, it changes them: each list given takes the place of the one it has.",
        command: &["add", "resource"],
        args: &[
            Arg::Pos("model", "The model."),
            Arg::Opt("api", "--api", "The API version (default v1)."),
            Arg::Joined("fields", "--fields", "Fields a response shows, and so the table (default: id and every stored field). `customer.name` reaches into a relation."),
            Arg::Joined("ask", "--ask", "Fields the create and update requests take, and so the forms (default: every field that can be written)."),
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
        args: &[Arg::Pos("model", "The model."), Arg::PosList("fields", "The text fields a search looks in."), Arg::Opt("engine", "--engine", "database, collection or meilisearch.")],
        required: &["model", "fields"],
        reads: false,
    },
    Tool {
        name: "add_native",
        about: "Declare a native function, written by hand in highlevel/native/, and reserve its name with a stub.",
        command: &["add", "native"],
        args: &[
            Arg::Pos("name", "The function's name, lowercase with underscores."),
            Arg::Repeated("params", "--param", "Parameters as name:type."),
            Arg::Opt("returns", "--returns", "The return type."),
            Arg::Joined("uses", "--uses", "Primitives the function needs: http, mail, storage, …"),
        ],
        required: &["name"],
        reads: false,
    },
    Tool {
        name: "add_job",
        about: "Add a job: steps that run on a queue worker, or in place with sync. A job gives nothing back; for steps that are called and return something, add an action.",
        command: &["add", "job"],
        args: &[
            Arg::Pos("name", "The job's name, capitalised: SendReceipt."),
            Arg::Repeated("params", "--param", "Parameters as name:type."),
            Arg::Steps("steps", "--do", STEPS),
            Arg::Flag("sync", "--sync", "Run in the calling process (needs a timeout)."),
            Arg::Opt("timeout", "--timeout", "Seconds before the job is stopped."),
            Arg::Opt("queue", "--queue", "The queue to run on."),
            Arg::Opt("retries", "--retries", "Times to retry after a failure."),
            Arg::Opt("domain", "--domain", "File the job under a domain."),
        ],
        required: &["name"],
        reads: false,
    },
    Tool {
        name: "add_action",
        about: "Add an action: steps that other steps call by name and that an endpoint can serve. It can take parameters and give something back. What it writes is kept in one database transaction.",
        command: &["add", "action"],
        args: &[
            Arg::Pos("name", "The action's name, capitalised: PayOrder."),
            Arg::Repeated("params", "--param", "Parameters as name:type. `Order[]` is a list, `text?` may be nothing."),
            Arg::Opt("returns", "--returns", "What it gives back: `Order`, `Order[]`, `decimal`, `Order?`."),
            Arg::Steps("steps", "--do", STEPS),
            Arg::Flag("no_transaction", "--no-transaction", "Do not keep its writes in one database transaction."),
            Arg::Opt("domain", "--domain", "File the action under a domain."),
        ],
        required: &["name"],
        reads: false,
    },
    Tool {
        name: "add_notification",
        about: "Add a notification: a message a `notify` step sends to a user, or to a record that has an email address. Texts can put values in: `Order {order.number}`; `recipient` is who it is sent to.",
        command: &["add", "notification"],
        args: &[
            Arg::Pos("name", "The notification's name, capitalised: OrderShipped."),
            Arg::Opt("to", "--to", "The model it is sent to (default User)."),
            Arg::Repeated("params", "--param", "Parameters as name:type."),
            Arg::Joined("via", "--via", "How it is sent: mail (the default), database."),
            Arg::Opt("subject", "--subject", "The mail's subject."),
            Arg::Repeated("lines", "--line", "The lines of the mail's text, in order."),
            Arg::Opt("action_text", "--action-text", "The text of a button under the lines."),
            Arg::Opt("action_url", "--action-url", "Where the button leads."),
            Arg::Repeated("data", "--data", "What is kept with a stored notification, as key=value: `order_id=order.id`."),
            Arg::Opt("notice_title", "--notice-title", "The title the app's bell shows of a stored one (default: the subject)."),
            Arg::Opt("notice_body", "--notice-body", "The line or two under it (default: the mail's lines)."),
            Arg::Opt("notice_url", "--notice-url", "Where it leads (default: the button's link, else the page of the record it is given)."),
            Arg::Opt("tone", "--tone", "Its tone in the bell: info, success, warning or danger."),
            Arg::Flag("queued", "--queued", "Send it from a queue worker."),
            Arg::Opt("domain", "--domain", "File the notification under a domain."),
        ],
        required: &["name"],
        reads: false,
    },
    Tool {
        name: "add_endpoint",
        about: "Serve an action from a model's API, beside list, show, create, update and delete: `POST /orders/{id}/pay`. On a record the action is given the record as its first parameter; its other parameters are what the caller sends; what it returns is the answer.",
        command: &["add", "endpoint"],
        args: &[
            Arg::Pos("model", "The model whose controller serves it."),
            Arg::Pos("name", "The endpoint's name, lowercase with underscores: pay, mark_shipped."),
            Arg::Pos("action", "The action it runs."),
            Arg::Opt("api", "--api", "The API version (default v1)."),
            Arg::Opt("method", "--method", "The HTTP method: get, post (the default), put, patch or delete."),
            Arg::Flag("collection", "--collection", "Serve it on the collection (/orders/summary) instead of on one record."),
            Arg::Opt("allow", "--allow", "Who may call it: public, authenticated, role:<name>, owner:<field>; several separated by commas. An endpoint needs a rule to be served."),
        ],
        required: &["model", "name", "action"],
        reads: false,
    },
    Tool {
        name: "add_hook",
        about: "Start a job when a record is created, updated or deleted.",
        command: &["add", "hook"],
        args: &[Arg::Pos("model", "The model."), Arg::Choice("on", "The moment.", &["created", "updated", "deleted"]), Arg::Pos("job", "The job; it takes the record as its one parameter."), Arg::Flag("sync", "--sync", "Run the job in place.")],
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
        about: "Turn on the app's own pages, drawn on top of the shadcn Laravel starter kit (php-react): a list, a form to create and a record page per model of an API, with its endpoints as buttons. Or change the kit, API or path of pages there are. The app must be made from the kit.",
        command: &["add", "ui"],
        args: &[
            Arg::Opt("kit", "--kit", "The kit: react (vue and svelte are planned)."),
            Arg::Opt("api", "--api", "The API whose controllers, requests and resources the pages use (default: the first)."),
            Arg::Opt("prefix", "--prefix", "A path to serve the pages under, such as admin; `/` for none."),
        ],
        required: &[],
        reads: false,
    },
    Tool { name: "ui_show", about: "The app's pages (model, path, which pages and endpoints, icon) and every design token: its value, the kit's value, and whether the app sets it.", command: &["ui", "show"], args: &[], required: &[], reads: true },
    Tool {
        name: "ui_token",
        about: "Set a design token over the kit's, or give it back to the kit. Tokens are named as shadcn names them, without `--`: background, foreground, primary, primary-foreground, secondary, muted, accent, destructive, border, input, ring, chart-1…5, sidebar, sidebar-primary, radius, font-sans, … A light token changes light mode only and a dark one dark mode only; a theme token holds in both.",
        command: &["ui", "token"],
        args: &[
            Arg::Pos("name", "The token, such as primary or radius."),
            Arg::Pos("value", "Any CSS value: oklch(0.55 0.22 263), #2563eb, 0.5rem, 'Inter', sans-serif. Left out with `reset`."),
            Arg::Opt("mode", "--mode", "light (the default), dark, or theme (fonts and other tokens that hold in both modes)."),
            Arg::Flag("reset", "--reset", "Give the token back to the kit."),
        ],
        required: &["name"],
        reads: false,
    },
    Tool {
        name: "ui_import",
        about: "Bring in a theme made for shadcn, such as one from tweakcn or ui.shadcn.com/themes: a registry item of type registry:theme, or its cssVars ({theme, light, dark}). What says the same as the kit is left out. It takes the place of the tokens there are, unless `merge`.",
        command: &["ui", "import"],
        args: &[Arg::Json("theme", "--theme", "The theme: a registry item or its cssVars."), Arg::Flag("merge", "--merge", "Keep the tokens there are and lay the theme's over them.")],
        required: &["theme"],
        reads: false,
    },
    Tool { name: "ui_export", about: "The design tokens as a shadcn registry item (registry:theme), whole, for `npx shadcn add` in another project.", command: &["ui", "export"], args: &[], required: &[], reads: true },
    Tool {
        name: "ui_icon",
        about: "The icon a model has in the sidebar: a lucide-react name, such as Receipt.",
        command: &["ui", "icon"],
        args: &[Arg::Pos("model", "The model."), Arg::Pos("icon", "The icon's name, in PascalCase. Left out with `reset`."), Arg::Flag("reset", "--reset", "Go back to the default icon.")],
        required: &["model"],
        reads: false,
    },
    Tool {
        name: "ui_nav",
        about: "How the app is navigated: a sidebar down the side (vertical) or a header across the top (horizontal); the starter kit has both layouts. The sidebar's `variant` and `collapsible` are shadcn's own. Leave out what stays as it is; with nothing given it says how the app is navigated.",
        command: &["ui", "nav"],
        args: &[
            Arg::Choice("layout", "sidebar (vertical) or header (horizontal).", &["sidebar", "header"]),
            Arg::Opt("variant", "--variant", "How the sidebar sits beside the page: inset, sidebar or floating."),
            Arg::Opt("collapsible", "--collapsible", "What the sidebar does when closed: icon (shrinks to its icons), offcanvas (slides away) or none (stays open)."),
            Arg::Switch("groups", "--groups", "--no-groups", "true: a heading for each domain in the sidebar and a menu for each in the header. false: every page a link of its own."),
        ],
        required: &[],
        reads: false,
    },
    Tool {
        name: "ui_appearance",
        about: "Light and dark: whether the app has a dark mode, a switch between the modes in the navigation, and what a first visit gets. Without a dark mode the app is light whatever the visitor's system prefers, and Settings has no Appearance page. Leave out what stays as it is; with nothing given it says how the app is set.",
        command: &["ui", "appearance"],
        args: &[
            Arg::Opt("default", "--default", "What a visitor sees before choosing: system, light or dark."),
            Arg::Switch("dark", "--dark", "--no-dark", "Whether the app has a dark mode."),
            Arg::Switch("toggle", "--toggle", "--no-toggle", "Whether the navigation has a switch between light, dark and system."),
        ],
        required: &[],
        reads: false,
    },
    Tool {
        name: "ui_shape",
        about: "The shape of the pages: how round the corners are, how close things sit, and how shadows fall. All three are design tokens: `radius`, Tailwind's `spacing` (the step `p-4`, `gap-4` and `h-9` are counted in) and its shadows, in light and dark. Leave out what stays as it is; with nothing given it says what the shape is.",
        command: &["ui", "shape"],
        args: &[
            Arg::Opt("radius", "--radius", "How round the corners are: a length such as `0.5rem` or `8px`. The kit's is 0.625rem; 0 is square."),
            Arg::Opt("density", "--density", "How close things sit: compact (0.9), default, comfortable (1.1), or a share of the kit's spacing from 0.75 to 1.25."),
            Arg::Opt("shadows", "--shadows", "How shadows fall: flat (buttons, fields and cards lie flat; menus and dialogs keep theirs), kit (Tailwind's) or raised (softer and wider, darker in dark mode)."),
        ],
        required: &[],
        reads: false,
    },
    Tool {
        name: "ui_brand",
        about: "The app's brand: the mark in the sidebar, the header and the sign-in pages, the name beside it, and the browser's icon, which is drawn from the mark. The mark is one or two letters, a lucide icon, or an image given as a data: URL (SVG, PNG, JPEG, WebP or GIF, at most 1 MB), on a tile of the brand colour (`sidebar-primary`) as the kit draws its own. A new mark replaces the one there was. Leave out what stays as it is; with nothing given it says what the brand is.",
        command: &["ui", "brand"],
        args: &[
            Arg::Opt("name", "--name", "The name beside the mark. Leave it out to keep it; see `no_name` and `app_name`."),
            Arg::Flag("no_name", "--no-name", "true: the mark alone, as for a logo that holds the name."),
            Arg::Flag("app_name", "--app-name", "true: the app's own name (APP_NAME) beside the mark again."),
            Arg::Opt("letters", "--letters", "One or two letters: `S`, `Hl`."),
            Arg::Opt("icon", "--icon", "A lucide icon by its lucide-react name: `ShoppingBag`, `Sparkles`."),
            Arg::Piped("image", "An image as a data: URL (`data:image/png;base64,…`, `data:image/svg+xml,…`)."),
            Arg::Piped("image_dark", "An image for dark mode, as a data: URL, when the light one would not show on a dark sidebar."),
            Arg::Flag("no_image_dark", "--no-image-dark", "true: the same image in both modes."),
            Arg::Flag("kit_mark", "--kit-mark", "true: the kit's own mark again."),
            Arg::Switch("tile", "--tile", "--no-tile", "true: the mark on a tile of the brand colour. false: the mark alone."),
            Arg::Switch("favicon", "--favicon", "--no-favicon", "true: the browser's icon drawn from the mark. false: the kit's own."),
            Arg::Flag("reset", "--reset", "true: the brand back to the kit's; with other arguments, start from it."),
        ],
        required: &[],
        reads: false,
    },
    Tool { name: "add_term", about: "Say what something means. The text becomes a docblock or comment in the code and a description in the OpenAPI document.", command: &["add", "term"], args: &[Arg::Pos("term", "An entry's name, `Model.field` or `Job.<step number>`."), Arg::Pos("text", "One or two plain sentences.")], required: &["term", "text"], reads: false },
    Tool {
        name: "add_test",
        about: "Add a test to an action, or replace the one of that name. A test says what the action is given and what is expected of it; `fn_test` plays it. Say only what matters: a record given with some of its fields gets plausible values for the rest, and of what comes back only what is written is compared.",
        command: &["add", "test"],
        args: &[
            Arg::Pos("action", "The action it tests."),
            Arg::Pos("name", "What the test shows, in a few words: `a paid order takes no more lines`."),
            Arg::Json("given", "--given", "The arguments by name. A record is its id: {\"order\": 1}."),
            Arg::Opt("as", "--as", "Who is calling: `guest`, a user's id, or a role."),
            Arg::Json("records", "--records", "The records to start from, by model, in place of the sample ones: {\"Order\": [{\"id\": 1, \"status\": \"draft\"}], \"OrderItem\": []}."),
            Arg::Json("pretend", "--pretend", "What a function that cannot run in a dry run returns, by its name."),
            Arg::Opt("now", "--now", "The moment it is played at: 2026-03-14 or `2026-03-14 09:30`."),
            Arg::Opt("returns", "--returns", "What it gives back, as text: JSON when it is JSON (`50.5`, `{\"status\": \"paid\"}`), text otherwise. Of an object, only the keys written are compared."),
            Arg::Opt("fails", "--fails", "The message it refuses with, exactly."),
            Arg::Opt("status", "--status", "With `fails`: the status it refuses with, such as 409."),
            Arg::Json("leaves", "--leaves", "The records as they are left, by model. Each is found by its id, and only the fields written are compared: {\"Order\": [{\"id\": 1, \"status\": \"paid\"}]}."),
            Arg::Repeated("tells", "--tells", "The notifications it sends, in order. [\"none\"] when it must send nothing."),
            Arg::Repeated("starts", "--starts", "The jobs it starts, in order. [\"none\"] when it must start nothing."),
        ],
        required: &["action", "name"],
        reads: false,
    },
    Tool {
        name: "remove",
        about: "Remove something, with what exists only for it. Anything else that still refers to it stops the removal and is reported.",
        command: &["remove"],
        args: &[
            Arg::Sub("what", "What to remove.", &["model", "field", "policy", "resource", "api", "search", "native", "job", "action", "notification", "endpoint", "hook", "schedule", "term", "test", "ui", "page", "block"]),
            Arg::PosList("names", "What identifies it: ui → [] (the pages; the tokens go with them); model → [Name]; field → [Model, field]; policy → [Model, operations…]; resource → [Model]; api → [version]; search → [Model, fields…]; native → [name]; job → [Name]; action → [Name]; notification → [Name]; endpoint → [Model, name]; hook → [Model, created|updated|deleted, Job]; schedule → [Job, cadence?]; term → [term]; test → [Action, test name]; page → [Name] (a model's page, `Order.list`, gets its default blocks back); block → [Page, block id]."),
            Arg::Opt("api", "--api", "With resource or endpoint: the API version it is taken out of (default v1)."),
        ],
        required: &["what", "names"],
        reads: false,
    },
    Tool {
        name: "rename",
        about: "Rename something everywhere it is named. A renamed model or field keeps its data: the next apply renames the table or column.",
        command: &["rename"],
        args: &[
            Arg::Sub("what", "What to rename.", &["model", "field", "job", "native", "action", "notification"]),
            Arg::PosList("names", "model → [Old, New]; field → [Model, old, new]; job → [Old, New]; native → [old, new]; action → [Old, New]; notification → [Old, New]."),
        ],
        required: &["what", "names"],
        reads: false,
    },
    Tool {
        name: "write",
        about: "Write an entry file as given, for an edit no other tool makes: a job's steps, a resource's fields, a policy's rules. The app is checked with the new content and nothing is written unless it is valid. Read the file first and send it back whole.",
        command: &["write"],
        args: &[
            Arg::Pos("file", "The entry file, such as highlevel/models/Order.json."),
            Arg::Opt("content", "--content", "The file's new content as JSON text: one entry, or a list of entries."),
            Arg::Flag("delete", "--delete", "Delete the file instead."),
        ],
        required: &["file"],
        reads: false,
    },
    Tool {
        name: "page_list",
        about: "Every page: each view of each model's resource (`Order.list`, `Order.create`, `Order.record`) and the custom ones, with its address, how many blocks it has and how many read records, and whether its blocks are written or the defaults.",
        command: &["page", "list"],
        args: &[],
        required: &[],
        reads: true,
    },
    Tool {
        name: "page_show",
        about: "One page and its blocks, with every default filled in: each block's type, id and props as the page draws it. Use the ids with add_block, change_block and remove.",
        command: &["page", "show"],
        args: &[Arg::Pos("name", "The page: `Overview`, `Order.list`, `Order.record`.")],
        required: &["name"],
        reads: true,
    },
    Tool {
        name: "page_data",
        about: "What each block of a page would read, without touching anything: no database, no PHP. The blocks are read as the generated controller reads them (the page's check, each block's policy, its `where`, its range, what it computes) against a pretend database of about a hundred records of every model made over the past year, or the records given. Gives each block's data in the shape the page receives (`blocks.<id>.data`), or why it is hidden. Use it to see that a block shows what was meant.",
        command: &["page", "data"],
        args: &[
            Arg::Pos("name", "The page: `Overview`, `Order.list`, `Order.record`."),
            Arg::Opt("block", "--block", "Only this block, by id."),
            Arg::Opt("record", "--record", "The record of a record's page, by id. Left out, the first."),
            Arg::Opt("range", "--range", "The range the page is set to: 7d, 30d, 90d, 12m or all. Left out, the page's own."),
            Arg::Opt("as", "--as", "Who opens it: `guest`, a user's id, or a role. Left out, the first user the page lets in."),
            Arg::Json("query", "--query", "What blocks are asked, by id: {\"orders\": {\"search\": \"ada\", \"filter\": {\"status\": [\"paid\"]}, \"sort\": \"-total\", \"page\": 2}}."),
            Arg::Json("records", "--records", "The records to start from, by model, in place of the sample ones: {\"Order\": [{\"id\": 1, \"status\": \"paid\", \"customer\": 1}]}."),
            Arg::Opt("now", "--now", "The moment it is read at: 2026-03-14 or `2026-03-14 09:30`. Left out, now."),
        ],
        required: &["name"],
        reads: true,
    },
    Tool {
        name: "components",
        about: "The components pages are made of: layout (header, grid, section, tabs, text, callout, divider), data (stat, progress, chart, table, list, timeline, kanban, details) and input (form, action). Without a name, each with what it is for; with one, every prop with its type, whether it is required, its default and its choices.",
        command: &["components"],
        args: &[Arg::Pos("name", "One component, such as `chart`.")],
        required: &[],
        reads: true,
    },
    Tool {
        name: "add_page",
        about: "Add a custom page, with a header to start from; then add blocks to it with add_block. A model's pages (list, create, record) are there already: change their blocks with add_block, change_block and remove.",
        command: &["add", "page"],
        args: &[
            Arg::Pos("name", "The page's name, in StudlyCase: `Overview`."),
            Arg::Opt("title", "--title", "Its title. Left out, its name in words."),
            Arg::Opt("path", "--path", "Where it is, under the pages' prefix. Left out, from its name: `sales-report`."),
            Arg::Opt("icon", "--icon", "Its icon in the sidebar: a lucide-react name, `LayoutDashboard`."),
            Arg::Opt("range", "--range", "The range a date control above its blocks starts at: 7d, 30d, 90d, 12m or all. Blocks with `\"range\": \"page\"` follow it."),
            Arg::Repeated("allow", "--allow", "Who may open it, as a policy writes it: `authenticated`, `role:admin`. Left out, signed-in users."),
            Arg::Flag("no_nav", "--no-nav", "Keep it out of the sidebar."),
            Arg::Opt("domain", "--domain", "File it under a domain."),
        ],
        required: &["name"],
        reads: false,
    },
    Tool {
        name: "add_block",
        about: "Add a block to a page: at the end, before another block, or into a grid, a section or a tab. The block is its props as JSON, with `type`: {\"type\": \"stat\", \"model\": \"Order\", \"measure\": \"sum:total\", \"label\": \"Revenue\", \"range\": \"page\", \"compare\": true}. It gets an id from its title, label or type when it has none. See `components` for the types and their props. A model's page with no entry of its own is written out from its default blocks first.",
        command: &["add", "block"],
        args: &[
            Arg::Pos("page", "The page: `Overview`, `Order.list`, `Order.record`."),
            Arg::PosJson("block", "The block, with its `type` and props."),
            Arg::Opt("into", "--into", "Into a grid, a section or a tabs block, by id."),
            Arg::Opt("tab", "--tab", "With `into` a tabs block: the label of the tab."),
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
            Arg::Pos("page", "The page: `Overview`, `Order.list`, `Order.record`."),
            Arg::Pos("id", "The block's id, as page_show gives it."),
            Arg::PosList("props", "Props as prop=value."),
            Arg::Opt("into", "--into", "Move it into a grid, a section or a tabs block, by id."),
            Arg::Opt("tab", "--tab", "With `into` a tabs block: the label of the tab."),
            Arg::Opt("before", "--before", "Move it before another block, by id."),
            Arg::Flag("last", "--last", "Move it to the end of the page, or of `into`."),
        ],
        required: &["page", "id"],
        reads: false,
    },
    Tool { name: "change_field", about: "Give a field a new definition; its column is changed in place at the next apply.", command: &["change", "field"], args: &[Arg::Pos("model", "The model."), Arg::Pos("field", FIELD)], required: &["model", "field"], reads: false },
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
        properties.insert(name.to_string(), schema);
    }
    json!({ "type": "object", "properties": properties, "required": tool.required, "additionalProperties": false })
}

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
    let exe = std::env::current_exe().map_err(|e| format!("cannot start highlevel: {e}"))?;
    let mut command = Command::new(exe);
    if let Some(root) = root {
        command.arg("-C").arg(root);
    }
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
    let tool = TOOLS.iter().find(|t| t.name == name).ok_or_else(|| format!("unknown tool `{name}`"))?;
    run_with_input(root, &argv(tool, input)?, &piped(tool, input))
}

fn call(root: Option<&Path>, tool: &Tool, input: &Map<String, Value>) -> Value {
    let ran = match argv(tool, input).and_then(|args| run_with_input(root, &args, &piped(tool, input))) {
        Ok(ran) => ran,
        Err(message) => return json!({ "content": [{ "type": "text", "text": message }], "isError": true }),
    };
    let Ran { ok, out, err } = ran;
    let said = match (out.is_empty(), err.is_empty()) {
        (false, true) => out.clone(),
        (true, _) => err,
        (false, false) => format!("{out}\n{err}"),
    };
    let mut result = json!({ "content": [{ "type": "text", "text": said }], "isError": !ok });
    // What the command printed is JSON; clients that read structured results get it as such.
    if let Ok(Value::Object(data)) = serde_json::from_str::<Value>(&out) {
        result["structuredContent"] = Value::Object(data);
    }
    result
}

fn tool_list() -> Value {
    let tools: Vec<Value> = TOOLS
        .iter()
        .map(|t| {
            json!({
                "name": t.name,
                "description": t.about,
                "inputSchema": schema(t),
                "annotations": { "readOnlyHint": t.reads },
            })
        })
        .collect();
    json!({ "tools": tools })
}

fn error(code: i64, message: impl Into<String>) -> Value {
    json!({ "code": code, "message": message.into() })
}

/// The answer to one request, or the error it comes to.
fn answer(root: Option<&Path>, method: &str, params: &Value) -> Result<Value, Value> {
    match method {
        "initialize" => {
            let asked = params.get("protocolVersion").and_then(Value::as_str).unwrap_or_default();
            let version = if PROTOCOLS.contains(&asked) { asked } else { PROTOCOLS[0] };
            Ok(json!({
                "protocolVersion": version,
                "capabilities": { "tools": { "listChanged": false } },
                "serverInfo": { "name": "highlevel", "title": "Highlevel", "version": env!("CARGO_PKG_VERSION") },
                "instructions": INSTRUCTIONS,
            }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(tool_list()),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or_default();
            let Some(tool) = TOOLS.iter().find(|t| t.name == name) else {
                return Err(error(-32602, format!("unknown tool `{name}`")));
            };
            let empty = Map::new();
            let input = match params.get("arguments") {
                None | Some(Value::Null) => &empty,
                Some(Value::Object(input)) => input,
                Some(_) => return Err(error(-32602, "`arguments` is an object")),
            };
            Ok(call(root, tool, input))
        }
        // A client may ask for these whatever the server offers.
        "resources/list" => Ok(json!({ "resources": [] })),
        "prompts/list" => Ok(json!({ "prompts": [] })),
        _ => Err(error(-32601, format!("unknown method `{method}`"))),
    }
}

/// Answer one message. A notification has no answer.
fn handle(root: Option<&Path>, message: &Value) -> Option<Value> {
    let id = message.get("id").cloned();
    let Some(method) = message.get("method").and_then(Value::as_str) else {
        // A response to something this server never asked; nothing to do.
        return id.filter(|_| message.get("result").is_none() && message.get("error").is_none()).map(|id| {
            json!({ "jsonrpc": "2.0", "id": id, "error": error(-32600, "a request needs a `method`") })
        });
    };
    let id = id?;
    let params = message.get("params").cloned().unwrap_or(Value::Null);
    Some(match answer(root, method, &params) {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(error) => json!({ "jsonrpc": "2.0", "id": id, "error": error }),
    })
}

/// Serve until standard input closes: one JSON-RPC message per line, each way.
pub fn serve(root: Option<&Path>) -> u8 {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(Value::Array(batch)) => {
                let replies: Vec<Value> = batch.iter().filter_map(|m| handle(root, m)).collect();
                (!replies.is_empty()).then_some(Value::Array(replies))
            }
            Ok(message) => handle(root, &message),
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
        let hello = handle(None, &json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18" } })).unwrap();
        assert_eq!(hello["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(hello["result"]["serverInfo"]["name"], "highlevel");
        // A notification is never answered.
        assert!(handle(None, &json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).is_none());
        let list = handle(None, &json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" })).unwrap();
        assert_eq!(list["result"]["tools"].as_array().unwrap().len(), TOOLS.len());
        let unknown = handle(None, &json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "nope" } })).unwrap();
        assert_eq!(unknown["error"]["code"], -32602);
    }
}
