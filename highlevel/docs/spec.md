# Highlevel entries (v0.1)

This file is copied into every project as `highlevel/skills/spec.md`. It is the reference for people and for coding agents.

A Highlevel project is a Laravel app with a `highlevel/` folder. The JSON files in that folder describe the app as a set of **entries**: a model, a policy, a job, a controller. `highlevel apply` turns them into ordinary Laravel code. The entries are the source of truth: change the entries, never the generated files.

There is no language to learn. Structure is JSON. Logic is a list of function calls: a large set of standard functions can be called directly, and anything else is a native function, declared as an entry and written by hand.

## Rules that always hold

- Every entry is a JSON object with a `"kind"`. A file holds one entry, or a list of entries.
- An unknown key is an error, never ignored.
- Class-like names start with a capital letter (`OrderItem`, `SendReceipt`). Field, function, parameter and connection names are lower case with underscores (`unit_price`).
- Names are unique across the app, whatever domain they are filed under. Entries refer to each other by name.
- Access is denied unless a policy allows it.
- Run `highlevel check` after every edit. It reports every problem in one run, with the file, the place inside the entry and a suggested fix:

```
error[job]: unknown field of Order `nmber`
  --> highlevel/domains/sales/jobs/SendReceipt.json: SendReceipt: steps.2
  = help: did you mean `number`?
```

## Layout

The files can be laid out in any way, because each entry says what it is. `highlevel add` writes one entry per file, in this layout:

```
highlevel/
  app.json                                the app entry
  glossary.json                           what things mean
  schedules.json                          a list of schedule entries
  services/send_receipt.json              native function declarations
  models/Warehouse.json                   entries that belong to no domain:
  policies/, events/, listeners/,         one folder per kind
  jobs/, commands/
  requests/v1/, resources/v1/,            API entries, by API version
  controllers/v1/
  domains/sales/models/Order.json         the same folders, per domain
  domains/sales/jobs/SendReceipt.json
  native/                                 native function bodies: <name>.php, <name>.go, <name>.rs
  skills/                                 this file
  state/                                  written by the tool; never edited by hand
```

`highlevel format` rewrites every source file the way `add` writes them, without changing what they say.

| Kind | What it is | Laravel code |
| --- | --- | --- |
| `app` | name, targets, connections, primitives, APIs | `config/highlevel.php`, the service provider |
| `model` | a table and its fields | `Models/X.php`, a migration |
| `policy` | who may do what to a model | `Policies/XPolicy.php` |
| `event` | a moment in a model's life | `Events/XCreated.php`, `Observers/XObserver.php` |
| `listener` | starts a job when an event happens | `Listeners/JobOnXCreated.php` |
| `job` | a list of function calls | `Jobs/X.php` |
| `command` | runs a job from the terminal | `Console/Commands/RunX.php` |
| `service` | a native function | a typed wrapper in `app/Highlevel/Native.php` |
| `request` | the checked input of a write endpoint | `Http/Requests/Api/V1/StoreXRequest.php` |
| `resource` | the shape of a model in API responses | `Http/Resources/Api/V1/XResource.php` |
| `controller` | the API endpoints of a model | `Http/Controllers/Api/V1/XController.php`, routes |
| `schedule` | runs a job on a cadence | an entry in the service provider |
| `glossary` | what things mean | docblocks and comments |

## app

```json
{
  "kind": "app",
  "name": "shop",
  "targets": ["php"],
  "timezone": "UTC",
  "connections": {"default": "sqlite", "analytics": "pgsql"},
  "primitives": {"queue": "database", "scheduler": "cron", "mail": "log"},
  "apis": [
    {"version": "v1", "auth": "token"}
  ]
}
```

- `targets` lists the languages the app can be generated in: `php`, `go`, `rust`. Version 0.1 generates `php`.
- `connections` are the databases, by name, each with its driver: `sqlite`, `mysql`, `mariadb`, `pgsql`, `sqlsrv`. `default` is Laravel's own default connection, set in `.env`. Any other name is a second connection that is open at the same time. Its settings are generated into `config/highlevel.php` and read from `DB_<NAME>_*` variables in `.env`. No secret is written to a file.
- `primitives` are the infrastructure the app uses, each with a provider name: `queue`, `scheduler`, `cache`, `storage`, `mail`, `auth`, `realtime`, `http`, `search`. A job that runs async needs `queue`. A schedule needs `scheduler`. A standard function such as `mail.send` needs its primitive. A searchable model needs `search`, whose provider is the engine: `database`, `collection` or `meilisearch`.
- `apis` lists the API versions. `"auth": "token"` requires a bearer token (Laravel Sanctum) and gives the API endpoints to sign in and out; `"auth": "none"` does neither. `"register": true` lets anyone create an account. See [Signing in](#signing-in).

## Domains

Most entries take `"domain": "Sales"`. A domain name is one capitalised word.

Domains organise the generated code. They do not change behaviour: tables and routes are the same, and a model in one domain can relate to a model in another.

| Entry | Generated under | Namespace |
| --- | --- | --- |
| with `"domain": "Sales"` | `app/Domains/Sales/` | `App\Domains\Sales\Models`, `…\Policies`, `…\Jobs`, `…\Http` |
| with no domain | `app/` | `App\Models`, `App\Policies`, `App\Jobs`, `App\Http` |

## model

```json
{
  "kind": "model",
  "name": "Order",
  "domain": "Sales",
  "fields": [
    {"name": "number", "type": "text", "unique": true},
    {"name": "status", "type": "enum", "values": ["draft", "paid", "shipped"], "default": "draft"},
    {"name": "total", "type": "money", "min": 0, "default": 0},
    {"name": "note", "type": "longtext", "optional": true},
    {"name": "customer", "type": "belongs_to", "model": "Customer"},
    {"name": "owner", "type": "belongs_to", "model": "User"},
    {"name": "items", "type": "has_many", "model": "OrderItem"}
  ]
}
```

Every model gets `id`, `created_at` and `updated_at`. `User` is built in; relate to it with `"model": "User"`.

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
| `enum` | one of `values` |
| `belongs_to` | one record of `model` |
| `has_many` | many records of `model`; that model must point back with a `belongs_to` |

| Key | Meaning |
| --- | --- |
| `optional` | the field may be empty |
| `unique` | no two records share a value |
| `min`, `max` | bound a number's value or a text's length |
| `default` | the value a new record starts with |

### Renames and changes

`"was"` on a model or a field is the name it had before. `highlevel rename` writes it.

```json
{"kind": "model", "name": "Purchase", "was": "Order", "fields": [{"name": "reference", "was": "number", "type": "text"}]}
```

At the next `apply`, a table or column that still has the old name is renamed, with its rows, indexes and foreign keys. Without `"was"` the same edit would drop one column and add another. Once applied, `"was"` asks for nothing and can stay or go.

A field whose type, optionality, default or uniqueness changes is changed in place. A narrower type needs `--allow-destructive`. A field that becomes required needs a default, which rows with no value are given. A field that clients may filter or sort by gets an index.

`"connection": "analytics"` on the model puts it on a named database connection. A relation between models on different connections keeps the id and an index, with no foreign key, because a database cannot enforce a key across connections.

### Search

`"searchable"` lists the text fields a search looks in: `text`, `longtext`, `email` or `enum` fields.

```json
{"kind": "model", "name": "Order", "fields": […], "searchable": ["number", "note"]}
```

The model gets Laravel Scout's `Searchable` trait, and every list of it in the API takes `?search=`. A search takes the list's filters, sorts and pages: `GET /api/v1/orders?search=gift&status=paid&sort=-total`. Without a sort, the best match comes first.

The engine is the app's `search` primitive, and `SCOUT_DRIVER` in `.env` picks it at run time.

| Engine | How it searches |
| --- | --- |
| `database` | `LIKE` on the model's own table. Needs nothing else. |
| `collection` | In PHP, over the records. For tests and small tables. |
| `meilisearch` | A Meilisearch index per model: typo-tolerant, ranked. Each record's copy in the index also holds the fields its lists are filtered and sorted by. `config/highlevel.php` says what each index is searched, filtered and sorted by; `php artisan scout:sync-index-settings` sends that to Meilisearch, and `php artisan scout:import` indexes records that exist already. |

An index is named after the model's table, so a renamed model starts a new index: run `scout:import` for it after the migration.

## policy

```json
{
  "kind": "policy",
  "name": "OrderPolicy",
  "domain": "Sales",
  "model": "Order",
  "rules": {
    "list": ["authenticated"],
    "show": ["owner:owner", "role:admin"],
    "create": ["authenticated"],
    "update": ["owner:owner", "role:admin"],
    "delete": ["role:admin"]
  }
}
```

Operations: `list`, `show`, `create`, `update`, `delete`. Each lists who is allowed; any one of them is enough.

| Who | Allows |
| --- | --- |
| `public` | anyone, signed in or not |
| `authenticated` | any signed-in user |
| `role:admin` | users whose `role` is `admin` |
| `owner:field` | the user that `belongs_to` field points to; not valid for `list` or `create` |

An operation that is not listed is denied to everyone. A model has at most one policy.

## event and listener

```json
{"kind": "event", "name": "OrderCreated", "domain": "Sales", "model": "Order", "on": "created"}
```

```json
{"kind": "listener", "name": "SendReceiptOnOrderCreated", "domain": "Sales", "event": "OrderCreated", "job": "SendReceipt"}
```

An event is announced when a record of the model is `created`, `updated` or `deleted`. The model's observer is worked out from its events; it is not an entry.

A listener starts a job when the event happens. The job must take exactly one parameter, of the model's type. `"run": "sync"` or `"run": "async"` overrides the job's own run mode. Code of your own can listen to the same event.

`highlevel add hook Order created SendReceipt` writes both entries.

## job

```json
{
  "kind": "job",
  "name": "PruneDrafts",
  "domain": "Sales",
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

| Key | Meaning |
| --- | --- |
| `params` | what the job is given: `[{"name": "order", "type": "Order"}]`. A type is a scalar type or a model name; `"optional": true` allows it to be missing. |
| `run` | `async` (the default) runs on a queue worker. `sync` runs in the calling process and must set `timeout`. |
| `timeout` | seconds before the job is stopped |
| `retries` | extra attempts after a failure |
| `queue` | the queue to run on |
| `steps` | what the job does, in order |

### Steps

A step is one function call.

| Key | Meaning |
| --- | --- |
| `call` | the function: a standard one (`str.upper`) or a native one (`send_receipt`) |
| `args` | what to pass it, in order |
| `as` | a name for what it returns, for later steps to use |
| `when` | run the step only when this reference is true |

An argument is a value or a reference:

- A string that starts with `$` is a **reference** to a parameter or to an earlier step's result: `"$order"`, `"$removed"`.
- A reference can reach into a record: `"$order.number"`, `"$order.customer.email"`. A relation that is not set reads as nothing instead of failing.
- Anything else is the value itself: `30`, `true`, `"Draft orders removed: "`.
- A text that really starts with a dollar sign is written with two: `"$$9.99"`.

`check` knows every function's parameters and what it returns, so it rejects a call with the wrong number of arguments, an argument of the wrong type, a reference to something that does not exist, and a `when` that is not a true-or-false value. Conditions are computed by a step of their own (`is.greater`, `is.equal`, `str.contains`) and named with `as`.

There are no loops or branches beyond `when`. Logic that needs them belongs in a native function.

A job with no parameters can be run by hand through a command entry.

## command

```json
{"kind": "command", "name": "RunPruneDrafts", "domain": "Sales", "signature": "job:prune-drafts", "job": "PruneDrafts"}
```

`php artisan job:prune-drafts` runs the job in place; `--queue` hands it to the queue workers instead. The job must take no parameters. `highlevel add job` writes the command entry with the job when the job has none.

## Functions

`highlevel functions` lists everything a step can call. `highlevel functions str.` lists the ones whose name starts with `str.`.

### Standard functions

Built in, and the same in every target language. Their names always have a dot.

| Function | Returns | Meaning |
| --- | --- | --- |
| `str.upper(text: text)` | text | Upper case |
| `str.lower(text: text)` | text | Lower case |
| `str.title(text: text)` | text | Capitalise each word |
| `str.slug(text: text)` | text | A URL-safe form: `Hello World` to `hello-world` |
| `str.trim(text: text)` | text | Remove spaces at both ends |
| `str.length(text: text)` | integer | Number of characters |
| `str.limit(text: text, length: integer)` | text | Cut to a length, ending in `...` |
| `str.contains(text: text, part: text)` | boolean | Whether the text contains the part |
| `str.starts_with(text: text, part: text)` | boolean | Whether the text starts with the part |
| `str.ends_with(text: text, part: text)` | boolean | Whether the text ends with the part |
| `str.replace(text: text, search: text, with: text)` | text | Replace every occurrence |
| `str.join(first: any, second: any)` | text | Two values as one text |
| `str.uuid()` | text | A new unique id |
| `str.random(length: integer)` | text | Random letters and digits |
| `num.add(a: decimal, b: decimal)` | decimal | a + b |
| `num.subtract(a: decimal, b: decimal)` | decimal | a - b |
| `num.multiply(a: decimal, b: decimal)` | decimal | a * b |
| `num.divide(a: decimal, b: decimal)` | decimal | a / b |
| `num.round(number: decimal, places: integer)` | decimal | Round to decimal places |
| `num.min(a: decimal, b: decimal)` | decimal | The smaller of two |
| `num.max(a: decimal, b: decimal)` | decimal | The larger of two |
| `num.abs(number: decimal)` | decimal | Without its sign |
| `num.format(number: decimal, places: integer)` | text | As text with thousands separators: `1,234.50` |
| `is.equal(a: any, b: any)` | boolean | Whether two values are equal |
| `is.empty(value: any)` | boolean | Whether a value is missing or blank |
| `is.present(value: any)` | boolean | Whether a value is there and not blank |
| `is.greater(a: decimal, b: decimal)` | boolean | a > b |
| `is.less(a: decimal, b: decimal)` | boolean | a < b |
| `is.not(value: boolean)` | boolean | The opposite |
| `date.now()` | datetime | The current moment |
| `date.today()` | datetime | The start of today |
| `date.add_days(date: datetime, days: integer)` | datetime | A date moved by a number of days |
| `date.format(date: datetime, format: text)` | text | A date as text, in PHP's date format letters |
| `date.diff_days(from: datetime, to: datetime)` | integer | Whole days between two dates |
| `log.info(message: text)` |  | Write to the app log |
| `log.warning(message: text)` |  | Write a warning to the app log |
| `log.error(message: text)` |  | Write an error to the app log |
| `mail.send(to: text, subject: text, body: text)` |  | Send a plain-text email (needs the `mail` primitive) |
| `cache.get(key: text)` | any | Read a cached value (needs the `cache` primitive) |
| `cache.put(key: text, value: any, seconds: integer)` |  | Cache a value for a time (needs the `cache` primitive) |
| `cache.forget(key: text)` |  | Remove a cached value (needs the `cache` primitive) |
| `http.get(url: text)` | text | Fetch a URL and return its body (needs the `http` primitive) |
| `http.post(url: text, body: text)` | text | Post a body to a URL and return the reply (needs the `http` primitive) |
| `storage.put(path: text, contents: text)` |  | Write a file (needs the `storage` primitive) |
| `storage.get(path: text)` | text | Read a file (needs the `storage` primitive) |
| `storage.exists(path: text)` | boolean | Whether a file exists (needs the `storage` primitive) |
| `storage.delete(path: text)` |  | Delete a file (needs the `storage` primitive) |

A number of any kind fits where a `decimal` is asked for; an `integer` must be a whole number. `any` takes any value.

### Native functions: the `service` entry

Anything the standard functions do not cover is a native function: declared as an entry, written by hand.

```json
{
  "kind": "service",
  "name": "prune_drafts",
  "params": [
    {"name": "older_than_days", "type": "integer"}
  ],
  "returns": {"type": "integer"},
  "uses": []
}
```

- A native function's name has no dot, so it can never collide with a standard one.
- Parameter and return types: any scalar type, or a model name. `"optional": true` allows a missing value.
- `uses` lists the primitives the function needs.
- Declaring it reserves the name in PHP, Go and Rust: Highlevel writes a stub for each into `highlevel/native/`. A stub reports "not written yet" when called.
- `apply` generates a language only when every function has a real body in that language. Otherwise it lists the ones that are missing.

A PHP body is a closure:

```php
<?php

use App\Domains\Sales\Models\Order;

return function (Order $order): void {
    // …
};
```

## request, resource and controller

Three entries expose a model through an API. `highlevel add resource Order` writes all of them.

```json
{
  "kind": "request",
  "name": "StoreOrderRequest",
  "domain": "Sales",
  "api": "v1",
  "model": "Order",
  "operation": "create",
  "fields": ["number", "status", "total", "note", "customer", "owner"]
}
```

```json
{
  "kind": "resource",
  "name": "OrderResource",
  "domain": "Sales",
  "api": "v1",
  "model": "Order",
  "fields": ["id", "number", "status", "total", "note", "customer.name", "created_at"]
}
```

```json
{
  "kind": "controller",
  "name": "OrderController",
  "domain": "Sales",
  "api": "v1",
  "model": "Order",
  "operations": ["list", "show", "create", "update", "delete"],
  "resource": "OrderResource",
  "requests": {"create": "StoreOrderRequest", "update": "UpdateOrderRequest"},
  "filters": ["status", "customer"],
  "sorts": ["total", "created_at"]
}
```

- A request lists the fields a client may send for `create` or `update`. Each is checked by the model field's own rules.
- A resource lists the fields a response holds. Nothing is exposed unless it is listed. `customer.name` reaches one relation deep.
- A controller names the operations it exposes, the resource that shapes its responses, and the request behind each write operation. An API has one controller per model.
- `filters` are fields a client may filter by: `?status=paid`, `?customer=3`. A value of the wrong kind, such as `?customer=abc` or a status the enum does not have, is answered with 422. `sorts` are fields a client may sort by: `?sort=total`, `?sort=-total` for descending.
- A list of a searchable model takes `?search=`. See [Search](#search).
- Every exposed operation needs a rule in the model's policy. `check` refuses otherwise.
- An operation whose policy rule is `public` is reachable without a token, even when the API's `auth` is `token`. A token that is sent still identifies the caller.

### The OpenAPI document

`apply` writes `openapi/<version>.json` for each API version: an OpenAPI 3.1 document with every endpoint, its parameters, what it takes and what it answers, who is allowed to call it, and the glossary's text as descriptions. Resources and requests appear under their own names (`OrderResource`, `StoreOrderRequest`). A decimal is a number in a request and text in a response (`"19.90"`), so that no digit is lost. `highlevel openapi` prints the document for the entries as they are now.

### Signing in

An API whose `auth` is `token` has these endpoints, in a generated `AuthController`:

| Endpoint | Takes | Answers |
| --- | --- | --- |
| `POST /api/v1/auth/login` | `email`, `password`, and optionally `device_name` | `{"data": {"token": "…", "user": {…}}}`, or 422 when the two do not match |
| `POST /api/v1/auth/logout` | the token | 204. That token stops working; the user's other devices stay signed in |
| `GET /api/v1/auth/me` | the token | `{"data": {"id": 1, "name": "…", "email": "…"}}`, and `role` when any policy uses roles |
| `POST /api/v1/auth/register` | `name`, `email`, `password`, `password_confirmation` | 201 with the same body as `login`. Only with `"register": true` |

The token is sent as `Authorization: Bearer <token>`. `login` and `register` refuse more than 6 attempts a minute from one address. Passwords follow the app's `Password::defaults()`.

Routes are worked out from the controllers: `GET /api/v1/orders`, `GET /api/v1/orders/{id}`, `POST`, `PATCH`, `DELETE`. Lists are paginated: `?per_page=50`, at most 100. `highlevel routes` lists them.

## schedule

```json
[
  {"kind": "schedule", "when": "daily at 02:00", "job": "PruneDrafts"},
  {"kind": "schedule", "when": "weekly on monday at 9:00", "job": "WeeklyReport", "run": "async", "timezone": "Europe/London"},
  {"kind": "schedule", "when": "every 5 minutes", "job": "Heartbeat", "overlap": "allow", "servers": "all"}
]
```

A schedule always runs a job, and the job takes no parameters.

| `when` | Runs |
| --- | --- |
| `every minute`, `every 5 minutes` | each minute; every n minutes |
| `hourly`, `every hour`, `every 2 hours` | on the hour |
| `daily`, `daily at 02:00`, `every day at 02:00` | once a day |
| `weekly`, `weekly on monday at 9:00`, `every monday at 9:00` | once a week |
| `monthly`, `monthly at 06:00` | on the first of the month |
| `cron */10 * * * 1-5` | any five-field cron expression |

| Key | Default | Meaning |
| --- | --- | --- |
| `run` | the job's own mode | `sync` or `async`: where the job runs |
| `timezone` | the app's timezone | the clock the cadence uses |
| `overlap` | `skip` | `skip` or `allow`: whether a run may start while the last one is still going |
| `servers` | `one` | `one` or `all`: whether each server runs it, or only one |
| `paused` | `false` | keep the entry, do not run it |

## glossary

```json
{
  "kind": "glossary",
  "terms": {
    "Order": "A customer's purchase, from draft to shipped.",
    "Order.total": "What the customer pays, tax included.",
    "SendReceipt": "Emails the customer a receipt for a new order.",
    "SendReceipt.1": "The email itself is hand-written, in highlevel/native/send_receipt.php.",
    "prune_drafts": "Deletes draft orders older than a number of days and returns how many."
  }
}
```

The glossary says what things mean, under the same names the entries use. Wherever code is generated for a name, its term is written with it.

| Term | Names | Written as |
| --- | --- | --- |
| `Order` | any entry, by its name | the docblock of the class generated from it |
| `Order.total` | a field of a model | an `@property` line in the model's docblock |
| `SendReceipt.1` | a step of a job, by its number, counting from 1 | a comment above that step |
| `prune_drafts` | a native function | the docblock of its wrapper, and its line in `highlevel functions` |

```php
/**
 * A customer's purchase, from draft to shipped.
 *
 * @property string $total What the customer pays, tax included.
 */
class Order extends Model
```

```php
// Only worth a log line when something was removed.
if ($any_removed) {
    Log::info($message);
}
```

A term that names nothing is an error, so the glossary cannot drift from the app. `highlevel add term Order.total "What the customer pays"` adds one.

## State

Everything Highlevel knows about the app as applied is JSON in `highlevel/state/`, and belongs in version control.

- `app.json` is the app manifest: the entries with every default filled in, plus everything that follows from them. It is a set of registries, named in Laravel's words:

  `models`, `observers`, `policies`, `events`, `listeners`, `jobs`, `commands`, `notifications`, `services`, `actions`, `middleware`, `requests`, `resources`, `controllers`, `routes`, `schedules`.

  Tables and columns, observers, routes and middleware are worked out, not written by hand. `notifications` and `actions` are empty in v0.1.
- The manifest is the only thing the code generators read. `files.json` records which registry entry each generated file was written from, and the hash of its content.
- `plan` compares the entries with `app.json`. An API change that would break a client, such as a removed route or field, stops `apply` unless `--allow-breaking` is passed.
- Schema changes are worked out from the models, saved as batch records in `migrations/`, and written as Laravel migrations. Laravel's migrator runs them: `php artisan migrate`. The batch records are the source of truth for the schema; if `schema.json` disagrees with them, `plan` and `apply` stop, and `highlevel state --repair` rebuilds it.

## Factories and tests

`apply` writes a factory for every model and a feature test for every API controller, beside the code.

- **Factories** are in `database/factories/`, one per model, and the model uses it: `Order::factory()->create()`. Each made-up value passes the field's own rules: its type, `min`, `max`, `unique`, and the values of an enum. A required relation makes the record it points to.
- **Tests** are in `tests/Feature/Highlevel/`. For each endpoint they check who is let in, taken from the policy: a guest is answered 401, a user the policy does not name 403, and a user it names, or the record's owner, gets through. They check what the endpoint takes and answers: the fields of the resource, the required fields of the request, each filter, sort and search, and 404 for a record that does not exist. A token API also gets a test of signing in and out.

Run them with `php artisan test tests/Feature/Highlevel`. They start from empty databases. When the default database is in memory, as in a new Laravel app's `phpunit.xml`, the named connections are moved into memory too, so the tests never reach the databases in `.env`. Jobs are recorded and not run, and searches are answered by Scout's collection engine.

The tests are generated files. Your own tests go anywhere else under `tests/`.

## Generated files are not edited

Highlevel records a hash of every file it writes. A generated file edited by hand has **escaped**: `highlevel status` flags it, and `highlevel apply` refuses to run until the change is moved out or `--force` is passed. Put custom code in files of your own, or in a native function.

## Not in v0.1

Loops and branches in jobs, actions, notifications, custom endpoints, UI pages, the console, and the Go and Rust emitters.
