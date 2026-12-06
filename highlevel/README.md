# Highlevel

Compose an app in the browser. Get ordinary Laravel code.

Highlevel is a single binary. It keeps an app as a small set of JSON entries in the project's `highlevel/` folder, and generates the Laravel code around them. The way to work on those entries is the **console**: a wizard that starts the app, then a storyboard of every entity (its table, its forms, who may use them, what they set off) and a flow for every job. The command line and coding agents use the same operations.

Think of Expo: a small description is the source, the native project is generated from it, and one command runs everything while you work.

```
highlevel new shop && cd shop     # a Laravel app with a highlevel/ folder
highlevel dev                     # the app, its queue worker, its scheduler and the console
```

```
dev   | App      http://127.0.0.1:8000
dev   | Console  http://127.0.0.1:7878/
dev   | Changes under highlevel/ are applied as they are made. Press Ctrl-C to stop.
```

This is the v0.2 prototype: the back end of a Laravel PHP app, generated from the entries, and the console over them.

## The console

- **Wizard**: six steps from an empty folder to an app with entities, access rules and an API: the app, what it runs on, the API, the entities, who may use each, create.
- **Storyboards**: each entity is a lane of frames drawn as the screens they imply. Entity (fields, relations, search), Table (columns, filters, sorting, sample rows), New form and Edit form (inputs with the control each type calls for), Access (who may do what), Triggers (jobs a change starts). Click a frame to change it.
- **Flows**: each job is what starts it, then its steps in order, each a function call with its arguments, result and condition.
- **Review and apply**: the database, API and file changes, with a tick box for each consent. Under `highlevel dev` changes are applied as you make them.
- **Agent**: a panel to work with a coding agent that uses the same operations, so the storyboard changes as it works. Claude first, through the Claude Code installed on your computer, with a Claude subscription or an API key. Highlevel holds no key and no sign-in. OpenAI is next.
- **The same operations**: every change in the console is a command of the CLI, with the same checks. A change the app would not be valid with is refused, says why, and writes nothing.

`highlevel console` serves it alone, also in a folder with nothing in it yet; `highlevel dev` serves it beside the running app.

## The entries

There is no language to learn. Structure is JSON, one entry per thing, named in Laravel's words:

```json
{
  "kind": "model",
  "name": "Order",
  "domain": "Sales",
  "fields": [
    {"name": "number", "type": "text", "unique": true},
    {"name": "status", "type": "enum", "values": ["draft", "paid", "shipped"], "default": "draft"},
    {"name": "total", "type": "money", "min": 0, "default": 0},
    {"name": "customer", "type": "belongs_to", "model": "Customer"}
  ]
}
```

Logic is a list of function calls. A set of standard functions can be called directly; anything else is a native function, declared as an entry and written by hand in `highlevel/native/`:

```json
{
  "kind": "job",
  "name": "PruneDrafts",
  "run": "sync",
  "timeout": 60,
  "steps": [
    {"call": "prune_drafts", "args": [30], "as": "removed"},
    {"call": "is.greater", "args": ["$removed", 0], "as": "any_removed"},
    {"call": "str.join", "args": ["Draft orders removed: ", "$removed"], "as": "message"},
    {"call": "log.info", "args": ["$message"], "when": "$any_removed"}
  ]
}
```

A glossary explains things under the same names, and its text becomes the docblocks and comments of the generated code:

```json
{
  "kind": "glossary",
  "terms": {
    "Order.total": "What the customer pays, tax included.",
    "PruneDrafts.4": "Only worth a log line when something was removed."
  }
}
```

## From the command line

Everything the console does can be typed.

```
cargo build --release
./target/release/highlevel new shop          # a Laravel app with a highlevel/ folder
cd shop
highlevel add model Order number:text:unique total:money
highlevel add policy Order list,show,create,update=authenticated delete=role:admin
highlevel add resource Order
highlevel add term Order.total "What the customer pays, tax included."
highlevel plan
highlevel apply
php artisan migrate
```

`highlevel add` is a shorthand; everything it writes is plain JSON that can be edited by hand or by an agent. `examples/shop/highlevel/` is a complete app: two domains, four models, a second database connection, an API, two jobs, two schedules, a glossary and two native functions with their PHP bodies. `examples/shop/tests/HighlevelTest.php` is a Laravel feature test for the app it generates.

## What it does

- **Entries**: the app, models, policies, events, listeners, jobs, commands, services (native functions), requests, resources, controllers, schedules and the glossary, each a JSON object that says what it is with `"kind"`.
- **Functions**: a job's steps call standard functions (`str.*`, `num.*`, `is.*`, `date.*`, `log.*`, `mail.*`, `cache.*`, `http.*`, `storage.*`) and native ones. Every call is checked: the function, the number of arguments, their types, and every `$reference`. `highlevel functions` lists them.
- **Glossary**: terms keyed by entry name, `Model.field` or `Job.<step number>` become class docblocks, `@property` lines and step comments.
- **Domains**: `"domain": "Sales"` groups a domain's models, policies, jobs and HTTP classes under `app/Domains/Sales/`.
- **Check**: every problem in one run, with the file, the place inside the entry and a suggested fix.
- **Plan and apply**: shows the changes first; writes Eloquent models, observers, policies, events, listeners, queued jobs, console commands, middleware, form requests, API resources, controllers, routes, scheduler entries and migrations.
- **State as data**: `highlevel/state/` holds the whole app as JSON: the app manifest, the schema, every batch of schema changes, and the hash of every generated file. The state is checked before each plan and can be rebuilt from the batch records.
- **Registries**: the app manifest, `app.json`, is a set of registries named in Laravel's words (models, policies, events, listeners, jobs, commands, services, middleware, requests, resources, controllers, routes, schedules and more). The entries are its short, written form; the manifest adds every default and everything that follows from them (tables, observers, routes, middleware). The code generators read nothing but the manifest, one class per registry entry. `highlevel registry` lists them.
- **Signing in**: a token API gets `auth/login`, `auth/logout` and `auth/me`, and `auth/register` when the API opens it. Tokens are Laravel Sanctum's.
- **Search**: a model's `searchable` fields give it Laravel Scout's `Searchable` trait and its lists `?search=`, with the same filters, sorts and pages. Engines: database, collection, Meilisearch.
- **OpenAPI**: `apply` writes an OpenAPI 3.1 document for each API version, and `highlevel openapi` prints it.
- **Factories and tests**: a factory for every model, and feature tests for every endpoint that check who is let in, what it takes and what it answers. `php artisan test tests/Feature/Highlevel` runs them.
- **Breaking API changes**: a removed route or field is caught by comparing with the app as last applied, and `apply` stops without `--allow-breaking`.
- **Migrations**: Highlevel writes them from the batch records; Laravel's migrator runs them. A renamed model or field keeps its data, a changed field is altered in place, and fields that clients filter or sort by are indexed.
- **Editing**: `add`, `remove`, `rename` and `change` edit the entries and keep every reference in step; `diff` shows what changed since the last apply. Hand-written code that names what was renamed or removed is pointed out, not rewritten.
- **Running**: `highlevel dev` runs the app, a queue worker, the scheduler and the console, and applies and migrates each time an entry changes, without a restart. `highlevel schedule run <Job>` runs a job once, now.
- **Agents**: `highlevel mcp` serves the same commands to coding agents as tools over the Model Context Protocol. Every command also prints JSON with `--json`. The console's agent panel is Claude Code given that server.
- **Checked writes**: `highlevel write` writes an entry file, or several together, only if the whole app is valid with them. It is what the console uses for edits in place.
- **Escaped files**: a generated file edited by hand is flagged, and `apply` stops until it is resolved or forced.
- **Native functions**: declaring one reserves its name in PHP, Go and Rust with a stub. A language can be generated only when every function is written in it.

Not yet: loops and branches in jobs, actions, notifications and custom endpoints (the logic API, next); generating the storyboard's screens as the app's own pages; the agent panel with OpenAI; deploy. Go and Rust come after PHP is complete, UI included. See the roadmap in `docs/cli.md`.

## Documents

- `docs/cli.md`: the command line, the console and the agent panel, with what works now and what is planned.
- `docs/spec.md`: the entry reference, with every kind, the standard functions and the glossary. Also copied into each project as `highlevel/skills/spec.md` for agents.

## Tests

```
cargo test
```

Unit tests cover the source reader, the checker, the standard functions, the app manifest, the operations, the OpenAPI document, the change watcher, the MCP tool table, the console's guard on its API and the reading of an agent's output. `tests/cli.rs` drives the binary through whole projects: check, plan, apply, a second apply that changes nothing, a new field that produces a second migration, an escaped file, a destructive change, every edit command, checked writes, a `dev` session with its console and a job run against a stand-in for PHP, a conversation with the MCP server, and the console's HTTP API from an empty folder to an applied app, with an agent run, resumed and stopped against a stand-in for Claude Code.

`tests/console/walk.js` drives the console in a real browser (Node with Playwright and Chromium): the wizard from an empty folder to a storyboard, then every editor on the example app, each change checked in the entry files, a refusal, an apply, and an agent that changes the app through the MCP server while the storyboard follows.

```
cargo build && node tests/console/walk.js
```

`tests/e2e/run.sh` tests the generated code itself against real databases. It builds a Laravel app, generates the example into it, and for each of SQLite, PostgreSQL, MySQL and MariaDB runs the migrations, the feature test of the API (sign-in and search included), the tests Highlevel generates for the app, the same searches answered by a real Meilisearch, a call to every endpoint held against the generated OpenAPI document, a round of renames and column changes that must keep the data, a full rollback, a job run by hand, and a `highlevel dev` session in which a field added while the app is served reaches the API, the same through the console running beside it, and a dropped column that waits for consent given in the console. The databases and Meilisearch run in Docker (`tests/e2e/docker-compose.yml`); PHP, Composer and the binary run on the host.

```
tests/e2e/run.sh              # every database
tests/e2e/run.sh pgsql        # one
```

To do the same by hand, apply the example inside a Laravel app:

```
composer create-project laravel/laravel shop && cd shop
php artisan install:api          # Sanctum; then add HasApiTokens to App\Models\User
cp -r <this repo>/examples/shop/highlevel .
cp <this repo>/examples/shop/tests/HighlevelTest.php tests/Feature/
highlevel apply
touch database/analytics.sqlite  # the second connection's database
php artisan migrate
```

Add `<env name="DB_ANALYTICS_DATABASE" value=":memory:"/>` to `phpunit.xml`, then run `php artisan test --filter=HighlevelTest`.
