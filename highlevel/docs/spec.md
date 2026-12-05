# The Highlevel spec language (v0.1)

This file is copied into every project as `highlevel/skills/spec.md`. It is the reference for people and for coding agents.

A Highlevel project is a Laravel app with a `highlevel/` folder. The `.hl` files in that folder describe the app. `highlevel apply` turns them into ordinary Laravel code. The spec is the source of truth: change the spec, never the generated files.

## Rules that always hold

- Indentation is two spaces. Tabs are an error.
- `#` starts a comment.
- Entity and job names start with a capital letter (`OrderItem`). Field, function and connection names are lower case with underscores (`unit_price`).
- A file can hold any number of declarations. The file layout is a convention, not a rule.
- Access is denied unless a policy allows it.
- Run `highlevel check` after every edit. It reports every problem, with the file, line and a suggested fix.

## Layout

```
highlevel/
  app.hl                       the app, its targets and primitives
  domains/sales/entities/*.hl  one entity per file, grouped by domain
  domains/sales/jobs/*.hl      one job per file, grouped by domain
  entities/*.hl, jobs/*.hl     entities and jobs that belong to no domain
  api/v1.hl                    the API
  schedule.hl                  schedules
  native.hl                    native function declarations
  native/                      native function bodies: <name>.php, <name>.go, <name>.rs
  skills/                      this file
  state/                       written by the tool, as JSON; never edited by hand
    app.json                   the whole app as of the last apply, as registries
    schema.json                the database schema as of the last apply
    migrations/*.json          one record per batch of schema changes
    files.json                 every generated file, its hash and the registry entry it came from
```

To learn what the app is, read `state/app.json` or run `highlevel registry`, rather than parsing the `.hl` files. To change the app, edit the `.hl` files or use `highlevel add`; never edit anything in `state/`.

## app and primitives

```
app shop
  targets php
  timezone UTC

primitives
  db sqlite
  db analytics pgsql
  queue database
  scheduler cron
  mail log
```

`targets` lists the languages the app can be generated in: `php`, `go`, `rust`. Version 0.1 generates `php`.

Primitives are the services the app uses: `db`, `queue`, `scheduler`, `cache`, `storage`, `mail`, `auth`, `realtime`, `http`. Each takes a provider name.

- A job that runs async needs `queue`.
- A schedule needs `scheduler`.

### Database connections

`db <driver>` is the app's default database. It uses Laravel's own default connection, set in `.env`.

`db <name> <driver>` declares a second connection that is open at the same time. Drivers: `sqlite`, `mysql`, `mariadb`, `pgsql`, `sqlsrv`. Its settings are generated into `config/highlevel.php` and read from `DB_<NAME>_*` variables in `.env` (`DB_ANALYTICS_HOST`, `DB_ANALYTICS_DATABASE`, and so on). No secret is written to a file.

## domain

```
domain Sales

entity Order
  number text unique
```

A `domain` line files every entity and job declared after it, in the same file, under that domain. A domain name is one capitalised word: `Sales`, `CustomerCare`.

Domains organise the generated code. They do not change behaviour: names stay unique across the whole app, tables and routes are the same, and an entity in one domain can relate to an entity in another.

| Declared | Generated under | Namespace |
| --- | --- | --- |
| under `domain Sales` | `app/Domains/Sales/` | `App\Domains\Sales\Models`, `…\Policies`, `…\Jobs`, `…\Http` |
| with no domain | `app/` | `App\Models`, `App\Policies`, `App\Jobs`, `App\Http` |

## entity

```
entity Order
  number text unique
  status enum(draft, paid, shipped) = draft
  total money min(0) = 0
  note longtext?
  customer -> Customer
  owner -> User
  items -> OrderItem[]

  policy
    list, create: authenticated
    show, update: owner(owner) or role(admin)
    delete: role(admin)

  on created -> job SendReceipt
```

Every entity gets `id`, `created_at` and `updated_at`.

### Fields

`name type[?] [unique] [min(n)] [max(n)] [= default]`

| Type | Meaning |
| --- | --- |
| `integer` | whole number |
| `decimal` | number with four decimal places |
| `money` | amount with two decimal places |
| `text` | up to 255 characters |
| `longtext` | text of any length |
| `boolean` | `true` or `false` |
| `date`, `datetime` | a day; a moment |
| `email` | a checked email address |
| `enum(a, b, c)` | one of the listed values |
| `-> Entity` | belongs to one record of another entity |
| `-> Entity[]` | has many records; the other entity must point back with `-> ThisEntity` |

- `?` makes the field optional.
- `unique` forbids two records with the same value.
- `min(n)` and `max(n)` bound a number's value or a text's length.
- `= value` sets the default.
- `User` is built in. Relate to it with `-> User`.

### Connection

`connection analytics` on its own line puts the entity on a named database connection. A relation between entities on different connections keeps the id and an index, with no foreign key, because a database cannot enforce a key across connections.

### Policy

`operation, operation: rule or rule`

Operations: `list`, `show`, `create`, `update`, `delete`.

| Rule | Allows |
| --- | --- |
| `public` | anyone, signed in or not |
| `authenticated` | any signed-in user |
| `role(admin)` | users whose `role` is `admin` |
| `owner(field)` | the user the `-> User` field points to; not valid for `list` or `create` |

An operation with no rule is denied to everyone.

### Hooks

`on created -> job SendReceipt`

Events: `created`, `updated`, `deleted`. The job must take exactly one parameter, of this entity's type. A hook can override the job's run mode:

```
  on created -> job SendReceipt
    run sync
```

A hook becomes three registry entries: the model's observer (`OrderObserver`), the event it announces (`OrderCreated`), and a listener that starts the job (`SendReceiptOnOrderCreated`). Code of your own can listen to the same event.

## api

```
api v1
  auth token

  resource Order
    only list, show, create
    fields id, number, status, total, customer.name, created_at
    filter status, customer
    sort total, created_at
```

- `auth token` requires a bearer token (Laravel Sanctum). `auth none` does not.
- An operation whose policy rule is `public` is reachable without a token, even under `auth token`. A token that is sent still identifies the caller.
- `only` limits the operations. Without it all five are exposed.
- `fields` is required. Nothing is exposed unless it is listed. `customer.name` reaches one relation deep.
- `filter` lists fields a client may filter by: `?status=paid`, `?customer=3`.
- `sort` lists fields a client may sort by: `?sort=total`, `?sort=-total` for descending.
- Every exposed operation needs a policy rule on the entity. `check` refuses otherwise.

Routes: `GET /api/v1/orders`, `GET /api/v1/orders/{id}`, `POST`, `PATCH`, `DELETE`. Lists are paginated: `?per_page=50`, at most 100.

## native fn

```
native fn send_receipt(order: Order)
  uses mail

native fn prune_drafts(older_than_days: integer) -> integer
```

A native function is written by hand in the target language. Declaring it reserves the name in PHP, Go and Rust: Highlevel writes a stub for each into `highlevel/native/`. A stub reports "not written yet" when called.

- Parameter and return types: any scalar type, or an entity name. Add `?` for optional.
- `uses` lists the primitives the function needs.
- `apply` generates a language only when every function has a real body in that language. Otherwise it lists the ones that are missing.

A PHP body is a closure:

```php
<?php

use App\Models\Order;

return function (Order $order): void {
    // …
};
```

## job

```
job SendReceipt(order: Order)
  queue mail
  retries 3
  timeout 30
  do send_receipt(order)
```

- A job runs `async` on a queue worker unless it says `run sync`. A sync job runs in the calling process and must set `timeout` (seconds).
- `do` calls a native function. Steps run in order. Arguments are the job's parameters or literal values.
- `retries` is the number of extra attempts after a failure.
- A job with no parameters also gets a command, so it can be run by hand: `php artisan job:prune-drafts`. Add `--queue` to hand it to the queue workers instead.

## schedule

```
schedule
  daily at 02:00 -> job PruneDrafts
  weekly on monday at 9:00 -> job WeeklyReport
    run async
    timezone Europe/London
  every 5 minutes -> job Heartbeat
    overlap allow
    servers all
```

A schedule always runs a job, and the job takes no parameters.

Cadences, in Laravel's own words:

| Cadence | Runs |
| --- | --- |
| `every minute`, `every 5 minutes` | each minute; every n minutes |
| `hourly`, `every hour`, `every 2 hours` | on the hour |
| `daily`, `daily at 02:00`, `every day at 02:00` | once a day |
| `weekly`, `weekly on monday at 9:00`, `every monday at 9:00` | once a week |
| `monthly`, `monthly at 06:00` | on the first of the month |
| `cron "*/10 * * * 1-5"` | any five-field cron expression |

Settings, each on its own line under the entry:

| Setting | Default | Meaning |
| --- | --- | --- |
| `run sync` or `run async` | the job's own mode | where the job runs |
| `timezone Europe/London` | the app's timezone | the clock the cadence uses |
| `overlap skip` or `overlap allow` | `skip` | whether a run may start while the last one is still going |
| `servers one` or `servers all` | `one` | whether each server runs it, or only one |
| `paused` | not paused | keep the entry, do not run it |

## What gets generated (PHP)

| Spec | Registry | Laravel code |
| --- | --- | --- |
| entity | `models` | `Models/X.php`, and a migration |
| policy | `policies` | `Policies/XPolicy.php` |
| hook | `observers`, `events`, `listeners` | `Observers/XObserver.php`, `Events/XCreated.php`, `Listeners/JobOnXCreated.php` |
| job | `jobs` | `Jobs/X.php` |
| job with no parameters | `commands` | `Console/Commands/RunX.php` |
| native fn | `services` | a typed wrapper in `app/Highlevel/Native.php` |
| resource | `requests`, `resources`, `controllers` | form requests, API resource and controller under `Http/…/Api/V1` |
| resource | `routes`, `middleware` | `routes/highlevel/api_v1.php`, `app/Highlevel/ForceJson.php`, `app/Highlevel/OptionalAuth.php` |
| schedule | `schedules` | entries in `app/Providers/HighlevelServiceProvider.php` |
| named connection | | `config/highlevel.php`, and a migration file of its own in each batch |

The provider also registers the policies, the listeners of a domain and the commands. Classes are written under `app/`, or under `app/Domains/<Name>/` for a domain.

Schema changes are worked out from the spec, saved as JSON in `highlevel/state/migrations/`, and written as Laravel migrations. Laravel's migrator runs them: `php artisan migrate`.

## State

Everything Highlevel knows about the app as applied is JSON in `highlevel/state/`, and belongs in version control.

- `app.json` is the app manifest, with defaults filled in. It is a set of registries, one list for each kind of thing the app has, named in Laravel's words:

  `models`, `observers`, `policies`, `events`, `listeners`, `jobs`, `commands`, `notifications`, `services`, `actions`, `middleware`, `requests`, `resources`, `controllers`, `routes`, `schedules`.

  Every entry has a name and the domain it is filed under, and refers to other entries by name: a route names its controller and middleware, a controller names its resource and requests, a listener names its event and job. `notifications` and `actions` are empty in v0.1; the spec has no way to declare one yet.
- The manifest is the only thing the code generators read. The spec is parsed and checked, the manifest is built and written as JSON, and the schema, the migrations and every generated class are worked out from that JSON. `files.json` records which registry entry each file was written from.
- `plan` compares the spec with `app.json`. An API change that would break a client, such as a removed route or field, stops `apply` unless `--allow-breaking` is passed.
- The batch records in `migrations/` are the source of truth for the schema. `schema.json` must agree with them. If it does not, `plan` and `apply` stop, and `highlevel state --repair` rebuilds it.

## Generated files are not edited

Highlevel records a hash of every file it writes. A generated file edited by hand has **escaped** the spec: `highlevel status` flags it, and `highlevel apply` refuses to run until the change is moved out or `--force` is passed. Put custom code in files of your own, or in a native function.

## Not in v0.1

The logic language (`fn`, `action`, conditions and loops in jobs), custom endpoints, UI pages, the console, changing the type of an existing column, and the Go and Rust emitters. `check` says so when a spec uses one of them.
