# Highlevel

Describe an app as JSON entries; get ordinary Laravel code.

Highlevel is one command-line program. It keeps an app as a small set of JSON entries in the project's `highlevel/` folder: its models, policies, API, jobs, actions, notifications, schedules and pages. From them it generates the code of a Laravel app in PHP, Go or Rust, on that language's starter kit, and keeps the code in step as the entries change.

You change the entries from the command line, in the browser with the **console**, or through a coding agent; all three use the same operations and the same checks. Before any code exists, a **dry run** plays a request, job or action in memory and shows what it would do.

```
highlevel new shop    # a Laravel app from the starter kit, with its pages and a highlevel/ folder
cd shop
highlevel dev         # the app, its queue worker, its scheduler and the console
```

## Install

There are no prebuilt binaries yet. Build Highlevel from source, with a recent stable Rust and Cargo (it is built and tested with Rust 1.97):

```
git clone <this repository>
cd <this repository>/highlevel
cargo build --release
```

The binary is `target/release/highlevel`. Put it on your `PATH`, for example:

```
cp target/release/highlevel ~/.local/bin/
highlevel --version
```

## Three languages

Each app is generated in one language at a time, on that language's [shadcn Laravel starter kit](https://github.com/shadcn/laravel-starter-kits). The entries, the API's answers and the pages are the same in all three, and [`highlevel conform`](docs/conformance.md) holds each app to the same 555 cases.

| Language | Framework and kit | What you need |
| --- | --- | --- |
| PHP (the default) | Laravel, on php-react | PHP 8.3 or later, Composer, Node.js |
| Go | Laravel for Go (`go.laravel.com`), on go-react | Go 1.27 or later, Node.js, and the Laravel installer for `highlevel new` |
| Rust | Laravel for Rust (`laravel-rust`), on rust-react | Rust 1.99, pinned by the `rust-toolchain.toml` that `apply` writes; Node.js; and the Laravel installer for `highlevel new` |

`highlevel new shop --lang go` (or `rust`) makes the app in Go or Rust. `highlevel doctor` checks what is installed and what the app still needs, with the exact command or line for each. See [the same app in Go or Rust](docs/go-and-rust.md).

## Where to start

Start with `highlevel new <name>` for a new app, or `highlevel init` inside an app made from a starter kit. Then change the entries, and run `highlevel plan` and `highlevel apply`. `highlevel doctor` says what the app still needs. (`highlevel --help` says the same.)

- [Tutorial](docs/tutorial.md): a shop in ten minutes, from the first model to a tested action. A test runs it as written.
- [The command line](docs/cli.md): every command, one line each, linked to its page.
- [The console](docs/console.md): the app composed in the browser.
- [The entry reference](docs/spec.md): every kind of entry, step and standard function.
- [Glossary](docs/glossary.md): the words these docs use, with the standard term beside each.
- [Changelog](CHANGELOG.md): what arrived in each version, and what is planned.

## The console

`highlevel console` serves it, also in a folder with nothing in it yet; `highlevel dev` serves it beside a running PHP app. Its nouns are the entries' own: model, job, hook, resource, policy, endpoint, schedule, command.

- **Wizard**: six steps from an empty folder to an app with models, policies and an API: the app and its language, its services, the API, the models, who may use each, and what will be written.
- **Storyboards**: each model is a lane of frames drawn as the screens they imply: Model (fields, relations, search), Table, New form and Edit form, Policy (who may do what), Hooks (jobs a record's change starts) and Endpoints (what a record offers beyond the usual five). Click a frame to change it.
- **Jobs and actions**: each is what starts or calls it, then its steps in order, in words. Every kind of step has a form. Each notification is drawn as the mail it sends.
- **Entry points**: every way into the app (each endpoint, sign-in, schedule, command and record event), each with its workflow drawn. `+ New entry point` makes an endpoint with its action, a schedule with its job, or a hook with its job, from one form.
- **Play**: a dry run of any entry point, played over its workflow: what each check and step did, the answer, and its side effects (the mail it would send, the jobs it would start). From the terminal: `highlevel try POST /api/v1/orders/1/pay`.
- **Functions**: everything a step can call, and the tests of each action, played again whenever the entries change. From the terminal and in CI: `highlevel fn test`.
- **Design** and **Pages**: the look of the app's own pages (navigation, light and dark, design tokens in shadcn's format) and each page block by block, drawn as the app draws them.
- **Review and apply**: the database, API and file changes, with a tick box for each consent.
- **Agent**: a coding agent that uses the same operations, so the storyboard changes as it works: Claude, through the Claude Code on your computer. Highlevel holds no key and no sign-in.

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

Logic is a list of steps, and each step does one thing: call a function, branch, go through a list, read or write records, start a job, send a notification, give a value back, or refuse. An **action** is steps with a name:

```json
{
  "kind": "action",
  "name": "PayOrder",
  "params": [{"name": "order", "type": "Order"}],
  "returns": {"type": "Order"},
  "steps": [
    {"fail": {"text": "Order {order.number} is not a draft."}, "status": 409,
     "when": {"call": "is.not", "args": [{"call": "is.equal", "args": ["$order.status", "draft"]}]}},
    {"update": "$order", "set": {"status": "paid"}},
    {"notify": "$order.customer", "with": "OrderPaid", "args": ["$order"]},
    {"dispatch": "SendReceipt", "args": ["$order"]},
    {"return": "$order"}
  ]
}
```

A controller serves it with `"endpoints": [{"name": "pay", "action": "PayOrder"}]`: `POST /api/v1/orders/{id}/pay`, guarded by the policy's `pay` rule, in the OpenAPI document and the generated tests. Its writes are one database transaction, and the notification and the job wait for the commit. In PHP it becomes:

```php
public function handle(Order $order): Order
{
    return DB::transaction(function () use ($order) {
        if (! ($order->status == 'draft')) {
            throw new Failed('Order '.$order->number.' is not a draft.', 409);
        }
        $order->update([
            'status' => 'paid',
        ]);
        DB::afterCommit(fn () => Notification::send($order->customer, new OrderPaid($order)));
        SendReceipt::dispatch($order)->afterCommit();

        return $order;
    });
}
```

A set of standard functions can be called directly. What the steps cannot say is a native function, declared as an entry and written by hand in `highlevel/native/`, in each language.

The app's own glossary explains things under the same names, and its text becomes the docblocks and comments of the generated code:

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

Everything the console does can be typed:

```
highlevel add model Order number:text:unique total:money
highlevel add policy Order list,show,create,update=authenticated delete=role:admin
highlevel add resource Order
highlevel add term Order.total "What the customer pays, tax included."
highlevel add action CancelOrder --param order:Order --returns Order \
    --do '{"update": "$order", "set": {"note": "cancelled"}}' --do '{"return": "$order"}'
highlevel add endpoint Order cancel CancelOrder --allow role:admin
highlevel plan
highlevel apply
php artisan migrate
```

`highlevel add` is a shorthand: everything it writes is plain JSON, which can be edited by hand or by an agent. `examples/shop/highlevel/` is a complete app: two domains, five models (one with formatted text, tags, pairs, a file and an image), a second database connection, an API, two jobs, four actions served as endpoints, two notifications, two schedules, a glossary, and two native functions with their bodies in PHP, Go and Rust. `examples/shop/tests/` holds Laravel feature tests for the PHP app it generates.

## What it does

- **Entries**: the app, models, policies, events, listeners, jobs, actions, notifications, commands, services (native functions), requests, resources, controllers, schedules, pages and the glossary, each a JSON object that says what it is with `"kind"`.
- **Fields**: text, long and formatted text, numbers, money, yes/no, dates, emails, one of a list, tags, names with values, files and images, and relations. Formatted text is cleaned as it is written, so it can be shown as it is. Files are kept on the app's disk and reached through signed links. Each kind gets its own control in the forms, cell in the tables, filter and export.
- **Steps**: `call`, `if`, `each`, `find`, `first`, `query`, `count`, `sum`, `avg`, `min`, `max`, `create`, `update`, `delete`, `dispatch`, `notify`, `return`, `stop` and `fail`, with `when` on any of them. A value can be a `$reference`, a nested call, or a text with values put in.
- **Checked steps**: every step is checked against the models, the functions and what earlier steps left behind: a field that does not exist, a value of the wrong type, a loop over something that is not a list, a path that ends without the promised `return`.
- **Actions, notifications, endpoints**: an action is called by steps or served as an endpoint of a model's own; its writes succeed or fail together. A notification goes out by mail, is kept in the app, or both, in place or from the queue.
- **Functions**: a step calls standard functions (`str.*`, `num.*`, `is.*`, `list.*`, `date.*`, `auth.*`, `log.*`, `mail.*`, `cache.*`, `http.*`, `storage.*`), native ones and actions. `highlevel functions` lists them.
- **Glossary**: terms keyed by entry name, `Model.field` or `Job.<step number>` (jobs and actions) become class docblocks, `@property` lines and step comments.
- **Domains**: `"domain": "Sales"` groups a domain's models, policies, jobs and HTTP classes under `app/Domains/Sales/`.
- **Check**: every problem in one run, with the file, the place inside the entry and a suggested fix.
- **Plan and apply**: `plan` shows the changes first. `apply` writes models, observers, policies, events, listeners, queued jobs, console commands, middleware, form requests, API resources, controllers, routes, scheduler entries and migrations. Every PHP file is as Laravel's formatter leaves it: `vendor/bin/pint --test` finds nothing to change.
- **State as data**: `highlevel/state/` holds the whole app as JSON: the app manifest, the schema, every batch of schema changes, and the hash of every generated file. The state is checked before each plan, and can be rebuilt from the batch records.
- **Registries**: the app manifest is a set of registries named in Laravel's words (models, policies, events, listeners, jobs, commands, services, middleware, requests, resources, controllers, routes, schedules and more). The entries are its short, written form; the manifest adds every default and everything that follows from them. The code generators read nothing but the manifest. `highlevel registry` lists it.
- **Signing in**: a token API gets `auth/login`, `auth/logout` and `auth/me`, and `auth/register` when the API opens it. Tokens are Laravel Sanctum's.
- **Search**: a model's `searchable` fields give it Laravel Scout's `Searchable` trait and its lists `?search=`, with the same filters, sorts and pages. Engines: database, collection, Meilisearch.
- **OpenAPI**: `apply` writes an OpenAPI 3.1 document for each API version, and `highlevel openapi` prints it.
- **Factories and tests**: in PHP, a factory for every model; feature tests for every endpoint that check who is let in, what it takes and what it answers; and every test written on an action, and every page, as a PHPUnit test of the generated code, held to (asserted against) its dry run. `php artisan test tests/Feature/Highlevel` runs them.
- **Breaking API changes**: a removed route or field is caught by comparing with the app as last applied, and `apply` stops without `--allow-breaking`.
- **Migrations**: Highlevel writes them from the batch records; the framework's migrator runs them. A renamed model or field keeps its data, a changed field is altered in place, and fields that clients filter or sort by are indexed.
- **Editing**: `add`, `remove`, `rename` and `change` edit the entries and keep every reference in step, inside steps and notification texts too. `diff` shows what changed since the last apply. Hand-written code that names what was renamed or removed is pointed out, not rewritten.
- **Running**: `highlevel dev` runs a PHP app, a queue worker, the scheduler and the console, and applies and migrates each time an entry changes, without a restart. `highlevel schedule run <Job>` runs a job once, now.
- **Agents**: `highlevel mcp` serves the same commands to coding agents as tools over the Model Context Protocol. Every command also prints JSON with `--json`.
- **Checked writes**: `highlevel write` writes an entry file, or several together, only if the whole app is valid with them. It is what the console uses for edits in place.
- **Escaped files**: a generated file edited by hand is flagged, and `apply` stops until it is resolved or forced.
- **Pages**: with `highlevel add ui`, each model of the API gets a list, a form to create one and a record page, as Inertia and React pages in the starter kit, through the API's own requests, resources and policies. Pages are made of blocks (layout, data and input), and a block that reads records is read on the server under the model's policy. `highlevel page data Overview` is a dry run of a page on sample records. See [pages](docs/pages.md).
- **Native functions**: declaring one reserves its name in PHP, Go and Rust with a stub. A language can be generated only when every function is written in it.

## Tests

```
cargo test
```

The unit tests cover the source reader, the checker, every kind of step, the standard functions, the app manifest, the operations, the OpenAPI document, the change watcher, the dry run, the MCP tool table, the console's guard on its API and the reading of an agent's output.

`tests/cli.rs` drives the binary through whole projects:

- check, plan, apply, a second apply that changes nothing, a new field that produces a second migration, an escaped file, a destructive change, every edit command and checked writes;
- dry runs, the tests of actions (written, played, failing when the steps change, following a rename) and direct calls of functions;
- a `dev` session with its console, and a job run, against a stand-in (a fake) for PHP;
- the pages on a stand-in for the starter kit: tokens set, refused, imported from a shadcn theme and exported, the stylesheet, the kit wired once, the pages taken away again; pages composed block by block and read from sample records;
- a conversation with the MCP server, and an agent's first minute in an empty folder;
- the console's HTTP API from an empty folder to an applied app, with an agent run, resumed and stopped against a stand-in for Claude Code.

`tests/first_run.rs` covers `new`, `init` and `doctor` against stand-ins for the kits and their installers. `tests/tutorial.rs` runs the [tutorial](docs/tutorial.md) as it is written.

`tests/console/walk.js` drives the console in a real browser (Node with Playwright and Chromium): the wizard from an empty folder to a storyboard, every editor on the example app, refusals, the art board, the entry points and composing, the play button, the function library and its tests, the Design and Pages views, Review with and without an app, an apply, and an agent that changes the app through the MCP server while the storyboard follows.

```
cargo build && node tests/console/walk.js
```

`tests/e2e/run.sh` tests the generated PHP code against real databases. It builds a Laravel app, generates the example into it, and for each of SQLite, PostgreSQL, MySQL and MariaDB runs:

- Pint over every PHP file, after the first apply and again after the renames and changes;
- the migrations, the feature test of the API (sign-in, search, and actions that write, fail and roll back, loop and notify), and the tests Highlevel generates;
- the same searches answered by a real Meilisearch, and a call to every endpoint held to the generated OpenAPI document;
- a round of renames and column changes that must keep the data, a full rollback, and a job run by hand;
- a `highlevel dev` session in which a field added while the app is served reaches the API, the same through the console, and a dropped column that waits for consent given in the console.

The databases and Meilisearch run in Docker (`tests/e2e/docker-compose.yml`); PHP, Composer and the binary run on the host.

```
tests/e2e/run.sh              # every database
tests/e2e/run.sh pgsql        # one
```

To do the same by hand, apply the example inside a Laravel app, as `run.sh` does:

```
composer create-project laravel/laravel shop && cd shop
php artisan install:api          # Sanctum; then add HasApiTokens to App\Models\User
cp -r <this repository>/highlevel/examples/shop/highlevel .
cp <this repository>/highlevel/examples/shop/tests/Highlevel*Test.php tests/Feature/
highlevel apply
highlevel doctor                 # lists the steps above and below, and checks them
touch database/analytics.sqlite  # the second connection's database
php artisan migrate
```

Add `<env name="DB_ANALYTICS_DATABASE" value=":memory:"/>` to `phpunit.xml`, then run `php artisan test --filter=HighlevelTest`.
