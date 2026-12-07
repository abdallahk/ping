# Highlevel

Compose an app in the browser. Get ordinary Laravel code.

Highlevel is a single binary. It keeps an app as a small set of JSON entries in the project's `highlevel/` folder, and generates the Laravel code around them. The way to work on those entries is the **console**: a wizard that starts the app, then a storyboard of every entity (its table, its forms, who may use them, what they set off), a flow for every job, and the workflow behind every entry point. The command line and coding agents use the same operations.

Think of Expo: a small description is the source, the native project is generated from it, and one command runs everything while you work.

```
highlevel new shop && cd shop     # a Laravel app from the starter kit, with its pages and a highlevel/ folder
highlevel dev                     # the app, its queue worker, its scheduler and the console
```

`highlevel new shop --lang go` (or `rust`) makes the same app on Laravel for Go or for Rust. `new` streams each step as it runs, carries on where it stopped when run again, and ends by listing anything left for you, such as a line in `.env`. `highlevel doctor` lists it again, with the exact command or line for each step.

```
dev   | App      http://127.0.0.1:8000
dev   | Console  http://127.0.0.1:7878/
dev   | Changes under highlevel/ are applied as they are made. Press Ctrl-C to stop.
```

This is the v0.4 prototype: the back end of a Laravel PHP app, generated from the entries, its logic included; the app's own pages, on the shadcn Laravel starter kit; and the console over them.

## The console

- **Wizard**: six steps from an empty folder to an app with entities, access rules and an API: the app, what it runs on, the API, the entities, who may use each, create.
- **Storyboards**: each entity is a lane of frames drawn as the screens they imply. Entity (fields, relations, search), Table (columns, filters, sorting, sample rows), New form and Edit form (inputs with the control each type calls for), Access (who may do what), Triggers (jobs a change starts), Actions (what a record offers beyond the usual five). Click a frame to change it.
- **Flows**: each job and each action is what starts or calls it, then its steps in order, in words, with the steps of an `if` or a `for each` inside it. Every kind of step has a form. Each notification is drawn as the mail it sends.
- **Art board**: the storyboards are one surface you drag to move around, zoom with Ctrl or Cmd and the wheel, and fit to the window, with a map of the whole in the corner.
- **Entry points**: every way into the app (each endpoint, sign-in, each schedule, command and record event) listed, each with its workflow drawn: who gets in and the status each check refuses with, the steps that run, the jobs, notifications and events they set off, and what comes back. Click a card to change what it stands for.
- **Composing**: `+ New entry point` makes an endpoint with its action and rule, a schedule with its job, or a record event with the job that listens, from one form. A plus on the line between two steps adds a step exactly there.
- **Play**: every entry point has a play button for a dry run. It is played in memory on sample records, with nothing written, sent or started, and shown over the workflow: what each check and step did, where it stopped, the answer, the mail it would send, the jobs it would start. Change who calls, which record and what is sent, and play again. The same from the terminal and for agents: `highlevel try POST /api/v1/orders/1/pay`.
- **Functions**: a library of everything a step can call: your actions, your native functions and the standard ones, each of which can be called with arguments as a dry run. An action is a function composed from steps, and it carries its tests: what it is given, the records it starts from, and what is expected (what it gives back or refuses with, the records as they are left, the mail and the jobs). Try a case, keep what it did as the expectation, and the tests are played again whenever the entries change. `highlevel fn test` plays them from the command line and in CI.
- **Design**: the look of the app's own pages: the navigation (the kit's sidebar, inset, edge to edge or floating, or its header with a menu for each domain), whether there is a dark mode and where it is switched, and the kit's design tokens with yours over them: every colour, the corners and the type, presets, and a page of the app drawn in light and dark that follows each change before it is saved. Paste a theme from tweakcn or ui.shadcn.com/themes; copy yours out as a shadcn registry item.
- **Pages**: every page of the app as the blocks it is made of. An outline to choose, drag and nest them; each block's props set as its component says, with switches, choices, field pickers and fields in order as chips, and what it does when a prop is left out; a palette of the components to add from. Beside it the page as the app draws it, in its tokens, light or dark, with what its blocks read from sample records, for any range, record or user.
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

A controller serves it with `"endpoints": [{"name": "pay", "action": "PayOrder"}]`: `POST /api/v1/orders/{id}/pay`, guarded by the policy's `pay` rule, in the OpenAPI document and the generated tests. Its writes are one database transaction, and the notification and the job wait for the commit. It becomes this PHP:

```php
public function handle(Order $order): Order
{
    return DB::transaction(function () use ($order) {
        if (! ($order->status == 'draft')) {
            throw new \Highlevel\Failed('Order ' . $order->number . ' is not a draft.', 409);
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

A set of standard functions can be called directly; what the steps cannot say is a native function, declared as an entry and written by hand in `highlevel/native/`.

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
./target/release/highlevel new shop          # a Laravel app from the starter kit, with a highlevel/ folder
cd shop
highlevel doctor                              # what the app still needs, with the command for each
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

`highlevel add` is a shorthand; everything it writes is plain JSON that can be edited by hand or by an agent. `examples/shop/highlevel/` is a complete app: two domains, five models (one with formatted text, tags, pairs, a file and an image), a second database connection, an API, two jobs, four actions served as endpoints, two notifications, two schedules, a glossary and two native functions with their PHP bodies. `examples/shop/tests/HighlevelTest.php` is a Laravel feature test for the app it generates.

## What it does

- **Entries**: the app, models, policies, events, listeners, jobs, actions, notifications, commands, services (native functions), requests, resources, controllers, schedules and the glossary, each a JSON object that says what it is with `"kind"`.
- **Fields**: text, long and formatted text, numbers, money, yes/no, dates, emails, one of a list, tags, names with values, files and images, and relations. Formatted text is cleaned as it is written, so it can be shown as it is; files are kept on the app's disk and reached through signed links; each kind gets its own control in the forms, cell in the tables, filter and export.
- **Steps**: `call`, `if`, `each`, `find`, `first`, `query`, `count`, `sum`, `avg`, `min`, `max`, `create`, `update`, `delete`, `dispatch`, `notify`, `return`, `stop` and `fail`, with `when` on any of them. A value can be a `$reference`, a nested call, or a text with values put in. Every step is checked against the models, the functions and what earlier steps left behind: a field that does not exist, a value of the wrong type, a loop over something that is not a list, a path that ends without the promised `return`.
- **Actions, notifications, endpoints**: an action is called by steps or served as an endpoint of a model's own; its writes succeed or fail together. A notification goes out by mail, is kept in the app, or both, in place or from the queue.
- **Functions**: a step calls standard functions (`str.*`, `num.*`, `is.*`, `list.*`, `date.*`, `auth.*`, `log.*`, `mail.*`, `cache.*`, `http.*`, `storage.*`), native ones and actions. `highlevel functions` lists them.
- **Glossary**: terms keyed by entry name, `Model.field` or `Job.<step number>` (jobs and actions) become class docblocks, `@property` lines and step comments.
- **Domains**: `"domain": "Sales"` groups a domain's models, policies, jobs and HTTP classes under `app/Domains/Sales/`.
- **Check**: every problem in one run, with the file, the place inside the entry and a suggested fix.
- **Plan and apply**: shows the changes first; writes Eloquent models, observers, policies, events, listeners, queued jobs, console commands, middleware, form requests, API resources, controllers, routes, scheduler entries and migrations. Every PHP file is as Laravel's formatter leaves it: `vendor/bin/pint --test` finds nothing to change, so the generated code passes the same style check in CI as the code you write.
- **State as data**: `highlevel/state/` holds the whole app as JSON: the app manifest, the schema, every batch of schema changes, and the hash of every generated file. The state is checked before each plan and can be rebuilt from the batch records.
- **Registries**: the app manifest, `app.json`, is a set of registries named in Laravel's words (models, policies, events, listeners, jobs, commands, services, middleware, requests, resources, controllers, routes, schedules and more). The entries are its short, written form; the manifest adds every default and everything that follows from them (tables, observers, routes, middleware). The code generators read nothing but the manifest, one class per registry entry. `highlevel registry` lists them.
- **Signing in**: a token API gets `auth/login`, `auth/logout` and `auth/me`, and `auth/register` when the API opens it. Tokens are Laravel Sanctum's.
- **Search**: a model's `searchable` fields give it Laravel Scout's `Searchable` trait and its lists `?search=`, with the same filters, sorts and pages. Engines: database, collection, Meilisearch.
- **OpenAPI**: `apply` writes an OpenAPI 3.1 document for each API version, and `highlevel openapi` prints it.
- **Factories and tests**: a factory for every model, feature tests for every endpoint that check who is let in, what it takes and what it answers, and every test written on an action as a PHPUnit test of the generated code, played from the same records and moment as its dry run. `php artisan test tests/Feature/Highlevel` runs them.
- **Breaking API changes**: a removed route or field is caught by comparing with the app as last applied, and `apply` stops without `--allow-breaking`.
- **Migrations**: Highlevel writes them from the batch records; Laravel's migrator runs them. A renamed model or field keeps its data, a changed field is altered in place, and fields that clients filter or sort by are indexed.
- **Editing**: `add`, `remove`, `rename` and `change` edit the entries and keep every reference in step, inside steps and notification texts too; `diff` shows what changed since the last apply. Hand-written code that names what was renamed or removed is pointed out, not rewritten.
- **Running**: `highlevel dev` runs the app, a queue worker, the scheduler and the console, and applies and migrates each time an entry changes, without a restart. `highlevel schedule run <Job>` runs a job once, now.
- **Agents**: `highlevel mcp` serves the same commands to coding agents as tools over the Model Context Protocol. Every command also prints JSON with `--json`. The console's agent panel is Claude Code given that server.
- **Checked writes**: `highlevel write` writes an entry file, or several together, only if the whole app is valid with them. It is what the console uses for edits in place.
- **Escaped files**: a generated file edited by hand is flagged, and `apply` stops until it is resolved or forced.
- **Pages**: with `highlevel add ui`, each model of the API gets a list, a form to create one and a record page (its fields, its form, its endpoints as buttons, delete) as Inertia and React pages in the [shadcn Laravel starter kit](https://github.com/shadcn/laravel-starter-kits), in its sidebar or its header, through the API's own requests, resources and policies. `highlevel ui nav header` lists them across the top; `ui appearance --no-dark` makes the app light only; `ui brand --icon ShoppingBag --name Northwind` puts the app's mark and name where the kit draws its logo, and draws the browser's icon from it.
- **Components**: pages are made of blocks: layout (header, grid, section, tabs, text, callout, divider), data (stat, progress, chart, table, list, timeline, kanban) and input (details, form, action). A model's pages are default compositions of them, changed block by block, and pages of their own hold whatever they are given: `highlevel add page Overview --range 30d`, `add block Overview chart model=Order x=created_at series=status`. A block that reads records is a server component: a method of its page's controller, under the model's policy, read as a deferred prop, with its search, sort, page, range and moved cards answered by endpoints that follow from it. `highlevel page data Overview` is a dry run of a page on sample records. Their look is design tokens in shadcn's registry format, laid over the kit's: `highlevel ui token primary "oklch(0.55 0.22 263)"`, `ui import` for a shadcn theme, `ui export` for a registry item `npx shadcn add` takes.
- **Native functions**: declaring one reserves its name in PHP, Go and Rust with a stub. A language can be generated only when every function is written in it.

Not yet: the kit's Vue and Svelte versions; the agent panel with OpenAI; deploy. Go and Rust come after PHP is complete, UI included. See the roadmap in `docs/cli.md`.

## Documents

- `docs/cli.md`: the command line, the console and the agent panel, with what works now and what is planned.
- `docs/spec.md`: the entry reference, with every kind, the standard functions and the glossary. Also copied into each project as `highlevel/skills/spec.md`, and served to agents by `highlevel mcp` one topic at a time.

## Tests

```
cargo test
```

Unit tests cover the source reader, the checker, the reading and checking of every kind of step, the standard functions, the app manifest, the operations, the OpenAPI document, the change watcher, the dry run (values, the sample records, endpoints, actions, jobs and events on the example app, and formatted text, tags, pairs and files taken as the app takes them), the MCP tool table, the console's guard on its API and the reading of an agent's output. `tests/cli.rs` drives the binary through whole projects: check, plan, apply, a second apply that changes nothing, a new field that produces a second migration, an escaped file, a destructive change, every edit command, checked writes, dry runs, the tests of actions (written, played, failing when the steps change, following a rename) and direct calls of functions, a `dev` session with its console and a job run against a stand-in for PHP, the pages on a stand-in for the starter kit (tokens set, refused, imported from a shadcn theme and exported, the stylesheet, the kit wired once, the pages taken away again), pages composed block by block (added, nested, moved, changed, refused, reset) and read from sample records, a conversation with the MCP server and an agent's first minute in an empty folder, and the console's HTTP API from an empty folder to an applied app, with an agent run, resumed and stopped against a stand-in for Claude Code.

`tests/console/walk.js` drives the console in a real browser (Node with Playwright and Chromium): the wizard from an empty folder to a storyboard, then every editor on the example app (a step added inside a loop, an endpoint, a new action and a notification among them), each change checked in the entry files, refusals, the art board (zoom, fit, the map, dragging), the entry points and their workflows, composing (an endpoint, a schedule and a record event each made from one form, steps put in between and before others), the play button (a run played over the cards, replayed as nobody, on another record, with other input and with a stand-in value), the function library (a standard and a native function called with arguments; a test tried, kept, failing, passing again once the steps are changed, renamed and removed), the Design view (a preset and typed tokens seen in both previews before they are saved, a theme pasted as CSS, the export, the sidebar closed to its icons, the header and its menus, light only, the mark as letters and as an icon with a name of its own, the corners on a slider, compact and flat, and what is saved of them), the Pages view (the page in the app's sidebar, whose links open other pages, tags, files and formatted text drawn in a model's table and form, a block chosen in the page, its props saved, the range read again, a block dragged, one added from the palette and removed, a model's page written out and reset, a page added and removed), an apply, and an agent that changes the app through the MCP server while the storyboard follows.

```
cargo build && node tests/console/walk.js
```

`tests/e2e/run.sh` tests the generated code itself against real databases. It builds a Laravel app, generates the example into it, and for each of SQLite, PostgreSQL, MySQL and MariaDB runs Pint over every PHP file, after the first apply and again after the renames and changes, the migrations, the feature test of the API (sign-in, search, and actions that write, fail and roll back, loop and notify), the tests Highlevel generates for the app, the same searches answered by a real Meilisearch, a call to every endpoint held against the generated OpenAPI document, a round of renames and column changes that must keep the data, a full rollback, a job run by hand, and a `highlevel dev` session in which a field added while the app is served reaches the API, the same through the console running beside it, and a dropped column that waits for consent given in the console. The databases and Meilisearch run in Docker (`tests/e2e/docker-compose.yml`); PHP, Composer and the binary run on the host.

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
highlevel doctor                 # lists the steps above and below, and checks them
touch database/analytics.sqlite  # the second connection's database
php artisan migrate
```

Add `<env name="DB_ANALYTICS_DATABASE" value=":memory:"/>` to `phpunit.xml`, then run `php artisan test --filter=HighlevelTest`.
