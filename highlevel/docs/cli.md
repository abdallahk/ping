# The `highlevel` command line (draft)

One binary, installed once per machine. It works on the project in the current folder, or the nearest parent folder that has `highlevel/app.hl`.

Status of each command is marked **v0.1** (works in this prototype) or **planned** (designed, prints a notice and exits with code 2).

```
highlevel [-C <dir>] [--json] <command>
```

| Global option | Meaning |
| --- | --- |
| `-C`, `--project <dir>` | Run as if started in that folder. |
| `--json` | Print one JSON object instead of text. Every command supports it. This is the interface for agents and scripts until `highlevel mcp` exists. |

| Exit code | Meaning |
| --- | --- |
| 0 | Done. |
| 1 | The spec is invalid, or the command could not do what was asked. Nothing was changed. |
| 2 | Wrong usage, or the command is planned and not part of this version. |

## The loop

```
highlevel add …      change the spec (or edit the .hl files)
highlevel check      is the spec valid?
highlevel plan       what would change?
highlevel apply      write the code
php artisan migrate  Laravel applies the schema changes
```

## Starting

### `highlevel new <name>` — v0.1

Creates a Laravel app with `composer create-project laravel/laravel <name>` and adds a `highlevel/` folder to it.

- `--bare`: create only the folder and the spec, without running Composer.

### `highlevel init` — v0.1

Adds a `highlevel/` folder to the app in the current folder: `app.hl`, and the spec reference in `skills/spec.md`.

- `--name <name>`: the app name. Default: the folder name.

## Reading

### `highlevel check` — v0.1

Parses and checks the whole spec. Reports every problem with file, line, column, the source line and a suggested fix. Changes nothing.

```
error[policy]: resource `Order` exposes `delete`, but the entity has no policy rule for it
  --> highlevel/api/v1.hl:9:12
   |
 9 |   resource Order
   |            ^^^^^
   = help: add `delete: <rule>` under `policy` in entity `Order`, or leave it out with `only`
```

### `highlevel status` — v0.1

Shows what is built and what can run:

- the spec's size and the app's targets;
- for each language, whether it can be generated, or which native functions block it;
- each native function's state in PHP, Go and Rust: `written`, `stub` or `missing`;
- whether the folder is a Laravel app, whether the provider is registered, whether Sanctum is installed;
- the domains, with what each holds and where its code is generated;
- the database connections;
- **escaped** files: generated files edited by hand;
- what `apply` would change.

### `highlevel plan [--lang <lang>]` — v0.1

Shows what `apply` would do and changes nothing. `+` create, `~` update, `-` delete, `!` escaped or in the way. Schema changes are listed separately; a change that loses data is marked. API changes are listed too, compared with the app as last applied; a change that breaks existing clients is marked.

`plan` stops if the stored state does not add up. See `highlevel state`.

### `highlevel state [--repair]` — v0.1

Checks the stored state in `highlevel/state/`:

- each state file against its recorded hash;
- `schema.json` against the batch records, by replaying them;
- `app.json` against the spec.

Exits with code 1 if the state cannot be trusted. `--repair` rebuilds `schema.json` from the batch records, which are the source of truth.

### `highlevel routes` — v0.1

Lists every API endpoint, the operation behind it and who is allowed to call it.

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

## Writing

### `highlevel apply [--lang <lang>]` — v0.1

Generates code. In order:

1. Checks the spec. Stops on any problem.
2. Writes a stub in PHP, Go and Rust for every native function that has none.
3. Stops if a native function has no real body in the target language, and lists them.
4. Builds the app manifest and makes the plan from it. Stops if the state cannot be trusted, a generated file has escaped, a change would lose data, or an API change would break clients.
5. Writes the files and the state: `app.json`, `schema.json`, `files.json` and the batch record.
6. Registers `HighlevelServiceProvider` in `bootstrap/providers.php` if it is not there. This is the only hand-owned file Highlevel touches.

| Option | Meaning |
| --- | --- |
| `--lang <php\|go\|rust>` | Language to generate. Default: the first of the app's targets. |
| `--allow-stubs` | Generate although some native functions are stubs. A stub fails with "not written yet" when called. In later versions only `highlevel dev` allows this. |
| `--allow-destructive` | Allow changes that drop a table or a column. |
| `--allow-breaking` | Allow API changes that break existing clients: a removed route, field, filter or sort, or a route that guests can no longer call. |
| `--force` | Overwrite escaped files. |

### `highlevel add …` — v0.1

Each `add` builds the new spec text, checks the whole spec with it, and writes only if the result is valid. The console and the agent interface will call the same operations.

```
highlevel add entity Order number:text:unique total:money status:enum(draft,paid)=draft customer:Customer --domain Sales
highlevel add field Order note:longtext?
highlevel add policy Order "list, show: authenticated" "delete: role(admin)"
highlevel add resource Order --fields id,number,total --filter status --sort total
highlevel add native send_receipt --param order:Order --uses mail
highlevel add job SendReceipt --param order:Order --retries 3 --do "send_receipt(order)"
highlevel add schedule "daily at 02:00" PruneDrafts
```

`--domain Sales` files the entity or job under that domain: the spec file goes to `highlevel/domains/sales/`, and the code is generated under `app/Domains/Sales/`.

Fields are written `name:type`, then any rules, then an optional default: `sku:text:unique`, `quantity:integer:min(1)=1`, `note:text?`. A capitalised type is a relation: `customer:Customer`, `items:OrderItem[]`.

| Command | Options |
| --- | --- |
| `add entity <Name> [fields…]` | `--domain Name` |
| `add field <Entity> <field>` | |
| `add policy <Entity> "<operations>: <who>"…` | Rules as in the spec; repeat for more |
| `add resource <Entity>` | `--api v1`, `--fields`, `--only`, `--filter`, `--sort` |
| `add native <name>` | `--param name:type` (repeat), `--returns type`, `--uses a,b` |
| `add job <Name>` | `--domain Name`, `--param name:type` (repeat), `--sync`, `--timeout n`, `--queue q`, `--retries n`, `--do "fn(args)"` (repeat) |
| `add schedule "<cadence>" <Job>` | `--sync`, `--timezone tz` |

Planned: `add hook`, `add endpoint`, `add page`, `remove …`, `rename …` (a rename that keeps the data).

## Planned commands

| Command | Version | Purpose |
| --- | --- | --- |
| `highlevel fn test <name>` | v0.2 | Run a function's examples, or call it with arguments. |
| `highlevel mcp` | v0.3 | Serve the operations to coding agents over MCP. |
| `highlevel dev` | v0.4 | Run the app server, front-end server, queue workers and scheduler. Watch `highlevel/`, regenerate and reload on change. The only place stubs are allowed. |
| `highlevel console` | v0.4 | The visual builder: entities, API endpoints, schedules, and functions without code. |
| `highlevel schedule run <Job>` | v0.4 | Run a schedule's job once, now. |
| `highlevel diff` | v0.4 | Show how the spec changed since the last apply. |
| `highlevel upgrade` | v0.5 | Move the project to a newer Highlevel version. |
| `highlevel deploy <platform>` | v0.6 | Deploy the generated app. |

`hl` will be installed as a short alias of `highlevel`.

## What Highlevel keeps in the project

| File | Content |
| --- | --- |
| `highlevel/*.hl` | The spec. Written by people, the console, or agents. |
| `highlevel/native/` | Native function bodies and stubs. Written by people. |
| `highlevel/state/app.json` | The app manifest: the whole app as of the last apply, as data, with defaults filled in. It is a set of registries (models, observers, policies, events, listeners, jobs, commands, notifications, services, actions, middleware, requests, resources, controllers, routes, schedules). Language-neutral, and the only thing an emitter reads. |
| `highlevel/state/files.json` | Every generated file with the hash of its content and the registry entry it was written from. A file whose content no longer matches has escaped. |
| `highlevel/state/schema.json` | The database schema as of the last apply: connections, tables, columns. Language-neutral. It can always be rebuilt from the batch records. |
| `highlevel/state/migrations/000001.json` | One record per batch of schema changes. Written once. Each language's emitter turns a record into migrations for that language's Laravel migrator, one file per database connection. |

All of it belongs in version control. Everything in `state/` is written by the tool; a hand edit there is flagged like any other escaped file.

## Roadmap

| Version | Scope |
| --- | --- |
| **v0.1** (this prototype) | Spec, check, plan, apply. The app manifest and its registries. PHP back end: domains, models, policies, named database connections, API resources, native functions, jobs, commands, hooks as observers, events and listeners, schedules, migrations. |
| v0.2 | The logic language: `fn`, `action`, conditions and loops in jobs; `highlevel fn test`. Notifications. These fill the `actions` and `notifications` registries. |
| v0.3 | `highlevel mcp`, and skills for agents. |
| v0.4 | `highlevel dev` with hot reload; the console. |
| v0.5 | A second language, and a conformance suite that runs the same tests against each. |
| v0.6 | `highlevel deploy`. |
