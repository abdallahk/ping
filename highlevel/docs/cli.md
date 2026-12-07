# The `highlevel` command line (draft)

One binary, installed once per machine. It works on the project in the current folder, or the nearest parent folder that has `highlevel/app.json`.

Each command is marked with the version it arrived in (**v0.1**, **v0.2**, **v0.3**: all work in this prototype) or **planned** (designed, prints a notice and exits with code 2).

The command line is one of three ways to the same operations. The [console](#the-console) is the main one: the app composed in the browser. Agents get the operations as tools from `highlevel mcp`.

```
highlevel [-C <dir>] [--json] <command>
```

| Global option | Meaning |
| --- | --- |
| `-C`, `--project <dir>` | Run as if started in that folder. |
| `--json` | Print one JSON object instead of text. Every command but `dev`, `console` and `mcp` supports it. This is the interface for scripts; agents get the same commands as tools from `highlevel mcp`. |

| Exit code | Meaning |
| --- | --- |
| 0 | Done. |
| 1 | The entries are invalid, or the command could not do what was asked. Nothing was changed. |
| 2 | Wrong usage, or the command is planned and not part of this version. |

## The loop

```
highlevel add …      change the entries (or edit the JSON files)
highlevel check      are the entries valid?
highlevel plan       what would change?
highlevel apply      write the code
php artisan migrate  Laravel applies the schema changes
```

`highlevel dev` runs the last three steps by itself each time an entry changes, with the app, a queue worker, the scheduler and the console running beside it. It is the one command to start for a day's work.

## Starting

### `highlevel new <name>` — v0.1

Makes an app from the language's starter kit and ends with it ready to run: the kit, its packages, a `highlevel/` folder, the pages, the generated code, the app key, the database and the built pages. Each step prints its command and its output as it runs.

| Language | The app, as the kit's README makes it |
| --- | --- |
| `php` (default) | `composer create-project --no-interaction --stability=dev laravel/react-starter-kit <name>` (what `laravel new --react` runs) |
| `go` | `laravel new <name> --go` |
| `rust` | `laravel new <name> --rust` |

then the UI SDK's files over it with `npx --yes shadcn add shadcn/laravel-starter-kits/<kit> --yes --overwrite`. With `--from`, the kit is copied instead (without its `node_modules`, `vendor`, `target`, `.git` and `.env`), then made as `create-project` would make it: `composer install` and the kit's scripts for PHP, `.env` from `.env.example` for Go and Rust.

Then `npm install`, `highlevel init`, `highlevel add api v1` and `highlevel add ui`, `highlevel apply`, the app key and the migrations in the app's language (`go mod tidy` first for Go), and `npm run build`. Go and Rust need the Laravel CLI (`curl -fsSL https://laravel.com/install.sh | sh`); `new` says so before it makes anything.

If a step fails, the folder stays as far as it got, with a note of the steps done: fix the cause and run the same `highlevel new <name>` again to carry on from the step that failed. If making the kit itself fails, the folder is removed again. A folder that is there already and was not left by `new` is refused, with what to do instead.

`new` changes no file of yours beyond what the kit's own commands and `apply` write. What is left for you, such as a setting in `.env`, is listed at the end, with the exact line, together with the command that starts the app and its address. `highlevel doctor` lists it again later.

| Option | Meaning |
| --- | --- |
| `--lang <php\|go\|rust>` | The app's language. Default: php, or the language of the kit given with `--from`. |
| `--from <path>` | Make the app from a copy of a starter kit on this machine (a fork, or a copy to work offline) instead of downloading one. |
| `--no-pages` | Leave the pages off: the API alone. |
| `--bare` | Create only the folder and its `highlevel/`, and make no app around them. |

### `highlevel init` — v0.1

Adds a `highlevel/` folder to the app in the current folder: the app entry in `app.json`, the entry reference in `skills/spec.md`, and a `.gitignore` that keeps `highlevel/.cache/` out of version control. It finds the kit in the folder (php-react, go-react or rust-react) and generates the app in that kit's language.

- `--name <name>`: the app name. Default: the folder name.
- `--lang <php|go|rust>`: the language to generate. Default: the kit's, or php.

### `highlevel target add|remove <lang>` — v0.6

Generates the app in another language too, or stops generating it in one. `highlevel target add go` adds Go to the app's targets in `app.json`; `highlevel apply --lang go` then writes the Go code, and `highlevel doctor --lang go` says what the Go app needs. The last target cannot be removed.

### `highlevel doctor [--lang <lang>]` — v0.6

Says what the app still needs around its generated code, per language, and changes nothing. Each item is checked (`✓`), still to do (`✗`, with the exact command or line), or not checked (`?`, with why):

- the app the code runs in: the language's kit in this folder, with its UI SDK when the app has pages;
- the toolchain: PHP and Composer for the version `composer.json` asks, Go 1.27 or later, the Rust toolchain `rust-toolchain.toml` pins, Node.js;
- PHP: the packages (`composer install`), `.env` and its key, Laravel Sanctum (`php artisan install:api`), `HasApiTokens` on the User model (the line to change, as it reads in your file), Laravel Scout and Meilisearch with their `.env` settings when a model is searched, and each further database connection's settings;
- Go and Rust: `.env` and its key, `DATABASE_URL` for the app's default connection and for each further connection, and for Go whether `go.mod` lists what the generated code imports (`go mod tidy`);
- Node's packages, the built pages, and whether the database is migrated.

It works before the first `apply`, and in a folder without `highlevel/`. It exits with 1 while something is still to do. `apply` lists each step once, the first time it is needed, and points to `doctor` for the rest.

## Reading

### `highlevel check` — v0.1

Reads every JSON file in `highlevel/` and checks the entries against each other. Reports every problem with the file, the place inside the entry and a suggested fix. Changes nothing.

```
error[policy]: `OrderController` exposes `delete`, but `Order` has no policy rule for it
  --> highlevel/domains/sales/controllers/v1/OrderController.json: OrderController: operations
  = help: say who may: `highlevel add policy Order delete=role:admin`, or leave `delete` out of the controller's `operations`
```

A file that is not valid JSON is reported with its line and column and what was found there, such as a comma before `}` or a key that is not in double quotes. A key an entry does not have is a problem like any other, with its place, its line and the key it may have meant. Every problem is reported in the same run.

Once the app has been applied, `check` also compares the models with the database as last applied (`highlevel/state/schema.json`), and reports what `plan` and `apply` would refuse: a new field that is required but has no default, a field made required without one, a relation pointed at another model, or a model moved to another connection. Each is reported on its field or model, with the change that fixes it:

```
error[schema]: new field `page_views.referrer` is required but has no default, so existing rows would have no value. Make it optional or give it a default.
  --> highlevel/domains/analytics/models/PageView.json: PageView: fields.referrer
  = help: make it optional, `highlevel change field PageView referrer:text?`, or give it a default, `highlevel change field PageView referrer:text=<value>`
```

A stored state that cannot be trusted is reported too; see `highlevel state`. A change that only needs your consent, such as dropping a column or breaking the API, is not a problem: `plan` marks it and `apply` asks for it.

### `highlevel format` — v0.1

Rewrites every source file in the layout `add` uses: one key per line in an entry, and each field, step or other short row on a line of its own. It changes how the files look, never what they say.

### `highlevel functions [prefix]` — v0.1

Lists what a `call` step can call: the standard functions, then the app's native ones and its actions, each with its parameters, what it returns and what it does. With a prefix it lists only the names that start with it.

```
$ highlevel functions str.s
str.slug         (text: text) -> text                A URL-safe form: `Hello World` to `hello-world`
str.starts_with  (text: text, part: text) -> boolean  Whether the text starts with the part
```

A standard function that needs a primitive says so (`needs mail`). A native function and an action show their glossary term.

### `highlevel status` — v0.1

Shows what is built and what can run:

- the app's size and its targets;
- for each language, whether it can be generated, or which native functions block it;
- each native function's state in PHP, Go and Rust: `written`, `stub` or `missing`;
- for each language, whether its app is in the folder and which kit it is, and whether the generated code is wired in (the provider registered in PHP, `bootstrap/app.go` in Go, `src/lib.rs` in Rust), with Sanctum for PHP; `highlevel doctor` checks the rest;
- the domains, with what each holds and where its code is generated;
- the database connections;
- **escaped** files: generated files edited by hand;
- what `apply` would change.

When the plan cannot be made, it says why in place of what `apply` would change; with `--json` the reasons are in `plan_errors`. When the entries are not valid, it still shows the app's name, its folder and its files, then the problems, and says that nothing can be planned or applied until they are fixed.

### `highlevel plan [--lang <lang>]` — v0.1

Shows what `apply` would do and changes nothing. `+` create, `~` update, `-` delete, `!` escaped or in the way. Schema changes are listed separately; a change that loses data is marked. API changes are listed too, compared with the app as last applied; a change that breaks existing clients is marked.

Files of yours that `apply` edits in place are listed apart, marked `≈`, each with what it changes, worked out from the files as they are (every edit `apply` can make is listed under `apply`):

```
Files of yours that apply edits in place (≈):
  ≈ bootstrap/providers.php   (register App\Providers\HighlevelServiceProvider)
  ≈ resources/css/app.css   (import the design tokens)
  ≈ resources/js/components/app-sidebar.tsx   (add the app's pages to the sidebar; take out the kit's links to its own repository and documentation)

79 to create, 0 to update, 0 to delete, 0 unchanged; 3 files of yours to edit in place.
```

With `--json` they are `own_files`, each a `path` and its reasons (`why`), and their number is `summary.own`. `apply` lists the same files once it has edited them, under "Edited in place, in files of yours (≈)", and its `--json` answer gives `own_files` as done. The console's Review lists them under "Files of yours".

`plan` stops if the stored state does not add up. See `highlevel state`.

### `highlevel state [--repair]` — v0.1

Checks the stored state in `highlevel/state/`:

- each state file against its recorded hash;
- `schema.json` against the batch records, by replaying them;
- `app.json` against the entries.

Exits with code 1 if the state cannot be trusted. `--repair` rebuilds `schema.json` from the batch records, which are the source of truth.

### `highlevel diff [<file>]` — v0.1

Lists how the entries differ from the app as last applied, entry by entry: `+ models/Invoice`, `~ models/Order  (fields)`, `- jobs/PruneDrafts`. `plan` shows what those differences do to files, the schema and the API.

Given a file Highlevel writes, it shows how the file differs from what Highlevel writes, as `diff -u` does: `-` lines are Highlevel's, `+` lines the file's as it is. It is how to see a hand edit that `apply` refuses to overwrite, or what Highlevel would now write in an ejected file. The heading says what the file is compared with: what Highlevel wrote, or, once the entries have changed, what it would write now. For an edited file it ends with the ways on that `apply` names. `--lang` picks the language; with `--json` the answer holds `same`, `escaped`, `ejected`, `compared_with` and the `diff` lines.

```
$ highlevel diff app/Highlevel/Generated/Domains/Sales/Models/Order.php
--- app/Highlevel/Generated/Domains/Sales/Models/Order.php   (as Highlevel wrote it)
+++ app/Highlevel/Generated/Domains/Sales/Models/Order.php   (as it is)
@@ -28,6 +28,7 @@
 #[ObservedBy(OrderObserver::class)]
 abstract class Order extends Model
 {
+    // mine
     use HasFactory, Searchable;
 
     protected $table = 'orders';
```

### `highlevel routes` — v0.1

Lists every API endpoint, the operation behind it and who is allowed to call it.

### `highlevel try <entry point>` — v0.3

A dry run of one way into the app: what it would check, do, set off and answer, played in memory from the entries. Nothing is written, sent or queued, and neither PHP nor the generated app is needed, so it works before the first `apply`.

```
highlevel try POST /api/v1/orders/1/pay
highlevel try GET "/api/v1/orders?status=paid&sort=-total" --as guest
highlevel try job PruneDrafts --pretend '{"prune_drafts": 4}'
highlevel try action Revenue --data '{"since": "2026-01-01"}'
highlevel try event OrderCreated 2
highlevel try command job:prune-drafts -- --queue
highlevel try schedule --now "2026-03-30 08:00"
```

| Entry point | Written as |
| --- | --- |
| An endpoint | the method and the path, with the id of a record where the path has `{id}` and a query if any |
| A job, as a schedule or a command starts it | `job <Name>` |
| An action, called directly | `action <Name>` |
| A record changing | `event <Name> [id]`: the jobs that listen are played |
| A command, as artisan runs it | `command <name> [--queue]`, by the name artisan knows it by (`job:prune-drafts`) or its entry's: its job run in place, or handed to the queue, and the line it prints |
| The scheduler, at a minute | `schedule`, at `--now`: each task due then, on the clock of its own time zone as Laravel's `->timezone()` reads it (so a task kept in London moves when the clocks change), runs its job in place or hands it to the queue, as `schedule:run` does; a task whose job fails there fails, and the scheduler goes on to the next |

It is played in the order the generated code works: the token (401), the record in the address (404), the policy (403), what is sent (422), then the work and the answer. An action or a job in a transaction is rolled back when a step fails, and what waited for the writes to be kept (a queued job, a notification) is then dropped. Queued jobs run after the entry point has finished. A refusal is a result: the command still exits with 0. It exits with 1 only when the scenario cannot be played, such as an endpoint that does not exist.

| Option | Meaning |
| --- | --- |
| `--as <who>` | Who calls: `guest`, a user's id, or a role. Left out, the first user the policy lets in. |
| `--data <json>` | What is sent: the body, the query, or the arguments of a job or action by name. Left out, values that fit are sent. Given, exactly this is sent. |
| `--records <json>` | The records to start from, by model, in place of the sample ones: `{"Order": [{"id": 1, "status": "paid", "customer": 1}]}`. A relation is the id it points to. |
| `--pretend <json>` | What a function that cannot run here returns, by name: `{"prune_drafts": 4}`. |
| `--now <moment>` | The moment it is played at: `2026-03-14` or `"2026-03-14 09:30"`. |

Each of the three JSON options also takes `@file`.

**The records.** It starts from three sample records of every model, with values that look like what each field holds, and one user for every role the policies name plus one with none. `--records` replaces a model's records with yours; a field you leave out takes its default, or a plausible value where one has to be there.

**What is stood in for.** Native functions are written by hand in PHP, which a dry run does not run, and `cache.get`, `http.get`, `http.post`, `storage.get` and `storage.exists` reach outside the app. Each returns a plain value of its type unless `--pretend` says otherwise, and the report lists them.

**Files and formatted text.** A file is sent as its name, `{"photo": "front.jpg"}`, or as its name and size in kilobytes, `{"photo": {"name": "front.jpg", "size": 3000}}`, and is checked for its kind and size as an upload would be. It is kept at `{table}/{field}/dry-run/{name}`. Formatted text is cleaned as the app cleans it, so the answer and the records show what would be kept. An empty text takes a value away where the field may be empty, as Laravel reads it.

**What it catches beyond refusals.** Where the generated code would throw, the answer is a 500 with the reason: a required field nothing sets, a value that must be unique and is not, a relation to a record that does not exist, a delete of a record others still point to.

With `--json` the answer holds `entry` (with the `inputs` it takes), `scenario` (who called, what was sent, the moment, the records it started from), `outcome` (the status and body, or `done`, `returned`, `failed`), `trace` (one line per check and step, each with the place `at` which it happened and its `state`), `effects` (`writes`, `told`, `jobs`, `logs`, `other`), `pretended` and the `records` as they would be afterwards.

### `highlevel conform [--host <address>] [--only <text>] [--lang <lang>]` — v0.6

Plays the dry runs against the running app and holds the app to them: the same cases, sent over HTTP, to an app in any language Highlevel writes.

```
highlevel conform
highlevel conform --only orders
highlevel conform --host 127.0.0.1:8765 --json
highlevel conform --lang go
highlevel conform --lang rust
```

**The cases.** Every endpoint, as `try` plays it: as a guest and as each user of the sample, sending what fits; a record that is not there, for every endpoint with `{id}` in its path; each write with nothing sent; each write sent values a language could read differently (a moment with an offset, a date in words, a day not on the calendar, a password longer than 72 bytes, one of 72 bytes exactly, one that is too short and unconfirmed, an email address at a host with no dot, in quotes, or with two dots in a row); and each list read each way it can be, by each filter with a value a record holds, sorted by each column both ways, searched (for a word one record holds, and for one several hold: in the engine's order, sorted, and a page at a time), and a second page; a list's links to its pages are held too, as paths with their query. Then every page, as `page data` plays it: a guest is let in nowhere, and each user is let in or refused, the page and each of its blocks; a page that opens draws its component and its record, asked for as the browser asks once the app is loaded, and each block reads what the dry run reads, or nothing where the user may not see it; and each table is read each way its page tests read it; and each table's actions, exports and imports are played: nothing sent, an action it does not have, each action on chosen rows, on every row of each view and as each user who opens the page, a cell edited (with a value it refuses), records refused or skipped; a CSV export held byte for byte (its byte-order mark, quoting and moments), a sheet by its status, type and name, a format it does not write; and a CSV import, only checked and then made, with rows in error, a relation named by its label in any case, a file in Windows-1252 with semicolons, a file with no rows, a column missing and one past the last. Where the app keeps notifications for its users, every page also holds the bell's share, where the user's notifications are (a path, not an address in full) and how many are unread, and the bell's routes are played as the bell in the header calls them: the list newest first, a page at a time, its second page by the cursor the first gives, and only the unread ones; all marked read; one marked read and unread again; one deleted; each as its owner, as another user (404, as Laravel words it for `DatabaseNotification`), as a guest (401) and for one that is not there, with a yes or no that is not Laravel's `boolean` refused. An endpoint's case starts from the sample records, a page's from the larger set the pages' tests start from, with notifications for two users (read and unread, with a notice and without, one of a class with an acronym in its name, and one kept for a record of another kind), both at the moment the tests are played, `2026-01-15 09:00:00`. Its status and its body must fit the dry run's, and after a write so must every model's records, the notifications the app keeps (one the write made fits whatever its new id, by what it holds: its class, whose it is, what it holds, unread), and what the write set off: the mail it sent (to whom, the subject, each line as Laravel's `MailMessage::line` keeps it, the button, and the whole email as Laravel writes it: its text and its HTML, each byte for byte, the app's name and address as `app.name` and `app.url` give them and the footer's year on the held clock), the app's jobs it started (each by its name, with what it was given, a record by its id, and whether it was handed to the queue or run in place, in order), and the app's events it announced (each by its name and its record, in order). The dry run plays a write as the host runs it: each job handed to the queue runs there and then, as on Laravel's `sync` queue, and one that fails there fails the write that handed it over, whose writes stay kept once they were, as the `sync` queue throws the job's failure again. A function of the app's own that sends mail, which the dry run stands in for, may send any. A case fits as the generated tests do: what the dry run leaves out of a record is not held, a moment fits to the second however it is written, an address fits in full or signed, and a new token fits when it has the form Laravel Sanctum gives one. In the records, a yes or no kept as 1 or 0 and a list kept as JSON text are what they stand for.

**Commands and the scheduler.** Each of the app's commands is run through the host as artisan runs it, by the name artisan knows it by: as it is, and with `--queue` (`command job:prune-drafts --queue`). What it exits with and what it prints on standard output, as plain text, must fit the dry run (`try command`), and so must the records afterwards and what it set off: its job run in place, or handed to the queue. The hosts' queue is Laravel's `sync`, which runs a job as it is handed over and throws what the job throws to whoever handed it: a job that fails fails the command with `--queue` as it does run in place, exiting with 1 before the command says its line. Then the scheduler is asked what is due at the minutes that show when each task runs, on the clock of its own time zone, as Laravel's `->timezone()` reads it: for each task, the first minute it is due after the test moment; where its zone changes its clocks, for each change in the year after the test moment (the clocks put forward and put back), the last minute it is due before the change and the first minute after it; and beside each of them, the hour before, the hour after and the same minute the next day. In the shop that is 02:00 UTC for the daily task, and for the one kept on Mondays at 09:00 in London, 09:00 UTC in the winter, 08:00 UTC from the week the clocks are put forward (29 March 2026) and 09:00 UTC again from the week they are put back (25 October 2026), with the hours beside them and the Tuesdays after, where nothing is due: 24 minutes. At each, the host runs the scheduler as `schedule:run` does then, from the sample as it is at that minute; the app's own tasks that start (each named `highlevel:<Job>:<n>`, in any order) must fit the dry run's (`try schedule --now`), and so must those of them that fail, their job run in place or by the `sync` queue as it is handed over (Laravel reports each, `ScheduledTaskFailed`, and goes on to the next; in the shop none does, as only a native function fails its jobs), and so must the records afterwards and what their jobs set off, each job run in place or handed to the queue as its task says. A command or a task whose job is given values, which neither gives, is not played. The zones' rules are the tz database's (2026e), as POSIX writes them. Against the example shop these are 26 cases.

**The host.** The app is served as it is, by a conformance host written beside its tests (`tests/Highlevel/host.php` in PHP), which adds four things: `POST /__highlevel/start` empties every table, puts the given rows in, holds the clock, and gives each user a token and the version of the app's assets that Inertia asks for; `POST /__highlevel/records` gives the rows of the given tables; `POST /__highlevel/told` gives what the app set off since it started again or was last asked, and forgets it: `{"mail": [{"to", "subject", "lines", "action", "text", "html"}], "jobs": [{"job", "args", "queued"}], "events": [{"event", "record"}]}`; and the header `X-Highlevel-As: <id>` acts as that user on the web pages. The PHP host hears what is set off as Laravel tells it, the app unchanged: `MessageSent` for the mail (a notification's lines and button as its `MailMessage` holds them, any other email's text a line at each line end, and each email's text and HTML bodies as sent, `null` where it has none; the host serves Laravel's mail templates with the footer's year read from the app's clock, where Laravel's read the machine's), `JobProcessing` for the app's jobs (on the `sync` queue a job run in place comes on the `sync` connection by name, one dispatched on none), and the app's events, heard before the app's own listeners. It keeps its databases under `storage/framework/testing/highlevel`, never the app's, and its errors beside them (`server.log`). Without `--host`, `conform` starts the host of the language last applied (or the one `--lang` names) on a free port of this machine, with jobs run in place, mail and the cache kept in memory and search by the collection engine, and stops it after. With `--host`, it plays against a host that is already answering there.

Two more answer the cases of commands and the scheduler: `POST /__highlevel/command` runs one of the app's commands in the host's own process, `{"name": "job:prune-drafts", "args": ["--queue"]}`, and answers what it exits with and what it printed on standard output, as plain text, as artisan prints what a command says (what it printed on standard error comes beside it, as `errors`, and is not held): `{"exit": 0, "output": "PruneDrafts was handed to the queue.\n"}`; and `POST /__highlevel/due` holds the clock at the minute it is given, `{"at": "2026-03-30 08:00:00"}`, runs the scheduler as `schedule:run` runs it then, and answers the app's own tasks that started, by name, and those of them that failed: `{"due": ["highlevel:PruneDrafts:2"], "failed": []}`. What their jobs set off is told as a write's is. PHP's host runs a command with `Artisan::call` and gives `Artisan::output()`, and runs `schedule:run` the same way, hearing each task start and fail as Laravel announces it (`ScheduledTaskStarting`, `ScheduledTaskFailed`); Go's runs both through the test client (`CommandArgs`), hearing `schedule.TaskStarting` and `schedule.TaskFailed`; Rust's through the app's console in the test (`command_args`), hearing `ScheduledTaskStarting` and `ScheduledTaskFailed`. The starter kits' own tasks, such as Go's and Rust's hourly `inspire`, are not the app's, and are not told.

In Go the host is a test, `tests/highlevel/host_test.go`, built only with `-tags conformance`, because a test is the one place Laravel for Go lets the clock be held: it serves the app through the framework's test client, on SQLite files of its own. `conform --lang go` builds and starts it with `go test` (the first build takes a while) and stops it after; to start it by hand, `PORT=8765 HIGHLEVEL_DIR=storage/framework/testing/highlevel go test -tags conformance -run TestServe -timeout 0 ./tests/highlevel`, with `HIGHLEVEL_CONNECTIONS` naming the app's other connections. It is the app's mailer (the mailer `highlevel`), keeps each job of the app's as the queue is given it and lets it run, and listens for each event of the app's before the app's own listeners (`tests/highlevel/names_test.go` names them); a notification's email carries its lines and button beside it, as the transport option `highlevel.wrote`. Cases a language does not serve yet are set aside, not played, and the report says how many and why; Go serves every case, its pages among them.

In Rust the host is a test too, `tests/highlevel/main.rs`, an ignored test named `serve` that builds the app as its tests do and serves it, its clock held through the app itself. `conform --lang rust` builds it first with `cargo test --no-run --test highlevel` (a first build of the framework takes minutes, a rebuild seconds; a failed build shows the compiler's message and where the whole log is, `rust-test.log`), then starts it and stops it after; to start it by hand, `PORT=8765 HIGHLEVEL_DIR=storage/framework/testing/highlevel cargo test --test highlevel -- --ignored --exact serve`. It is the app's mailer too, and reads a notification's email by the same option, `highlevel.wrote` (`{"lines": [...], "action": {"text", "url"} or null}`). Laravel for Rust has no hook for a job run on the `sync` queue, so the app tells its jobs and events itself: while `HIGHLEVEL_TOLD` names a file (`conform` sets it to `told.jsonl` beside the databases), the app adds a line of JSON to it for each, as it happens, `["jobs", {"job": "SendReceipt", "args": [1], "queued": true}]` as a job starts, before its first step, and `["events", {"event": "OrderCreated", "record": 4}]` as an event is announced, before its listeners run; the host gives them back, and empties the file, when asked. Rust serves every case, as Go does: the API, those endpoints an action serves among them, signing in, the bell, every page, the blocks it reads, the buttons that run its actions, a table's rows acted on, downloaded or made from a file, and what each write sets off: the mail, the jobs, the events and the notifications kept. The kit's `told.rs` writes the lines: a job tells it started as its first step, the observer tells an event before announcing it, and a job run where it is started (`in_place(Job.dispatch_sync())`) tells it was not queued.

The exit code is 1 when a case does not fit. A case that fails with a 500 because a native function it calls is still a stub in that language says so, by the function's name, and where to write it. A case the dry run played with a stand-in (a native function, a call outside the app) says so: the app ran the real one. With `--json` the report holds `ok`, `played`, `failed`, `set_aside` (each reason, with how many cases it kept from being played) and every case with its `problems`.

### `highlevel fn test [Action]` — v0.3

Plays the tests written with the app's actions and says which pass. A test is a dry run of the action, as `try action` plays it, held against what it expects. Nothing is written, sent or queued and no PHP is run, so the tests run in a few milliseconds, before the first `apply`, and in CI with nothing but the binary. The exit code is 1 when a test fails.

```
$ highlevel fn test
PayOrder
  ✓ a draft with a line is paid
  ✗ an order that is already paid is refused
      it refused with “Order A-1 is not a draft.”, where “Already paid.” was expected
Revenue
  ✓ drafts do not count

2 passed, 1 failed.
```

A test lives in the action's entry, under `tests`:

```json
{
  "name": "a draft with a line is paid",
  "given": {"order": 1},
  "records": {"Order": [{"id": 1, "status": "draft", "number": "A-1"}], "OrderItem": [{"order": 1}]},
  "expect": {
    "returns": {"status": "paid"},
    "records": {"Order": [{"id": 1, "status": "paid"}]},
    "tells": ["OrderPaid"],
    "starts": ["SendReceipt"]
  }
}
```

| Key | Meaning |
| --- | --- |
| `name` | What the test shows, in a few words. Unique within the action. |
| `given` | The arguments by name. A record is its id. |
| `records` | The records to start from, by model, in place of the sample ones. Say only the fields that matter: a field left out takes its default, or a plausible value where one has to be there. |
| `pretend`, `as`, `now` | As for `try`: what a native function returns, who calls, the moment. A test that names no moment is played at 2026-01-15 09:00, so that it plays the same way every time. |
| `expect.returns` | What it gives back. Of a record, only the fields written are compared; a number is a number however it is written (`50.5`, `"50.50"`). |
| `expect.fails`, `expect.status` | The message it refuses with, exactly, and optionally the status. Without `fails`, a refusal fails the test. |
| `expect.records` | The records as they are left, by model. Each is found by its `id`, and only the fields written are compared. After a refusal this shows that the writes were undone. |
| `expect.tells`, `expect.starts` | The notifications it sends and the jobs it starts, in order. An empty list means none. |

The records a test gives are held together as the database's foreign keys would hold them. A given record that points to one that is not there is refused (`OrderItem #1 points to Order #9, which is not among the records`), and a sample record that points to one the test left out goes, with those that point to it. Relations across connections have no key and are left as they are.

`check` reads the tests with everything else: a parameter, model, field, notification or job that a test names has to exist, so a test cannot quietly go stale. `rename` follows into them, and `remove field` takes the field out of them.

With `--json` the answer holds `ok`, `passed`, `failed`, `functions` (each action with its `tests`: `name`, `ok`, the `problems` in words, and the `outcome`) and `untested` (the actions with no test).

`apply` also writes each test as a PHPUnit test of the generated app, in `tests/Feature/Highlevel/Actions/{Action}Test.php`, so the code is held to the same expectations as its dry run. Each starts from the records its dry run starts from, at the same moment, signed in as the same user, and calls the action's class with the same arguments. What the dry run stood in for is stood in for the same way: a native function gives back what it was taken to give back, every request is answered with the text pretended for it, the cache and the default disk give back what they were pretended to hold (writing to them does what it does), and new ids and random letters are made as the dry run makes them. Jobs run as they would, and the notifications sent and the jobs started are recorded as they happen. A refusal is a `fail` step's message and status; where the dry run breaks on the way, such as the database refusing a record, the test asserts that the code breaks too.

```
$ php artisan test tests/Feature/Highlevel/Actions
```

### `highlevel fn call <function> [arguments…]` — v0.3

Calls one function and prints what it gives back: a standard function, a native one, or an action.

```
$ highlevel fn call str.slug "Hello World"
hello-world
$ highlevel fn call num.round 2.456 1
2.5
$ highlevel fn call prune_drafts 30 --pretend '{"prune_drafts": 7}'
7
$ highlevel fn call Revenue --data '{"since": "2026-01-01"}'
```

Each argument is read as JSON when it is JSON and as text otherwise; a record is its id. `--data` gives the arguments by name. A native function is not run: it answers with what `--pretend` says, or a plain value of its type. An action is played as `try action` plays it, and takes the same options (`--as`, `--records`, `--pretend`, `--now`).

### `highlevel openapi [--api <version>]` — v0.1

Prints the OpenAPI 3.1 document of an API version, as the entries define it now. `apply` writes the same document to `openapi/<version>.json`.

### `highlevel registry [name]` — v0.1

Lists what the app is made of, by kind. Without a name it prints every registry and its size:

```
models         4
observers      1
policies       4
events         1
listeners      1
jobs           2
commands       1
notifications  0
services       2
actions        0
middleware     2
requests       7
resources      4
controllers    4
routes         17
schedules      2
```

With a name it lists that registry's entries, the domain each is filed under, and the file generated from it:

```
$ highlevel registry listeners
SendReceiptOnOrderCreated  Sales  OrderCreated -> job SendReceipt, async
    app/Domains/Sales/Listeners/SendReceiptOnOrderCreated.php
```

With `--json` each entry is given exactly as `app.json` holds it. `notifications` and `actions` are empty in v0.1.

### `highlevel schedule list` — v0.1

Lists every schedule: the cadence as written, its cron form, the job, the run mode, the timezone, and notes such as `paused`.

### `highlevel schedule run <Job> [--queue]` — v0.1

Runs a job once, now, in this process, the way a schedule would start it: `highlevel schedule run PruneDrafts`. The job must take no parameters; it does not need a schedule. What runs is the code as last applied, so a job added since then asks for `highlevel apply` first.

The job's output is passed through. A job that throws makes the command fail with exit code 1 and the exception's class and message. `--queue` hands the job to the queue workers instead and returns at once. With `--json` the answer holds `ok`, `job`, `ran` (`sync` or `queued`), `duration_ms` and the job's `output`.

It needs PHP and the Laravel app around the entries.

## Writing

### `highlevel apply [--lang <lang>]` — v0.1

Generates code. In order:

1. Checks the entries. Stops on any problem.
2. Writes a stub in PHP, Go and Rust for every native function that has none.
3. Stops if a native function has no real body in the target language, and lists them.
4. Builds the app manifest and makes the plan from it. Stops if the state cannot be trusted, a generated file has escaped, a change would lose data, or an API change would break clients.
5. Writes the files and the state: `app.json`, `schema.json`, `files.json` and the batch record.
6. Edits files of yours in place, a few lines each, where the generated code has to be reached from code that is yours: the provider list, the starter kit's files the pages reach into, and in Go and Rust the files that pass the app through the generated code. Every one is listed below. Each is made once: a second `apply` changes nothing, and taking a feature out takes its lines back out. Where a file is not as the kit made it, the line is left out and a `Next:` line says what to add by hand.
7. When the folder is a Laravel app with its packages installed, routes not cached and PHP on the path, boots the app once and warns of every route of yours that shares a method and an address with a generated one, with the file it is in and which of the two Laravel keeps. An app that does not start is reported, not fatal.

A file that is yours once written (your class over each generated model, policy, request and resource, and each `custom` component) is written when it is missing and otherwise left alone. The plan marks it `yours from now on` the first time.

Once done, it sums up in a few lines: how many files it created, updated and deleted, each schema change, how many API changes and how many of them break clients, and the files with something to say (ejected ones, `·`, and those of yours it edited, `≈`). `--verbose` prints the whole plan instead, file by file, as `plan` does.

```
$ highlevel apply
Applied for shop (php): 2 files created, 23 updated, 140 unchanged.
Schema, batch 2: add column orders.gift.
API: 5 changes.
(`highlevel apply --verbose` lists every file.)
```

When it stops, it says why, one problem to a line, and changes nothing:

```
$ highlevel apply
error: 1 file changed by hand stands in the way (marked `!`):
  ! app/Highlevel/Generated/Domains/Sales/Models/Order.php   (escaped: edited by hand since it was generated)
`highlevel diff app/Highlevel/Generated/Domains/Sales/Models/Order.php` shows the change. Then one of:
  - move the change where Highlevel does not write, into app/Domains/Sales/Models/Order.php, the class of yours over app/Highlevel/Generated/Domains/Sales/Models/Order.php; or into the entries or a native function, and apply again;
  - eject the file, to keep it as it is and write it yourself from now on: `highlevel eject app/Highlevel/Generated/Domains/Sales/Models/Order.php` (a generated base also takes --base, and then no longer follows the entries);
  - overwrite the change with what Highlevel writes: `highlevel apply --force`.
Nothing was changed.
(`highlevel plan` shows the whole plan.)
```

A change that loses data, or one that breaks clients of the API, is listed a change to a line, followed by the flag that allows it.

| Option | Meaning |
| --- | --- |
| `--lang <php\|go\|rust>` | Language to generate. Default: the first of the app's targets. |
| `--allow-stubs` | Generate although some native functions are stubs. A stub fails with "not written yet" when called. `highlevel dev` always allows it. |
| `--allow-destructive` | Allow changes that drop a table or a column. |
| `--allow-breaking` | Allow API changes that break existing clients: a removed route, field, filter or sort, or a route that guests can no longer call. |
| `--force` | Overwrite escaped files. |
| `--verbose`, `-v` | Print the whole plan, file by file, not only the summary. |
| `--no-app` | Write the code although the folder holds no app of that language. Without it, the first `apply` in a language refuses and says how to make the app. |

After writing, `apply` says what is left to do, in lines that start with `Next:`. A step that comes with a change (build the pages, migrate, run `conform`) is said each time a change calls for it. A standing step (a package to install, a line in `.env` or in the User model) is said once; later applies count what is still open and point to `highlevel doctor`.

#### Files of yours that `apply` edits

These are every edit `apply` makes outside the files it generates. Each is a few lines, made only where the file is as the kit wrote it, and `plan` lists the ones still to come (`≈`).

In a Laravel app (php-react):

| File | What changes | When |
| --- | --- | --- |
| `bootstrap/providers.php` | `HighlevelServiceProvider` registered, its class imported. | Always. |
| `app/Concerns/ProfileValidationRules.php` | Sign-up and the profile check an email address with `new Email` in place of Laravel's `email`, as the API does. | Always. |
| `resources/css/app.css` | `@import './highlevel.css';`, the design tokens. | With pages. |
| `resources/js/components/app-sidebar.tsx` | `<HighlevelNav />`, the `<Sidebar>`'s `variant` and `collapsible`, the kit's links to its repository and documentation taken out, the app's logo. | With pages; the logo with a brand. |
| `resources/js/components/app-header.tsx` | The menus, the light and dark switch, the notification bell, the kit's links taken out, the app's logo and mark. | With pages; the logo with a brand. |
| `resources/js/components/app-sidebar-header.tsx` | The notification bell. | With pages. |
| `resources/js/layouts/app-layout.tsx` | The layout the app is drawn in. | With pages. |
| `resources/js/app.tsx` | Visitors kept in the modes the app has. | With pages. |
| `resources/js/components/appearance-tabs.tsx` | Only the app's modes offered. | With pages. |
| `resources/js/layouts/settings/layout.tsx` | Appearance listed only when there is a mode to choose. | With pages. |
| `resources/js/layouts/auth/auth-card-layout.tsx`, `auth-simple-layout.tsx`, `auth-split-layout.tsx` | The app's mark in place of the kit's. | With a brand that has a mark. |
| `resources/views/app.blade.php` | The app's icons in the page head. | With a brand that draws an icon. |

In a Go app (go-react):

| File | What changes | When |
| --- | --- | --- |
| `bootstrap/app.go` | The kit's options passed through `withHighlevel(…)`. | Always. |
| `models/user.go` | A `Role` field on User. | When an access rule names a role. |
| `resources/js/app.tsx` | The pages drawn in the kit's shell, as php-react draws them; the app's modes. | With pages. |
| `resources/views/app.html` | Each page opened in the mode the app keeps; the app's icon. | With pages. |
| `resources/css/app.css` | The design tokens. | With pages. |

In a Rust app (rust-react):

| File | What changes | When |
| --- | --- | --- |
| `src/lib.rs` | `pub mod highlevel;`, the module the app's Rust is written in. | Always. |
| `src/models/mod.rs` | The app's models declared beside the kit's. | Always. |
| `src/routes/mod.rs`, `src/http/handlers/mod.rs` | The modules of the app's routes and handlers declared, for its APIs and its pages. | The routes always; the APIs' handlers with an API; the pages' with pages. |
| `src/app.rs` | The application passed through `with_highlevel(…)`; the appearance and sidebar cookies read as php-react reads them. | Always; the cookies with pages. |
| `src/models/user.rs` | A `role` field on User. | When an access rule names a role. |
| `Cargo.toml` | laravel-rust's features for the app's database drivers, and what the bridges need. | Always. |
| `resources/js/app.tsx`, `resources/views/app.html`, `resources/css/app.css` | As in Go. | With pages. |
| `src/http/middleware/handle_inertia_requests.rs` | The user signed in and the sidebar's state shared with every page. | With pages. |
| `src/routes/web.rs` | The kit's shell and the app's pages served. | With pages. |

In Go and Rust the kit has no sidebar, header or settings pages of its own: the first `apply` with pages writes php-react's, as yours from now on (`+` in the plan), wired as in a Laravel app.

### `highlevel eject <file|entry>…` — v0.4

Takes generated files out of Highlevel's hands: a file by its path, or every file written from an entry, named as `registry` names it (`models/Order`, `controllers/v1/OrderController`). Each loses the header that says it is generated, is never written again and is never escaped. When what Highlevel would write for it changes, `plan` and `apply` say so once, as a note (`·`). An ejected file nothing generates any more is let go of. Migrations and `highlevel/state` cannot be ejected.

A class of yours over a generated one (a model, policy, request or resource) is yours already: Highlevel wrote it once and never writes it again, so `eject` leaves it as it is and says so. The generated base it extends is what keeps it in step with the entries, so `eject` takes that base, by entry or by path, only with `--base`; without it, it says what the base does, names the entry's other files to eject instead, and changes nothing:

```
$ highlevel eject models/Order
error: app/Domains/Sales/Models/Order.php is yours already: Highlevel wrote it once and never writes it again, so your code goes there as it is.
app/Highlevel/Generated/Domains/Sales/Models/Order.php is the generated base it extends, which keeps it in step with the entries. Ejected, it would stop following them: a field renamed or removed later would leave it reaching for a column that is gone.
Pass --base to eject the base all the same. To eject only the other files, name them: highlevel eject database/factories/Domains/Sales/OrderFactory.php.
Nothing was changed.
```

Once a model's files are ejected, `rename` and `remove` note those that name what they change, and when a schema change touches the model's table, `plan` and `apply` end with a warning naming them (`ejected_behind` with `--json`).

`highlevel eject --all` says what leaving would do; `--all --yes` does it: every file Highlevel wrote loses its header, and `highlevel/state` goes. The code keeps working. The entries in `highlevel/` stay, and so does `highlevel/native`, which the code loads.

### `highlevel add …` — v0.1

Each `add` builds the new or changed entry, checks the whole app with it, as `check` does, and writes only if the result is valid. So what `plan` would refuse, such as a required field with no default on a table that already exists, is refused when it is made, with the same message. It is a shorthand: everything it writes is plain JSON that can be written or edited by hand. The console and the agent interface call the same operations.

```
highlevel add model Order number:text:unique total:money status:enum(draft,paid)=draft customer:Customer --domain Sales
highlevel add field Order note:longtext?
highlevel add field Product labels:tags(new,sale,gift):max(3)
highlevel add field Product manual:file?:accept(pdf):max(4096)
highlevel add policy Order list,show=authenticated delete=role:admin
highlevel add resource Order --fields id,number,total --filter status --sort total
highlevel add native send_receipt --param order:Order --uses mail
highlevel add job SendReceipt --param order:Order --retries 3 --do "send_receipt(order)" --do "log.info(order.number)"
highlevel add hook Order created SendReceipt
highlevel add notification OrderPaid --to Customer --param order:Order --subject "Order {order.number} is paid" --line "Thank you, {recipient.name}."
highlevel add action PayOrder --param order:Order --returns Order --domain Sales \
    --do '{"fail": "Only a draft can be paid.", "status": 409, "when": {"call": "is.not", "args": [{"call": "is.equal", "args": ["$order.status", "draft"]}]}}' \
    --do '{"update": "$order", "set": {"status": "paid"}}' \
    --do '{"notify": "$order.customer", "with": "OrderPaid", "args": ["$order"]}' \
    --do '{"return": "$order"}'
highlevel add endpoint Order pay PayOrder --allow owner:owner,role:admin
highlevel add schedule "daily at 02:00" PruneDrafts
highlevel add term Order.total "What the customer pays, tax included."
highlevel add page Overview --icon LayoutDashboard --range 30d
highlevel add block Overview stat model=Order measure=sum:total format=money label=Revenue range=page compare=true
```

`--domain Sales` files the entry under that domain: the JSON goes to `highlevel/domains/sales/`, and the code is generated under `app/Domains/Sales/`.

Fields are written `name:type`, then any rules, then an optional default: `sku:text:unique`, `quantity:integer:min(1)=1`, `note:text?`. A capitalised type is a relation: `customer:Customer`, `items:OrderItem[]`. `tags(a,b)` is tags that may only be those words; `accept(pdf,docx)` names the kinds of file a `file` or `image` takes. For tags `min` and `max` count them; for a file `max` is its size in kilobytes. A file field needs the `storage` primitive.

A step that calls a function can be written as a call: `fn(a, b)`, `result = fn(a)` to name what it returns, and `fn(a) when result` to run it only when an earlier result is true. A bare word is a reference to a parameter or an earlier result (`order`, `order.customer.email`); numbers, `true`, `false` and quoted text are values. Any other step (`if`, `each`, `query`, `create`, `update`, `notify`, `return`, `fail` and the rest) is given as its JSON, exactly as the entry holds it; the steps are described in `highlevel/skills/spec.md`. A `--do` that starts with `{` is read as JSON.

| Command | Writes | Options |
| --- | --- | --- |
| `add model <Name> [fields…]` | a model | `--domain Name` |
| `add field <Model> <field>` | a field on the model, in its responses and in its create and update requests, in every API that serves it; a file field turns on `storage` when the app has none | `--no-show` keeps it out of the responses (and so the table), `--no-ask` out of the requests (and so the forms) |
| `add policy <Model> <operations>=<who>…` | the model's policy, or more rules on it | who is `public`, `authenticated`, `role:<name>` or `owner:<field>`; several separated by commas |
| `add api <version>` | an API version, or a change to one | `--auth token\|none`, `--register`, `--no-register` |
| `add resource <Model>` | the requests, the resource and the controller. For a model the API serves already, a change to them: each list given takes the place of the one it has | `--api v1`, `--fields` (what responses show), `--ask` (what the requests take), `--only` (default `list,show,create,update,delete`; each needs a rule in the model's policy, so leave `delete` out or add one first: `add policy Order delete=role:admin`), `--filter`, `--sort` |
| `add search <Model> <fields…>` | the fields a search looks in, and the `search` primitive when the app has none | `--engine database\|collection\|meilisearch` |
| `add native <name>` | a service, and its stubs | `--param name:type` (repeat), `--returns type`, `--uses a,b` |
| `add job <Name>` | a job, and a command when it takes no parameters | `--domain Name`, `--param name:type` (repeat), `--sync`, `--timeout n`, `--queue q`, `--retries n`, `--do "fn(args)"` (repeat) |
| `add action <Name>` | an action | `--domain Name`, `--param name:type` (repeat; `Order[]` is a list), `--returns type` (`Order[]` for a list, `Order?` when it may be nothing), `--do <step>` (repeat), `--no-transaction` |
| `add notification <Name>` | a notification | `--domain Name`, `--to Model`, `--param name:type` (repeat), `--via mail,database`, `--subject`, `--line` (repeat), `--action-text` and `--action-url`, `--data key=value` (repeat), `--notice-title`, `--notice-body`, `--notice-url` and `--tone` for what the bell shows of a stored one, `--queued` |
| `add endpoint <Model> <name> <Action>` | an endpoint on the model's controller, and its policy rule with `--allow` | `--api v1`, `--method get\|post\|put\|patch\|delete`, `--collection`, `--allow <who>` (needed unless the policy already has a rule for the endpoint) |
| `add hook <Model> <created\|updated\|deleted> <Job>` | an event and a listener | `--sync` |
| `add schedule "<cadence>" <Job>` | a schedule | `--sync`, `--timezone tz` |
| `add term <term> "<text>"` | a glossary term | the term is an entry's name, `Model.field`, or `Job.1` for the first step of a job or an action |
| `add ui` | the app's own pages, or a change to their kit, API or path (v0.4) | `--kit react`, `--api v1`, `--prefix admin` (`/` for none) |
| `add page <Name>` | a page of its own, with a header to start from (v0.4) | `--title`, `--path`, `--icon Name` (lucide), `--range 7d\|30d\|90d\|12m\|all`, `--allow <who>` (repeat), `--no-nav`, `--domain Name` |
| `add block <Page> <block…>` | a block on a page: its type and `prop=value` pairs (`chart model=Order x=created_at`), or its JSON. It is given an id from its title, label or type. A model's page (`Order.list`) is written out from its default blocks first (v0.4) | `--into <id>` (a grid, a section, or a tabs block with `--tab <label>`), `--before <id>` |
| `add test <Action> "<name>"` | a test on the action, or a new version of the one with that name | `--given <json>`, `--records <json>`, `--pretend <json>`, `--as who`, `--now moment`; what is expected: `--returns <value>`, `--fails "<message>"` with `--status n`, `--leaves <json>` (the records afterwards), `--tells <Notification>` and `--starts <Job>` (repeat; `none` for nothing) |

`add action`, `add notification`, `add endpoint` and `add test` arrived in v0.3, `add page` and `add block` in v0.4.

`add field` does what the console's Add field form does with its two boxes ticked, and says where the field went:

```
$ highlevel add field Order gift:boolean=false
Added field Order.gift, in OrderResource, both requests and the Order.list table
```

The table is the model's list page: a table that names its own columns gets the field as its last column, and the default table shows the first six fields its response shows, so a note says how to name the columns when the field would not be among them. The forms ask for whatever the requests take, so the field reaches them too. A model that no API serves yet gets a note naming `add resource`.

`add resource` on a model the API already serves changes what is there instead of refusing: `highlevel add resource Order --fields id,number,total,gift` sets what its responses show, `--ask number,total,gift` what both requests take, and `--only` its operations, adding or removing the create and update requests with them. It says what changed: `Changed Order in api v1: OrderResource shows id, number, total, gift`.

### `highlevel remove …` — v0.1

Takes something out, together with what exists only for it. Anything else that still refers to it stops the removal, and `check`'s report says what.

| Command | Also removes |
| --- | --- |
| `remove model <Name>` | its policy, events and their listeners, API entries, glossary terms, and the `has_many` fields that list it |
| `remove field <Model> <field>` | the field from requests, resources, filters and sorts, and its glossary term |
| `remove policy <Model> [operations…]` | only the rules named, or the whole policy when none is |
| `remove resource <Model>` | the controller, the resource and the requests (`--api v1`) |
| `remove api <version>` | every controller, resource and request in it |
| `remove search <Model> [fields…]` | only the fields named, or the whole search when none is |
| `remove native <name>` | its stubs. A body written by hand is kept, and the command says where |
| `remove job <Name>` | its command, the listeners that start it, its schedules, and events nothing else listens to |
| `remove action <Name>` | its glossary terms. An endpoint that serves it, or a step that calls it, stops the removal |
| `remove notification <Name>` | its glossary term. A step that sends it stops the removal |
| `remove endpoint <Model> <name>` | its policy rule (`--api v1`) |
| `remove hook <Model> <created\|updated\|deleted> <Job>` | the event, when nothing else listens to it |
| `remove schedule <Job> ["<cadence>"]` | the cadence is needed when the job has several schedules |
| `remove term <term>` | |
| `remove test <Action> "<name>"` | |
| `remove ui` | the design tokens and icons with it; the pages go at the next `apply` |
| `remove page <Name>` | a page of its own, with its blocks. For a model's page (`Order.list`), its entry: the page draws its default blocks again |
| `remove block <Page> <id>` | the blocks inside it |

Removing a model or a field drops its table or column at the next `apply`, which asks for `--allow-destructive`.

Code written by hand is never rewritten. When a body in `highlevel/native/` names the model or field that is removed or renamed, the command ends with a note for each such file: `Note: highlevel/native/prune_drafts.php is written by hand and names `Order`; change it there yourself.` An ejected file that names it gets the same note, since Highlevel no longer writes it (for a field, an ejected file that names the field and its model). With `--json` the notes are the `notes` list.

### `highlevel rename …` — v0.1

Renames something everywhere it is named, and keeps its data.

| Command | Follows it |
| --- | --- |
| `rename model <Old> <New>` | relations and parameters of that type, and the entries `add` named after it: `OrderPolicy`, `OrderCreated`, `StoreOrderRequest`, `OrderResource`, `OrderController`, their listeners, files and glossary terms |
| `rename field <Model> <old> <new>` | requests, resources (including `customer.name` paths in other resources), filters, sorts, `owner:` rules, and the glossary; in the steps of jobs and actions, at any depth, `$record.field` references, `where`, `set` and `sort`, and `Order.total` in a `sum`; in notifications, `{order.field}` in their texts; in the tests of actions, the records given and expected |
| `rename job <Old> <New>` | its command and signature, listeners, schedules, the `dispatch` steps that start it, and glossary terms |
| `rename action <Old> <New>` | the steps that call it, the endpoints that serve it, and glossary terms |
| `rename notification <Old> <New>` | the `notify` steps that send it, and its glossary term |
| `rename native <old> <new>` | every step that calls it, the glossary, and its bodies in `highlevel/native/` |

A renamed model or field records its old name as `"was"`. At the next `apply` the table or column is renamed, with its rows, its indexes and its foreign keys, instead of being dropped and created. The model's routes change with its name, so `apply` asks for `--allow-breaking`.

### `highlevel change field <Model> <field>` — v0.1

Gives a field a new definition, written as for `add field`: `highlevel change field Order note:text=none`. The column is changed in place at the next `apply`.

| Change | Needs |
| --- | --- |
| A wider type (`integer` to `decimal`, `text` to `longtext`, `date` to `datetime`, anything to text) | nothing |
| A narrower type (`longtext` to `text`, `decimal` to `integer`, text to a number) | `--allow-destructive`; values that do not fit are cut or refused by the database |
| Optional to required | a default, which rows with no value are given first |
| Unique, a default, or an index for a filter or sort | nothing |
| A relation pointed at another model | not possible in place: add a new field |

### `highlevel change block <Page> <id> [prop=value…]` — v0.4

Sets props of a block on a page: `highlevel change block Overview sales kind=line range=90d`. A value is read as JSON when it is JSON (`compare=true`, `columns='["number","total"]'`) and as text otherwise. `prop=null` takes a prop out, and the block does what its component does without it. A block keeps its type: remove it and add another. The ids are those `page show` gives.

Given no props, it moves the block: `--before <id>`, `--into <id>` (with `--tab <label>` for a tabs block), or `--last` for the end of the page, or of `--into`. A block cannot go into itself.

A model's page with no entry of its own is written out from its default blocks first, then changed.

### `highlevel write [<file>]` — v0.2

Writes an entry file as given, for an edit no other command makes: a job's steps, a resource's fields, a policy's rules. The whole app is checked with the new content first, and nothing is written unless it is valid. The entries do not have to be valid beforehand, so `write` can also repair them.

```
highlevel write highlevel/models/Order.json < Order.json
highlevel write highlevel/models/Order.json --content '{"kind": "model", "name": "Order", "fields": []}'
highlevel write highlevel/commands/RunPruneDrafts.json --delete
highlevel write < files.json
```

Without a file, standard input is a JSON object that maps each file to its content, or to `null` to delete it. All of them are written together or not at all, so entries that name each other can arrive at once: two models that relate to each other, or a controller with the request it needs.

Only entry files can be written: `.json` files under `highlevel/`, outside `state/`, `native/` and the other folders Highlevel keeps for itself. The content is one entry, or a list of entries.

## Running

### `highlevel dev` — v0.1

Runs everything for development and keeps the app in step with the entries: one command, like `expo start`. The entries are the source, the Laravel app is what is generated from them, and `dev` keeps the two together while you work.

```
dev   | App      http://127.0.0.1:8000
dev   | Console  http://127.0.0.1:7878/
dev   | Changes under highlevel/ are applied as they are made. Press Ctrl-C to stop.
```

It serves the [console](#the-console), and it starts three of Laravel's own processes and prints their output under a label each:

| Label | Process | Purpose |
| --- | --- | --- |
| `web` | `php artisan serve` | the app, on `http://127.0.0.1:8000` |
| `queue` | `php artisan queue:listen --tries=1` | runs queued jobs, each with the code as it is at that moment |
| `cron` | `php artisan schedule:work` | starts scheduled jobs when they are due |

Before they start, and again whenever a file in `highlevel/` changes (`state/` aside), it runs `highlevel apply --allow-stubs --allow-breaking` and then `php artisan migrate --force`. Nothing is restarted: the three processes read the code afresh for every request, job and minute.

When the entries are invalid, or a change would lose data, the problem is printed under `apply` and the app keeps running as it was last applied, until the next change. A stub is allowed here; it fails with "not written yet" when called. Each apply is summed up in a few lines, as `apply` sums up; `--verbose` lists every file.

A change that loses data waits for consent, and since a flag cannot reach a running `dev`, it says where to give it:

```
apply | error: this would lose data:
apply |   drop column orders.note
apply | `highlevel dev` asks first. To go ahead, in the console's Review (http://127.0.0.1:7878/), tick "Drop the tables and columns listed, and the data in them" and press Apply, which migrates the database too; or run `highlevel apply --allow-destructive`, then `php artisan migrate`, in another terminal. Or restart dev with --allow-destructive to allow it as you go.
```

The console served by `dev` knows where the app runs and shows it. A change made there is applied like any other. A change that waits for consent, such as a dropped column, is listed under its Review button; applying it there with the consent ticked also migrates the database.

| Option | Meaning |
| --- | --- |
| `--host <address>` | Address the app listens on. Default `127.0.0.1`. |
| `--port <n>` | Port the app listens on. Default `8000`. |
| `--no-queue` | Do not run a queue worker. |
| `--no-schedule` | Do not run the scheduler. |
| `--no-migrate` | Apply, but leave the database alone. |
| `--allow-destructive` | Let a change drop tables and columns, and the data in them. |
| `--no-console` | Do not serve the console. |
| `--console-port <n>` | Port the console listens on. Default `7878`; `0` picks a free one. |
| `--open` | Open the console in the browser. |
| `--verbose`, `-v` | List every file each apply writes, not only the summary. |

Ctrl-C stops it, with everything it started. If one of the three processes stops by itself, `dev` stops the others and exits with code 1. It needs PHP and the Laravel app around the entries.

## Pages

### `highlevel ui …` — v0.4

The app's own pages, drawn on top of the [shadcn Laravel starter kit](https://github.com/shadcn/laravel-starter-kits) (php-react: Laravel, Inertia, React, TypeScript, Tailwind and shadcn/ui). Make the app from the kit, then turn the pages on:

```
highlevel new shop                # all of the below, and the database
```

or, by hand, as the kit's README makes the app:

```
laravel new shop --react
cd shop && npx shadcn add shadcn/laravel-starter-kits/php-react
highlevel init
highlevel add ui                  # highlevel/ui.json
highlevel apply && npm run build
```

`highlevel new shop --lang go` (or `rust`) makes the same app on the go-react or rust-react kit.

In a folder without the kit (no `resources/js/app.tsx`), `add ui` still turns the pages on, and says that `apply` would write pages nothing shows and how to make the app from the kit. In a kit without the UI SDK's components, it gives the `npx shadcn add` command that adds them. `highlevel doctor` checks both again.

Each model with a controller in the API gets three pages in the kit's navigation, signed in, beside the kit's own Dashboard and Settings. Each is made of blocks (below), and these are the blocks it has until it is given others:

| Page | What it is |
| --- | --- |
| `/orders` (`Order.list`) | a header with the endpoints that work on the whole list as buttons, and a table: the resource's fields as columns, search, the filters and sorts the API allows, pages |
| `/orders/create` (`Order.create`) | a header and the form of the create request, with the control each type calls for; a relation is a picker that searches the records it can point to |
| `/orders/{id}` (`Order.record`) | a header with the record's endpoints as buttons (a dialog when they take input) and delete; the form of the update request beside the record's details; a table for each list of records that belong to it |

They are made of the API's own parts: its form requests, its resource and its policies, through a web controller of their own (`app/Http/Controllers/Web/`, under its domain when it has one) and the routes in `routes/highlevel/web.php`. What the policy does not allow is not shown. An endpoint that refuses says why in the kit's toast. The pages are ordinary TypeScript in `resources/js/pages/highlevel/` and `resources/js/components/highlevel/`, formatted and linted as the kit's own are, and reach the controllers through Wayfinder.

### Pages made of components — v0.4

A page is a list of blocks. A block is a component and its props: `{"type": "stat", "model": "Order", "measure": "sum:total", "label": "Revenue"}`. `highlevel components` lists the components; `highlevel components chart` gives each prop of one with its type, whether it is required, its default and its choices.

| | Components |
| --- | --- |
| Layout | `header` (the title, a line under it, buttons), `text`, `callout` (a note, with an icon for its tone), `grid` (1 to 4 columns; a block's `span` takes more than one), `section` (blocks under a heading), `tabs`, `divider` |
| Data | `stat` (a count, or a sum, average, least or most of a field; `compare` gives the change from the range before, `trend` a sparkline), `progress` (against a `target`), `chart` (`bar`, `line`, `area`, or `share`: one bar split into its parts; by date, by day, week or month, or by a field; `series` splits it), `table` (columns, search, filters, sorts, pages), `list`, `timeline`, `kanban` (a column for each value of an enum; a card moves between columns when the user may update it) |
| Records and input | `details` (the fields of a record's page), `form` (creates one, or changes the record of the page, through the model's request), `action` (an endpoint, with its input as a form) |
| Your own | `custom` (a React component of your own, in `resources/js/components/custom/`: written once as a stub, then yours; it is given the block's `props`) |

A data block reads the records of its `model` (on a model's own page, that model) that meet its `where`, written as a step's (`{"status": {"in": ["paid", "shipped"]}}`; `$record` is the record of a record's page). Its `range` (`7d`, `30d`, `90d`, `12m`, `all`) is over its `date` field; `page` follows the control above a page that has a `range`. Fields are named as the model has them, or through a relation: `customer.name`.

**Server components.** Every block that reads records is a method of its page's web controller: the records it is about, as an Eloquent query, given to `App\Highlevel\Blocks`, under the model's policy. A block the user may not list is not drawn. The page paints at once with its blocks' links and forms, and what they read comes after, as a deferred prop. Their APIs follow from the blocks: a table searched, sorted or paged, and a page whose range changes, ask `GET <page>/data/{block}`; a card moved on a board goes through `PATCH <page>/move/{block}`, checked against the policy's `update`; a relation's picker asks `GET _options/{model}`. None of it is written by hand.

A page of its own is a `page` entry with a name:

```json
{
  "kind": "page",
  "name": "Overview",
  "icon": "LayoutDashboard",
  "range": "30d",
  "blocks": [
    {"type": "header", "description": "How the shop is doing."},
    {"type": "grid", "columns": 4, "blocks": [
      {"type": "stat", "id": "revenue", "label": "Revenue", "model": "Order", "measure": "sum:total", "format": "money", "range": "page", "compare": true, "trend": true}
    ]},
    {"type": "chart", "title": "Orders by day", "model": "Order", "x": "created_at", "series": "status", "range": "page"}
  ]
}
```

It is at `/overview` unless `path` says otherwise, opens for signed-in users unless `allow` says who, as a policy writes it, and is in the sidebar unless `nav` is `false`. A model's page is changed by an entry that names it, `{"kind": "page", "resource": "Order", "view": "list", "blocks": […]}`, beside the model (`highlevel/domains/sales/pages/Order.list.json`); without one, it has its default blocks. A block without an `id` is known by its type, and the next of the same type by `_2`, `_3`: `grid`, `grid_2`.

| Command | Does |
| --- | --- |
| `components [name]` | the components, by group; with a name, its props |
| `page list` | every page: each model's three and the custom ones, with its address, its blocks, how many of them read records, and whether they are written or the defaults |
| `page show <Page>` | a page and its blocks, with every id, and under each block its props with every default filled in, written as `change block` takes them (`range=page  compare=true  where='{…}'`) |
| `page data <Page>` | what each block would read (below) |
| `add page`, `add block`, `change block`, `remove page`, `remove block` | change a page, block by block; see `add`, `change` and `remove` |

**`page data`: a dry run of a page.** The blocks are read as the generated controller reads them: the page's `allow`, each block's policy, its `where`, its range, and what it computes, in the shapes the page receives. Nothing is touched and no PHP is run. The records are made up: about a hundred of every model (twice that of one that belongs to another), made over the past year and most of them lately, each made after what it belongs to. Or the ones given:

```
highlevel page data Overview --range 90d
highlevel page data Order.record --record 3 --as staff
highlevel page data Order.list --query '{"records": {"search": "ada", "filter": {"status": ["paid"]}, "sort": "-total", "page": 2}}'
highlevel page data Overview --block revenue --now 2026-03-14 --records '{"Order": [{"id": 1, "total": 120, "status": "paid"}]}'
```

`--as` opens it as `guest`, a user's id or a role such as `staff` (left out, the first user it lets in); `--record` is the record of a record's page (the first); `--query` is what blocks are asked, by id. A block the user may not see says why it is hidden.

`apply` also writes each page as a PHPUnit test of the generated app, in `tests/Feature/Highlevel/Pages/{Page}Test.php` (`Order.list` is `OrderListTest`), held to this dry run. It starts from a smaller sample, eight of every model (sixteen of one that belongs to another), at the moment tests are played (2026-01-15 09:00). It checks that a guest is answered 401 by the page and by each of its blocks; that each user of the sample opens the page, drawn by the page's component, or is refused it and its blocks (403), as the dry run says; and, for each user it opens for, that the record a record's page shows and what each block reads are what the dry run shows and reads, a block hidden from the user reading nothing. Each table is then read each way it can be, by the first user it is shown to: each column it sorts by, both ways; a search in its own columns, and one through a relation; each filter, with a value taken from the records so that it narrows the rows without emptying them (a date filter both as a range and as one day); each view and each grouping; and a second page. Each read holds the records the dry run holds, in its order, and how many there are, with how many each value of a filter has, and each group's count and sums. A page is asked for as the browser asks for it once the app is loaded (with `X-Inertia`), so what is checked is what the page is given, not its HTML.

**Design tokens.** How the pages look is the kit's design tokens: the CSS variables shadcn/ui names `--primary`, `--background`, `--radius`, `--sidebar-primary`, `--chart-1` and so on, in a light and a dark set. The app keeps only the tokens it changes, in `highlevel/ui.json`, and `apply` lays them over the kit's in `resources/css/highlevel.css`. That file's selectors (`html:root`, `html.dark`) weigh a little more than the kit's, so whatever order the stylesheets load in, a token set by the app wins and every other keeps the kit's value. A light token changes light mode only, a dark one dark mode only; a `theme` token (`font-sans`, or a name of your own such as `font-heading`) holds in both and is given to Tailwind's `@theme`, so it makes classes.

```json
{
  "kind": "ui",
  "kit": "react",
  "api": "v1",
  "prefix": "admin",
  "tokens": {
    "theme": { "font-sans": "Inter, sans-serif" },
    "light": { "primary": "oklch(0.546 0.245 262.881)", "radius": "0.5rem" },
    "dark": { "primary": "oklch(0.707 0.165 254.624)" }
  },
  "icons": { "Order": "Receipt" }
}
```

A token is any CSS value; one that could reach out of its declaration (`;`, `{`, `}`, `<`, `>`, `\`, a line break, unbalanced brackets or quotes) is refused. Bare HSL channels, as older shadcn themes give them (`222.2 47.4% 11.2%`), are written as `hsl(…)`.

**Themes made for shadcn.** Highlevel's tokens are shadcn's registry format, so a theme from [tweakcn](https://tweakcn.com) or [ui.shadcn.com/themes](https://ui.shadcn.com/themes), or any `registry:theme` item, comes in as it is, and the app's tokens go out as one that `npx shadcn add` takes in another project.

| Command | Does |
| --- | --- |
| `ui show` | the pages (model, path, which pages, which endpoints, the icon), the navigation and its links as `apply` writes them, the modes, and every token: the value, the kit's, and whether the app sets it |
| `ui token <name> <value> [--mode light\|dark\|theme]` | sets a token over the kit's. A value the kit already has is left out |
| `ui token <name> --reset [--mode …]` | gives a token back to the kit |
| `ui import <file\|-> [--merge]`, `ui import --theme '<json>'` | brings in a theme: a registry item (`{"type": "registry:theme", "cssVars": {…}}`) or its `cssVars`. It takes the place of the tokens there are, or with `--merge` is laid over them |
| `ui export` | prints the tokens as a registry item, whole (every token the pages use), with the `$schema` of shadcn's registry |
| `ui icon <Model> <Icon>`, `ui icon <Model> --reset` | the model's icon in the navigation, by its [lucide](https://lucide.dev) name |

**Navigation, light and dark.** The pages are listed in the kit's sidebar, down the side, or in its header, across the top; both are the kit's own layouts. In the sidebar each domain's pages are under its name; in the header a domain of more than one page is a menu, and every other page a link. The pages of their own come first, then each model's list. Whether the app has a dark mode is a choice too: without one, every page is light whatever the computer says, Settings offers no other mode, and a visitor with dark stored is kept in light. With one, a switch of light, dark and system sits at the foot of the sidebar or among the header's buttons, unless it is left to Settings.

| Command | Does |
| --- | --- |
| `ui nav [sidebar\|header] [--variant inset\|sidebar\|floating] [--collapsible icon\|offcanvas\|none] [--groups\|--no-groups]` | the navigation. The variant is the sidebar's look (inset: the page sits on the sidebar's colour; sidebar: edge to edge; floating: a card of its own), and `--collapsible` what its button does (closes it to its icons, slides it away, or there is no button). A sidebar setting made in the header layout is kept for when the sidebar is drawn again |
| `ui appearance [--dark\|--no-dark] [--default system\|light\|dark] [--toggle\|--no-toggle]` | light and dark: whether the app has a dark mode, the mode a first visit opens in, and whether the switch is in the navigation. A dark start without a dark mode is refused |
| `ui shape [--radius 0.5rem\|8px] [--density compact\|default\|comfortable\|0.75–1.25] [--shadows flat\|kit\|raised]` | the shape of the pages, as tokens: how round the corners are (`radius`), how close things sit (Tailwind's `spacing`, the step `p-4`, `gap-4` and `h-9` are counted in, as a share of the kit's 0.25rem), and how shadows fall (`shadow-2xs` to `shadow-2xl`, in light and dark). `flat` lays buttons, fields and cards flat and keeps the shadows of menus and dialogs; `raised` makes them softer and wider, and darker in dark mode. Alone, it says what the shape is |
| `ui brand [--letters S \| --icon ShoppingBag \| --image <file> \| --kit-mark] [--image-dark <file> \| --no-image-dark] [--name <text> \| --no-name \| --app-name] [--tile\|--no-tile] [--favicon\|--no-favicon] [--reset]` | the app's mark where the kit draws its logo, the name beside it, and the browser's icon drawn from it. A new mark takes the place of the one there was. An image (SVG, PNG, JPEG, WebP or GIF, at most 1 MB) is brought into `highlevel/brand/` as SVG; `--image-data` and `--image-dark-data` take it as a `data:` URL instead of a file. An SVG that could run or load anything is refused, and so is an icon lucide-react does not have, once it is installed. Alone, it says what the brand is |

What only says the same as the kit is left out of `highlevel/ui.json`. `apply` writes the header's menus and the switches beside the sidebar's groups, in `resources/js/components/highlevel/`, and wires them into the kit's files with one-line changes: the layout `resources/js/layouts/app-layout.tsx` imports, the `<Sidebar>`'s `variant` and `collapsible`, the menus, the switch and the notification bell in `app-header.tsx`, the bell at the end of the bar above each page in `app-sidebar-header.tsx` (it draws nothing until the app keeps notifications for its users), the modes kept in `app.tsx`, the Appearance tab and its Settings link left out when there is one mode, and the kit's two links to its own repository and documentation taken out of the sidebar and the header (they are the kit's, left for an app to replace; a list the app has changed is kept). With pages or without, the kit's sign-up and profile check an email address with `new Email` in place of Laravel's `email` (`app/Concerns/ProfileValidationRules.php`), so the app takes the same addresses on its web pages as in its API and in every language. A second `apply` changes nothing, and removing the pages takes the lines back out. `plan` lists each change still to come, marked `≈`, and every one is in the table under `apply`. A kit file changed so that a line has no place to go is left alone, with a note saying what to add by hand. When the modes are not the kit's, the service provider gives the page's first paint a mode the app has, from the `appearance` cookie, so it never flashes dark.

The brand is written to `resources/js/components/highlevel/brand.tsx` (the logo with its name) and `brand-mark.tsx` (the mark alone), which take the places of the kit's `app-logo` and `app-logo-icon` with one import changed in `app-sidebar.tsx`, `app-header.tsx` and the three sign-in layouts. Its images are served from `public/highlevel/brand/`, and the browser's icon is `public/highlevel/favicon.svg`, linked by `resources/views/highlevel/icons.blade.php`, which one `@include` puts in place of the kit's three icon links in `app.blade.php`. Each file's address carries a hash of it, so a browser never keeps an old one. Giving the brand back to the kit restores its imports and links.

The prefix may not be a path the kit serves itself (`dashboard`, `settings`, `login`, `register`, `user`, `api` and the rest), nor, without a prefix, may a model's path.

React first. The kit's Vue and Svelte versions are planned: `"kit": "vue"` is refused with "not generated yet".

## The console

### `highlevel console` — v0.2

The app composed in the browser. It is the main way to use Highlevel: everything the command line does, drawn.

```
highlevel console            # http://127.0.0.1:7878/
highlevel dev                # the same console, with the app running beside it
```

The page is built into the binary; nothing is installed or downloaded. It follows the computer's light or dark. Its look is neutral greys, hairlines and spacing: colour is kept for state (valid, failing, waiting, running) and for the data, and its one accent marks what is selected or has focus. It reads the entries and changes them only through the operations on this page, each run exactly as its command would be, so every check and every refusal is the same. What a refusal says is shown where you are working, and nothing is written.

**The wizard.** In a folder with no project, or a project with no models, the console opens as a wizard of six steps: the app (name, language: PHP, Go or Rust, time zone, database), its services (queue, scheduler, mail, search, cache, storage), the API (sign-in, registration, version), the models with their fields (from nothing, or from an example), each model's policy and whether the app has pages (`add ui`), and a last step that lists what will be written, each with the command or the file that does the same, and writes it. The language is the first of the app's `targets`. When the folder is not yet an app of that language, the wizard ends with the commands that make the app around the entries: the framework's installer wants a folder of its own, so `highlevel/` is set aside while `laravel new <name> --react` (`--go`, `--rust`) runs, or `composer create-project laravel/laravel <name>` for a PHP API without pages, and put back after; with pages, `npx shadcn add shadcn/laravel-starter-kits/<kit>` adds the kit's components; then `highlevel dev` for PHP, or `highlevel apply`, the app's `migrate` and the kit's `npm run dev` for Go and Rust. The storyboard's notice gives the same commands until the app is there. The wizard can be opened again from the storyboard.

**Storyboards.** After that, every model is a lane of seven frames, each what is made from it:

| Frame | Shows | Changes |
| --- | --- | --- |
| Model | its fields, types, rules and relations | add, change, rename and remove fields; what it means; search; rename or remove the model |
| Table | the list its resource draws: columns, filters, sorting, search, sample rows, the endpoint behind it | columns and their order, filters, sorts, which operations are in the API; adding its resource (`add resource`) when it has none |
| New form | the inputs of its create request | which inputs, in which order |
| Edit form | the inputs of its update request | the same |
| Policy | who may list, show, create, update and delete | add and remove: anyone, signed-in users, a role, its owner |
| Hooks | the jobs started when a record is created, updated or deleted: each hook an event and a listener | add and remove |
| Endpoints | what can be done with a record beyond the usual five: a button for each endpoint, the action it runs and who may | add and remove endpoints; start a new action for the model |

The seven frames are laid out in one row, or in two or three, whichever is the first the window shows at nine tenths of their size or more; a job's or an action's steps wrap at the same width. Zooming by hand keeps the rows as they are. A role is named as a role (`admin role`), as the policy names it.

Every job is a lane: what starts it (a hook, a schedule, a command), then one frame per step, in words: `orders = all Orders where status = "paid"`, `for each order in orders` with the steps inside it, `tell order.owner: OrderShipped(order)`. Every action is a lane of the same kind (v0.3): what calls it (the endpoints that serve it, the steps that call it), what it is given and gives back, then its steps. Every notification is drawn as what it is: who sends it, the mail as it will read, and what is kept in the app.

Steps are added, changed, reordered and removed in the job's or the action's panel. Each kind of step has a form of its own: the function and its arguments; the model, the conditions and the order of a query; the fields a `create` or an `update` sets; the job to start; the notification and who it goes to. `if` and `each` hold steps of their own, edited in place, blocks inside blocks. A condition is two values and a comparison, or written out when it is more than that. The form lists what can be referred to at that point: the parameters, and what earlier steps kept.

Functions, the app's settings and each entry's raw JSON have panels of their own.

**The art board.** The storyboards are laid out on one surface. Drag it to move around, hold Ctrl or Cmd and scroll to zoom around the pointer, or use the tools in the corner: `+` and `-` zoom, `0` is actual size, `F` fits everything. A map of the whole board sits in the other corner with the part in view marked on it; click or drag in it to go there. The list on the left brings a lane into view. Each view keeps its own zoom and place.

**Entry points.** The second view, next to Storyboard, lists every way into the app and draws what happens then:

| Entry point | Drawn as |
| --- | --- |
| An endpoint of the API | the method and path, then each thing in the request's way with the status it refuses with: the throttle (429), signed in (401), finding the record (404), the policy's rule (403), what is sent or asked for (422); then the work, and the answer with its status and fields |
| Signing in | `register`, `login`, `logout` and `me`, the same way |
| A schedule | when it fires and in which time zone, then the job |
| A command | its line (`php artisan job:prune-drafts`, `go run . …` in Go, `cargo run -- …` in Rust), then the job |
| An event | a record created, updated or deleted, then each job that listens |

An action or a job is a box around its steps, one card per step, with `if`, `else` and `for each` as boxes inside it. What a step sets off is drawn to its right on a dashed line: the job a `dispatch` starts, the notification a `notify` sends, the event a `create`, `update` or `delete` raises and the jobs listening to it, each followed as far as it goes. A `fail` shows the status it answers with. An action called by a step is drawn in place, so one picture holds everything a request can cause. The list on the left filters as you type. Clicking a card opens the panel where it is decided: a step in its action or job, a check in the Policy frame, the inputs in the form.

**Composing.** A workflow is built where it is drawn. `+ New entry point` makes a way in together with the work behind it, in one form: a request to the API (the model, one record or all of them, the endpoint's name and method, who may call it, and the action it runs), a schedule (when, and the job it starts) or a hook (which model, when, and the job that listens). The form takes the first step; the entries it needs are written together, and if the way in is refused the work made for it is taken back. The new workflow comes into view with the form for its next step open.

Every box of steps has a plus on the line between two steps, before the first and after the last. It opens the form for a step at exactly that place, inside an `if` or a `for each` as well. A step is changed, moved or removed from its card. Then press play.

**Functions.** The third view is the function library: everything a step can call. Your actions come first, each with its signature, what it is for, how many steps it has, where it is used and how its tests stand (`3 tests pass`, `1 of 3 fails`, `no tests`); then your native functions, written or still a stub; then the standard ones by family (`str`, `num`, `is`, `list`, `date`, `auth`, `log`, `mail`, `cache`, `http`, `storage`). A box at the top filters as you type. `+ New function` composes an action: its name, what it is given and gives back, and its first step; the rest of its steps are added in its panel or on its workflow.

Opening a standard or a native function shows what it takes, and calls it with the arguments you type: `fn call`, a dry run. A native function answers with what you say it returns.

Opening an action shows its steps and, under them, its tests. `+ Test` takes what the action is given, the records it starts from and what is expected. `Try it` plays that as a dry run and shows what happened: the answer, the records written, the mail, the jobs. `Expect exactly this` turns what happened into the expectation, to be trimmed to what matters. The tests are played again each time the entries change, whoever changes them: a step edited in the console, by an agent, or in the file. A test that no longer holds turns red on the action's card and in its panel, and says what happened in place of what it expected.

**Play.** Every entry point has a play button. It runs `highlevel try` on it and plays the result back over the workflow, card by card: each card that was reached says what happened there (who was signed in, which record was found, what a step read or wrote, what a condition came to), a step that was skipped or a branch that was not taken is marked so, the check or step that refused is marked in red, and what was never reached steps back. Boxes show whether their job ran in place or from the queue, and whether an action's writes were kept or undone. A loop shows its last round and how many there were. A command is played as `try command <name>`, run in place or with `--queue`, and shows its exit code and what it prints; a schedule is played as `try schedule`, the scheduler at the next minute that schedule is due (in UTC, each task read on the clock of its own time zone), or at a minute you give, and says which tasks are due then.

The panel beside it holds the rest: the answer with its status and body, what the run would do (records stored, changed and deleted, each notification as the mail it would send, jobs, log lines), every round step by step, and the scenario. Change the scenario and play again: who calls (each sample user, or nobody), which record, how a command is run, what is sent field by field, what stands in for code that cannot run (its stubs), the moment, and the records it starts from, each beside the option of `try` it is (`--as`, `--data`, `--pretend`, `--now`, `--records`). A dry run stays on the board until it is cleared or the entries change.

**Design** (v0.4). The fourth view is the look of the app's own pages. On the right, a page of the app as the kit draws it (its sidebar or its header with the app's pages, a list with its search and filters, a dialog, a chart), in light and in dark, drawn from nothing but the tokens. On the left, first the app's shell: the navigation, down the side or across the top, the sidebar's look and what its button does (pressed in the preview, it closes the sidebar as it would), and whether pages are grouped by domain; then light and dark: whether there is a dark mode, which mode the app opens in, and whether its switch is in the navigation. Without a dark mode the dark preview is set aside, and a switch with nothing to switch cannot be turned on. Then every token by what it colours: the brand, the surfaces, the quiet colours, lines and danger, the sidebar, the charts; then the corners and the type. Each has its value and the kit's beside it, a colour picker that writes `oklch()` as the kit does, and a button to give it back to the kit. Presets set the brand colour in both modes at once, with the text on it chosen by contrast. A token of your own can be added, for a class of your own.

Changes are a draft: they are seen at once in both previews, and `Save` writes `highlevel/ui.json` with only what differs from the kit. `Import a shadcn theme` takes a registry item, its `cssVars`, or the CSS tweakcn and ui.shadcn.com/themes give (`:root { … } .dark { … }`), into the draft. `Export as a registry item` shows the item to copy. Under it, the pages: which models, at which paths, with which buttons, the icon of each, the API they are drawn from and the path they are served under. Before the pages are on, the view says how to make the app from the kit and turns them on; the tokens can be tried on the kit's own look until then, and what was tried is kept.

**Pages** (v0.4). The fifth view is the app's pages, block by block. The rail lists the pages of their own and each model's list, create and record pages. In the middle, the outline: the page's blocks as a tree, a block dragged before, after or into another, or moved with Alt+↑ and Alt+↓. Under it, the chosen block's props, each as its type calls for: a switch, a choice of its values, a field of the model or a path through a relation, fields in order as chips, a measure, a sort, tab labels, JSON for `where`. A prop left alone shows what the block does without it, and one that was set can be given back to the default. `Save` is one `change block`.

On the right, the page as the app draws it, inside the app's own sidebar or header (whose links open the other pages, and which can be turned off to see the page alone), in its tokens, light or dark, with the data `page data` reads from sample records. Its range control, the record of a record's page and who opens it change what is read; a block hidden from that user, or refused, says why in place. A block clicked in the page is chosen in the outline. Blocks are added from a palette of the components, where they were asked for; a page of its own is added and removed here, and a model's page can be given its default blocks back.

The storyboard's frames are drawn from the entries: a column is a resource field, an input is a request field with the control its type calls for. The pages are generated from the same entries.

**Review and apply.** One button shows what `plan` shows: the database changes, the API changes and the files, with a tick box for each consent `apply` would ask for. Under `highlevel dev` changes are applied as they are made, and the button lists only what is waiting. When the entries have a problem, or the plan cannot be made, the header says what it is and the button says "Cannot apply"; the panel lists the reasons and offers nothing to apply.

**Live.** The page follows the files. An entry changed by an editor, the command line or an agent is redrawn within two seconds.

| Option | Meaning |
| --- | --- |
| `--host <address>` | Address the console listens on. Default `127.0.0.1`. |
| `--port <n>` | Port. Default `7878`; `0` picks a free one. |
| `--open` | Open it in the browser. |

The console is for the person at the computer. It listens on this computer only unless told otherwise, answers only requests that carry the token its own page was given, and refuses requests addressed to any other host name. It has no sign-in of its own: do not put it on an address others can reach.

### The agent panel — v0.2

The console's Agent button opens a conversation with a coding agent that works on the app with Highlevel's operations as its tools, so the storyboard changes as it works. The first agent is Claude. OpenAI's is next.

Highlevel does not talk to a model itself, and holds no key and no sign-in. The agent is the **Claude Code installed on this computer**, run without its screen:

- With a **Claude subscription**: the panel's sign-in button starts Claude Code's own `claude auth login`, which opens the browser. Highlevel shows what it prints and passes on a code if one has to be pasted; the sign-in is kept by Claude Code.
- With an **API key**: set `ANTHROPIC_API_KEY` in the terminal before starting Highlevel. The console shows whether one is set, never the key.

For each request the console runs `claude -p` in the project with:

| Setting | Why |
| --- | --- |
| Highlevel's MCP server, and no other (`--strict-mcp-config`) | the agent changes the app through the same operations as you |
| Claude Code's file tools only: read, search, edit, write. No shell | it has no way around the operations |
| `--permission-mode dontAsk`, allowing the Highlevel tools and edits under `highlevel/native/` | nobody is at a terminal to be asked, so what is not allowed is refused. Native function bodies are the one kind of code written by hand |
| a short brief | use the tools, never edit generated code, apply only when asked, never pass a consent you did not give |

Each tool call is shown as it happens, with what it was given and what came back. A conversation carries on from one request to the next until you start a new one. Stop ends the agent where it is; what it already changed stays, and is checked like any other change.

`HIGHLEVEL_CLAUDE` names another program to run as Claude Code, for one installed somewhere unusual.

## Agents

### `highlevel mcp` — v0.1

Serves the commands to a coding agent as tools, over the Model Context Protocol on standard input and output. An agent's settings start it like this:

```json
{
  "mcpServers": {
    "highlevel": { "command": "highlevel", "args": ["-C", "/path/to/project", "mcp"] }
  }
}
```

Without `-C` it works on the project in the folder it is started in.

Each tool is one command, run with `--json`: the same checks, the same refusals, the same data. A refusal comes back as the tool's result, marked as an error, with what the command said: the diagnostics, or what `apply` would need to be allowed.

When an agent connects, the server's instructions give it five rules: change the app only through its entries, call `check` after a change, call `apply` only when the person wants the change made, never pass `allow_destructive` or `allow_breaking` unless the person said so, and use the dry runs (`try`, `fn_call`, `fn_test`) to see that logic does what was meant.

What a result holds:

- **The data, once.** The command's JSON is the result's structured content. Beside it is a few lines of text saying what happened: `Added model Order: highlevel/models/Order.json.`, a plan's counts and its schema and API changes, a refusal's problems with their file, place and fix. A dry run of a request begins with its status: `409 POST /api/v1/orders/2/pay as Ada Lovelace (admin)`. A client older than structured content (before the protocol of 2025-06-18) gets the data after that text instead.
- **A summary of the large answers.** `status`, `plan`, `apply`, `try`, `fn_call`, `openapi`, `routes`, `functions`, `components`, `ui_show`, `page_data` and `diff` leave out what is rarely needed and say what they left out, in `more`: a plan's new files are counted, not listed; a dry run leaves out the records before and after, and the HTML of each mail it would send; `openapi` gives each path's operations and the schemas' names; `routes` gives one line a route. `verbose: true` gives the whole answer. A refusal is never shortened.
- **Help in tool terms.** Where the command line would say `highlevel add policy Order list=authenticated`, an agent reads `add_policy {"model": "Order", "rules": ["list=authenticated"]}`. A command that has no tool, such as `new`, is left as it is: it is for the person.

In a folder with no project, every tool says to call `init`.

| Tools | Command |
| --- | --- |
| `init` | `init`, with an optional `name` and `lang`: the project's `highlevel/` folder, and what to call next. It refuses where there is a project already |
| `reference` | none: the entry reference, `docs/spec.md`, one `topic` at a time. A kind of entry (`model`, `policy`), a step (`find`, `when`), a standard function (`str.slug`, with its step and its short form), a namespace (`is.`) or a section. With no topic, the topics there are |
| `check`, `status`, `plan`, `diff`, `routes`, `openapi`, `registry`, `functions`, `schedule_list` | the commands of the same name; they only read, and are marked so |
| `try` | `try`, with `entry` as one text (`"POST /api/v1/orders/1/pay"`), `as`, `now`, and `data`, `records` and `pretend` as objects. It only reads. An agent can check what it built before anything is applied |
| `fn_test` | `fn test`, with the `name` of one action or none for all. It only reads. A failing test is an error result that says what happened in place of what was expected |
| `fn_call` | `fn call`, with the function's `name`, its `args` in order or `data` by name, and `as`, `records`, `pretend`, `now`. It only reads |
| `add_test` | `add test`, with `given`, `records`, `pretend` and `leaves` as objects, and `returns`, `fails`, `status`, `tells`, `starts` |
| `apply` | `apply`, with `allow_destructive`, `allow_breaking`, `allow_stubs` and `no_app` |
| `eject` | `eject`, with a `target` (a file, or an entry such as `models/Order`), or `all` with `yes`. Its description steers an agent to the classes that are yours and the `custom` block first, and to `all` only when the person asked to leave |
| `format` | `format` |
| `add_model`, `add_field`, `add_policy`, `add_api`, `add_resource`, `add_search`, `add_native`, `add_job`, `add_action`, `add_notification`, `add_endpoint`, `add_hook`, `add_schedule`, `add_term` | `add …`, with the same arguments by name. The `steps` of a job or an action are a list: a call as text (`"log.info(order.number)"`) or any step as a JSON object |
| `remove`, `rename` | `remove <what> …` and `rename <what> …`: `what` and the list of `names` that follow it |
| `change_field` | `change field` |
| `write` | `write`, with the `file` and its `content` as JSON text, or `delete` |
| `schedule_run` | `schedule run` |
| `add_ui`, `ui_show`, `ui_token`, `ui_import`, `ui_export`, `ui_icon`, `ui_nav`, `ui_appearance`, `ui_shape`, `ui_brand` | `add ui` and `ui …`. `ui_nav`, `ui_appearance` and `ui_brand` take their switches as `true` or `false`. `ui_import` takes the `theme` as an object, never a file, and `ui_brand` its `image` and `image_dark` as `data:` URLs, never paths; they reach the command on its standard input, so an image of a megabyte fits. `ui_show` and `ui_export` only read |
| `components`, `page_list`, `page_show`, `page_data` | `components` and `page …`. They only read. `page_data` takes `query` and `records` as objects |
| `add_page`, `add_block`, `change_block` | `add page`, `add block` with the `block` as an object, and `change block` with its `props` as a list of `prop=value`, or `into`, `tab`, `before` or `last` to move it. `remove` takes `page` and `block` too |

`new`, `dev`, `console` and `state --repair` are left to people: `new` downloads and installs a Laravel app, and the others run until stopped or mend what a person should look at.

The server also has resources, for clients that read them:

| Resource | What it holds |
| --- | --- |
| `highlevel://reference` | the entry reference, whole |
| `highlevel://reference/<section>` | one section of it, such as `highlevel://reference/model` or `highlevel://reference/steps`, with a description of each in the list. Any topic the `reference` tool takes is read this way too |
| `highlevel://project/<path>` | one of the project's entry files, by its path under `highlevel/`: `highlevel://project/models/Order.json`. Read one before `write` |

There are no prompts.

## Planned commands

| Command | Version | Purpose |
| --- | --- | --- |
| `highlevel upgrade` | v0.5 | Move the project to a newer Highlevel version. |
| `highlevel deploy <platform>` | v0.5 | Deploy the generated app. |

`hl` will be installed as a short alias of `highlevel`.

## What Highlevel keeps in the project

| File | Content |
| --- | --- |
| `highlevel/**/*.json` | The entries: the app, as JSON. Written by people, `highlevel add`, the console, or agents. |
| `highlevel/native/` | Native function bodies and stubs. Written by people. |
| `highlevel/state/app.json` | The app manifest: the entries as of the last apply, with defaults filled in and everything that follows from them worked out. It is a set of registries (models, observers, policies, events, listeners, jobs, commands, notifications, services, actions, middleware, requests, resources, controllers, routes, schedules). Language-neutral, and the only thing an emitter reads. |
| `highlevel/state/files.json` | Every generated file with the hash of its content and the registry entry it was written from. A file whose content no longer matches has escaped. A file that is yours once written is marked `owned`, and its hash is that of what Highlevel first wrote, so an untouched one can be told from one you changed. Ejected files are listed apart, with the hash of what Highlevel last generated for them. |
| `highlevel/state/schema.json` | The database schema as of the last apply: connections, tables, columns. Language-neutral. It can always be rebuilt from the batch records. |
| `highlevel/state/migrations/000001.json` | One record per batch of schema changes. Written once. Each language's emitter turns a record into migrations for that language's Laravel migrator, one file per database connection. |

All of it belongs in version control. Everything in `state/` is written by the tool; a hand edit there is flagged like any other escaped file.

## Roadmap

One language is finished before the next is started. PHP comes first, all the way through the generated UI. Go and Rust follow, checked against the same tests. Each step lands in the console and on the command line together.

| Version | Scope |
| --- | --- |
| **v0.1** (done) | The back end and the CLI for PHP: JSON entries, check, plan, apply; the manifest and its registries; domains, models, policies, named database connections, API resources, sign-in endpoints, search (Laravel Scout: database, collection, Meilisearch), an OpenAPI document per API version, a factory for every model and a feature test for every endpoint, jobs as function calls, standard and native functions, commands, observers, events and listeners, schedules; migrations that rename and change in place; `add`, `remove`, `rename`, `change`, `diff`; the glossary; `dev`, `schedule run` and the agent interface, `mcp`; tests against SQLite, PostgreSQL, MySQL, MariaDB and Meilisearch in Docker. |
| **v0.2** (done) | The console: the wizard, a storyboard for every entity (entity, table, forms, access, triggers) and a flow for every job, review and apply, the raw entries; the agent panel, with Claude through Claude Code; `write`; `dev` serving the console beside the app. |
| **v0.3** (done) | The logic API. A step does one thing: call, `if`, `each`, read records (`find`, `first`, `query`, `count`, `sum`, `avg`, `min`, `max`), write them (`create`, `update`, `delete`), `dispatch` a job, `notify`, `return`, `stop`, `fail`; values can be nested calls and texts with values put in. Actions, in one database transaction; notifications by mail and kept in the app; endpoints of a model's own that run an action, in the policy, the OpenAPI document and the generated tests. `add`, `remove` and `rename` for all three, renames that reach into steps, and the same as tools for agents. In the console: a lane for every action and notification, a form for every kind of step, blocks inside blocks, and each entity's Actions frame; the board as an art board (pan, zoom, fit, a map), and the Entry points view, with the workflow of every endpoint, schedule, command and record event, composed in place: a new entry point from one form, a step added at any place of its workflow. `highlevel try`: a dry run of any entry point, in memory, as a command, a tool for agents and a play button on each workflow. Tests for actions, written with the action and played as dry runs: `highlevel fn test`, `fn call` for any function, `add test`, the same as tools for agents, and in the console the function library with a Tests section on every action. |
| **v0.4** (done) | The app's own pages, on the shadcn Laravel starter kit (php-react): a list, a form and a record page for every model of an API, with its endpoints as buttons, through its requests, resources and policies. Pages made of components (layout, data and input blocks), the models' pages and pages of their own; blocks that read records are server components whose endpoints follow from them; `page data`, a dry run of a page on sample records; `add page`, `add block`, `change block`, and the console's Pages view. Design tokens in shadcn's registry format, over the kit's: `ui token`, `ui import`, `ui export`, and the console's Design view, which also sets the navigation, light and dark, the mark (with a search of lucide's icons and image uploads) and the shape. The kit's sidebar or header as the navigation, and light and dark as a choice: `ui nav`, `ui appearance`. The shape of the pages (corners, spacing, shadows): `ui shape`. The app's brand where the kit draws its logo, and the browser's icon from it: `ui brand`. The tests of actions written out as PHPUnit tests of the generated app, played from the same records, moment and stand-ins as their dry runs, and the pages too: who may open each, and what each block reads for each user, held to `page data`. |
| v0.5 | The agent panel with OpenAI; `highlevel deploy` and `highlevel upgrade`. |
| v0.6 | Go on the starter kit's `go-react` (Laravel for Go), then Rust on its `rust-react` (Laravel for Rust): the same entries, pages and answers, with a conformance suite that plays the same cases against each language. The plan: `docs/v0.6.md`. |
