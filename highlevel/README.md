# Highlevel

Describe an app as JSON entries; get ordinary Laravel code.

Highlevel is one command-line program. It keeps an app as a small set of JSON entries in the project's `highlevel/` folder: its models, policies, API, jobs, actions, notifications, schedules and pages. From them it generates the code of a Laravel app in PHP, Go or Rust, on that language's starter kit, and keeps the code in step as the entries change.

You change the entries from the command line, in the browser with the **console**, or through a coding agent; all three use the same operations and the same checks. Before any code exists, a **dry run** plays a request, job or action in memory and shows what it would do.

```
highlevel dev    # opens the console in your browser: your stack's tools, then your first project
```

The console asks PHP, Go or Rust, checks what that stack needs and installs what is missing with each tool's own installer, showing its output as it runs. Then **New project** makes the app from its language's starter kit and opens it, with an agent beside it if you have one. Run in your home folder, `highlevel dev` keeps the projects in `~/Highlevel`; anywhere else, in the folder it is run in.

From the terminal instead, `highlevel new shop` makes an app in `./shop` (it asks PHP, Go or Rust, or pass `--lang go`). Or describe the app before making it: `highlevel init` in an empty folder writes the entries alone, which you change with `highlevel add …`, and dry runs play the app's requests, jobs and actions before any code exists. `highlevel new` in the same folder later makes the app around them.

## Install

**A prebuilt binary.** Each release on GitHub carries Highlevel for Linux (x86_64 and arm64, linked statically, so it runs on any distribution), macOS (Intel and Apple silicon) and Windows, each archive with its SHA-256 sum. Download the archive for your system from the [Releases page](https://github.com/hlorg/highlevel/releases), check it, and put `highlevel` on your `PATH`:

```
sha256sum -c highlevel-v0.1.0-x86_64-unknown-linux-musl.tar.gz.sha256    # on macOS: shasum -a 256 -c
tar -xzf highlevel-v0.1.0-x86_64-unknown-linux-musl.tar.gz
cp highlevel-v0.1.0-x86_64-unknown-linux-musl/highlevel ~/.local/bin/
highlevel --version
```

The binaries are not signed. On macOS, a binary downloaded in a browser is held back until you clear it: `xattr -d com.apple.quarantine ~/.local/bin/highlevel`. On Windows, use the Linux binary under WSL: the Windows binary is built too, but Highlevel is not tested on Windows yet.

**From source**, with a recent stable Rust and Cargo (it is built and tested with Rust 1.97):

```
git clone https://github.com/hlorg/highlevel
cd highlevel
cargo build --release
cp target/release/highlevel ~/.local/bin/
highlevel --version
```

Highlevel is under the MIT licence ([LICENSE](LICENSE)); the work of others it carries is listed in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md), and the packages its features follow are credited in [the module docs](docs/modules.md#credits).

## Three languages

Each app is generated in one language at a time, on that language's [shadcn Laravel starter kit](https://github.com/shadcn/laravel-starter-kits). The entries, the API's answers and the pages are the same in all three, and [`highlevel conform`](docs/conformance.md) holds each app to the same 571 cases.

| Language | Framework and kit | What you need |
| --- | --- | --- |
| PHP (the default) | Laravel, on php-react | PHP 8.3 or later, Composer, Node.js, and pnpm for `highlevel new` (`npm install -g pnpm`) |
| Go | Laravel for Go (`go.laravel.com`), on go-react | Go 1.21 or later, which fetches the Go each app asks for; Node.js; and the [Laravel CLI](https://laravel.com/docs/installation) for `highlevel new` |
| Rust | Laravel for Rust (`laravel-rust`), on rust-react | Rust through rustup, which installs the 1.99 that the app's `rust-toolchain.toml` pins; a C compiler; Node.js; and the Laravel CLI for `highlevel new` |

These are needed only to make and run the app: the entries, the console and dry runs need Highlevel alone. The console's Setup checks them and installs what is missing, and [`highlevel setup`](docs/start.md#setup) does the same from the terminal, asking before each; `highlevel doctor` checks them too, with the exact command or line for each. See [the same app in Go or Rust](docs/go-and-rust.md).

## Where to start

Start with `highlevel dev`. Outside a project it opens the console's work directory, where your stack's tools are installed and projects are made; in a project it runs the app with the console beside it. From the terminal instead, `highlevel setup` installs what your stack needs, asking before each tool; `highlevel new <name>` makes an app in a new folder, and `highlevel init` writes the entries alone, with no app around them yet, which `highlevel new` in the same folder later makes the app around. In an app made from a starter kit, `highlevel init` adds Highlevel to it. Then change the entries, and run `highlevel plan` and `highlevel apply`. `highlevel doctor` says what the app still needs. (`highlevel` alone says where to start, and `highlevel --help` lists every command.)

- [Tutorial](docs/tutorial.md): a shop in ten minutes, from the first model to a tested action. A test runs it as written.
- [The command line](docs/cli.md): every command, one line each, linked to its page.
- [The console](docs/console.md): the app composed in the browser.
- [Deploying](docs/deploy.md): the app on Laravel Cloud, from the terminal, the console or an agent.
- [The entry reference](docs/spec.md): every kind of entry, step and standard function.
- [Modules](docs/modules.md): Stripe, Slack, Claude and other services as tested actions, added with one command.
- [Glossary](docs/glossary.md): the words these docs use, with the standard term beside each.
- [Changelog](CHANGELOG.md): what arrived in each version, and what is planned.

## The console

`highlevel dev` in a folder with no project serves a work directory: the first visit asks your stack and installs its tools from the page, then lists your projects, each an app in its own folder, opened on its own. In a project, `highlevel dev` serves the console beside the running app, or alone until the app is made; `highlevel console` serves it alone, also in a folder with nothing in it yet. It uses the entries' own nouns: model, job, hook, resource, policy, endpoint, schedule, command. See [the console](docs/console.md).

- **Work directory**: the projects, **New project**, and the tools each stack needs, installed from their official installers with their output shown as it comes.
- **Studio**: a bar of sections (Home, Models, API, Storyboard, Entry points, Functions, Pages, Design, Settings), ⌘K for anything, and the agent docked beside them.

- **Wizard**: six steps from an empty folder to an app with models, policies and an API, then **Make the app**, which makes the app around them in the folder and shows each step as it runs.
- **Storyboards**: each model as a lane of the screens it implies (its fields, table, forms, policy, hooks and endpoints). Click a frame to change it.
- **Jobs, actions and entry points**: each drawn as its steps in order, in words, with a form for every kind of step; every way into the app, with its workflow.
- **Play**: a dry run of any entry point: what each step did, the answer, and the mail and jobs it would set off.
- **Functions, Design and Pages**: what a step can call, with the tests of each action; the look of the app's pages; each page, block by block.
- **Review and apply**: the database, API and file changes, with a tick box for each consent, and what stands in the way when an apply is refused.
- **Agent**: Claude Code, OpenCode or Grok Build, as installed on your computer, using the same operations while the storyboard follows. Highlevel holds no key and no sign-in.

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

- **Entries** for the app, models, policies, events, listeners, jobs, actions, notifications, commands, native functions, requests, resources, controllers, schedules, pages and the glossary. See [the entry reference](docs/spec.md).
- **Fields** of every common kind, from text and money to tags, files, images and relations, each with its own control in the forms, cell in the tables, filter and export.
- **Steps** that read and write records, branch, loop, start jobs, notify, give a value back or refuse, each checked against the models, the functions and what the steps before it left.
- **Code**: migrations, models, observers, policies, form requests, API resources, controllers and routes, jobs, events, listeners, notifications, commands, schedules, an OpenAPI 3.1 document, and in PHP a factory per model and feature tests. Every PHP file is as Laravel's formatter leaves it.
- **Pages**: a list, a form and a record page for each model of the API, as Inertia and React pages on the starter kit, made of blocks that read records under the model's policy. See [pages](docs/pages.md).
- **Safe changes**: `check` reports every problem in one run; `plan` shows each change first; `apply` stops before it loses data, breaks API clients or overwrites a generated file edited by hand, until you say so. A renamed model or field keeps its data. See [the change loop](docs/change.md).
- **Your own code beside it**: native functions in `highlevel/native/`, a class of yours over each generated model, policy, request and resource, custom page blocks, and `eject` for a file you take over.
- **Signing in and search**: Sanctum tokens, and Scout search on the database or Meilisearch.
- **Running and trying**: `highlevel dev` runs a PHP app with its queue worker, its scheduler and the console, and applies each change as it is made; `highlevel try` is a dry run from the terminal. See [running and trying](docs/run.md).
- **Deploying**: `highlevel deploy` puts the app on Laravel Cloud through Cloud's own CLI, which signs in with the browser, and streams each build and deploy step as it runs; the console's Deployments does the same with a button. Each deployment's record and log are kept in the project. See [deploying](docs/deploy.md).
- **Modules**: Stripe, Slack, Discord, Telegram, Twilio, WhatsApp, Mailchimp, HubSpot, Claude, Turnstile, GitHub, Notion and more, as actions with their tests, added with `highlevel add module stripe` and updated the same way. See [modules](docs/modules.md).
- **Agents**: `highlevel mcp` serves the same operations as tools over the Model Context Protocol, and every command prints JSON with `--json`. See [agents](docs/agents.md).
- **State as data**: `highlevel/state/` holds the whole app as JSON (its manifest, its schema, every batch of schema changes and the hash of every generated file) and is checked before each plan.

## Developing Highlevel

`cargo test` runs the unit tests and the tests that drive the binary through whole projects. [CONTRIBUTING.md](CONTRIBUTING.md) describes every suite: the console in a real browser, the generated PHP against real databases, and the conformance suite.
