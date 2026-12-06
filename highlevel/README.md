# Highlevel

Describe an app as JSON entries. Get ordinary Laravel code.

This is the v0.1 prototype: a single Rust binary that reads the JSON files in a project's `highlevel/` folder, checks them, and generates the back end of a Laravel PHP app.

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

## Try it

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

## What v0.1 does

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
- **Running**: `highlevel dev` runs the app, a queue worker and the scheduler, and applies and migrates each time an entry changes, without a restart. `highlevel schedule run <Job>` runs a job once, now.
- **Agents**: `highlevel mcp` serves the same commands to coding agents as tools over the Model Context Protocol. Every command also prints JSON with `--json`.
- **Escaped files**: a generated file edited by hand is flagged, and `apply` stops until it is resolved or forced.
- **Native functions**: declaring one reserves its name in PHP, Go and Rust with a stub. A language can be generated only when every function is written in it.

Not yet: loops and branches in jobs, actions, notifications and custom endpoints (the logic API, next); UI generation; the console; deploy. Go and Rust come after PHP is complete, UI and console included. See the roadmap in `docs/cli.md`.

## Documents

- `docs/cli.md`: the command line, with what works now and what is planned.
- `docs/spec.md`: the entry reference, with every kind, the standard functions and the glossary. Also copied into each project as `highlevel/skills/spec.md` for agents.

## Tests

```
cargo test
```

Unit tests cover the source reader, the checker, the standard functions, the app manifest, the operations, the OpenAPI document, the change watcher and the MCP tool table. `tests/cli.rs` drives the binary through whole projects: check, plan, apply, a second apply that changes nothing, a new field that produces a second migration, an escaped file, a destructive change, every edit command, a `dev` session and a job run against a stand-in for PHP, and a conversation with the MCP server.

`tests/e2e/run.sh` tests the generated code itself against real databases. It builds a Laravel app, generates the example into it, and for each of SQLite, PostgreSQL, MySQL and MariaDB runs the migrations, the feature test of the API (sign-in and search included), the tests Highlevel generates for the app, the same searches answered by a real Meilisearch, a call to every endpoint held against the generated OpenAPI document, a round of renames and column changes that must keep the data, a full rollback, a job run by hand, and a `highlevel dev` session in which a field added while the app is served reaches the API. The databases and Meilisearch run in Docker (`tests/e2e/docker-compose.yml`); PHP, Composer and the binary run on the host.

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
