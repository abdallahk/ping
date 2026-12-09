# Highlevel entries

This file is copied into every project as `highlevel/skills/spec.md`. It is the reference for people and for coding agents.

A Highlevel project is a Laravel app with a `highlevel/` folder. The JSON files in that folder describe the app as a set of **entries**: a model, a policy, a job, a controller. `highlevel apply` turns them into ordinary Laravel code, formatted as Laravel's Pint leaves it. The entries are the source of truth: change the entries, never the generated files.

There is no language to learn. Structure is JSON. Logic is a list of **steps**, each of which does one thing: call a function, read or write records, branch, go through a list, start a job, send a notification. A large set of standard functions can be called directly, and anything the steps cannot say is a native function, declared as an entry and written by hand.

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
  ui.json                                 the app's own pages and their design tokens
  icons/Ledger.svg                        icons of the app's own, beside lucide's
  pages/Overview.json                     pages of their own, made of blocks
  schedules.json                          a list of schedule entries
  services/send_receipt.json              native function declarations
  models/Warehouse.json                   entries that belong to no domain:
  policies/, events/, listeners/,         one folder per kind
  jobs/, commands/, actions/,
  notifications/
  requests/v1/, resources/v1/,            API entries, by API version
  controllers/v1/
  domains/sales/models/Order.json         the same folders, per domain
  domains/sales/jobs/SendReceipt.json
  domains/sales/pages/Order.list.json     a model's page, when its blocks are changed
  domains/sales/forms/Order.json          how a model's records are asked for
  modules/stripe/module.json              a module added from the catalogue, with its files
  native/                                 native function bodies: <name>.php, <name>.go, <name>.rs
  skills/                                 this file
  state/                                  written by the tool; never edited by hand
```

`highlevel format` rewrites every source file the way `add` writes them, without changing what they say.

| Kind | What it is | Laravel code |
| --- | --- | --- |
| `app` | name, targets, connections, primitives, APIs | `config/highlevel.php`, the service provider |
| `model` | a table and its fields | `Models/X.php` (yours) over a generated base, a migration |
| `policy` | who may do what to a model | `Policies/XPolicy.php` (yours) over a generated base |
| `event` | a moment in a model's life | `Events/XCreated.php`, `Observers/XObserver.php` |
| `listener` | starts a job when an event happens | `Listeners/JobOnXCreated.php` |
| `job` | steps that run in the background or on a schedule | `Jobs/X.php` |
| `action` | steps with a name, called by other steps or served as an endpoint | `Actions/X.php` |
| `notification` | a message to a user or another record, by mail or kept in the app | `Notifications/X.php` |
| `command` | runs a job from the terminal | `Console/Commands/RunX.php` |
| `service` | a native function | a typed wrapper in `app/Highlevel/Native.php` |
| `request` | the checked input of a write endpoint | `Http/Requests/Api/V1/StoreXRequest.php` (yours) over a generated base |
| `resource` | the shape of a model in API responses | `Http/Resources/Api/V1/XResource.php` (yours) over a generated base |
| `controller` | the API endpoints of a model | `Http/Controllers/Api/V1/XController.php`, routes |
| `schedule` | runs a job on a cadence | an entry in the service provider |
| `glossary` | what things mean | docblocks and comments |
| `ui` | the app's own pages, and how they look | `Http/Controllers/Web/XController.php`, `routes/highlevel/web.php`, `resources/js/pages/highlevel/`, `resources/css/highlevel.css` |
| `page` | a page made of blocks: one of its own, or a model's list, create or record page | `Http/Controllers/Web/Pages/XController.php` (a model's: its web controller), routes, `resources/js/pages/highlevel/pages/x.tsx` |
| `form` | how a model's records are asked for, on every page that asks | the fields of the pages' forms and dialogs |

## app

```json
{
  "kind": "app",
  "name": "shop",
  "highlevel": "0.1",
  "targets": ["php"],
  "timezone": "UTC",
  "connections": {"default": "sqlite", "analytics": "pgsql"},
  "primitives": {"queue": "database", "scheduler": "cron", "mail": "log"},
  "apis": [
    {"version": "v1", "auth": "token"}
  ]
}
```

- `highlevel` pins the project to a minor version of Highlevel, as a string: `"0.1"`. Any Highlevel 0.1 works on it; another one reads it but does not write to it. `highlevel new` and `highlevel init` write it, the first command that writes to a project without one adds it, and only `highlevel upgrade --apply` moves it. Leave it as it is.
- `targets` lists the languages the app is generated in: `php`, `go`, `rust`. The first is the one `highlevel apply` writes when no `--lang` is given. Each language's code is written into an app of that language, made from its own starter kit (php-react, go-react, rust-react).
- `connections` are the databases, by name, each with its driver: `sqlite`, `mysql`, `mariadb`, `pgsql`, `sqlsrv`. `default` is Laravel's own default connection, set in `.env`. Any other name is a second connection that is open at the same time. Its settings are generated into `config/highlevel.php` and read from `DB_<NAME>_*` variables in `.env`. No secret is written to a file.
- `primitives` are the infrastructure services the app uses, each with a provider name: `queue`, `scheduler`, `cache`, `storage`, `mail`, `auth`, `realtime`, `http`, `search`. A job that runs async needs `queue`. A schedule needs `scheduler`. A standard function such as `mail.send` needs its primitive. A searchable model needs `search`, whose provider is the engine: `database`, `collection` or `meilisearch`.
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
| `richtext` | formatted text, kept as HTML and cleaned when it is written |
| `boolean` | `true` or `false` |
| `date`, `datetime` | a day; a moment |
| `email` | a checked email address, taken alike in every language: a name of letters, digits and `!#$%&'*+/=?^_`{\|}~-` in parts joined by single dots, `@`, and a host of labels of letters, digits and hyphens (`ada@localhost` is one). A name in quotes, a comment or an address in brackets is not |
| `enum` | one of `values` |
| `tags` | a list of words; only `values`, when it lists some |
| `keyvalue` | names, each with a text: `{"color": "Oak", "size": "Large"}` |
| `file` | an uploaded file; only the extensions in `accept`, when it lists some |
| `image` | an uploaded picture: `jpg`, `jpeg`, `png`, `gif`, `webp` or `avif` unless `accept` narrows it |
| `belongs_to` | one record of `model` |
| `has_many` | many records of `model`; that model must point back with a `belongs_to` |

| Key | Meaning |
| --- | --- |
| `optional` | the field may be empty |
| `unique` | no two records share a value; not for the last five types above |
| `min`, `max` | bound a number's value or a text's length; count a field's tags; `max` is a file's size in kilobytes (10240 when left out), and a file has no `min` |
| `values` | the words an `enum` is one of, or the tags a `tags` field may hold |
| `accept` | the extensions a `file` or `image` takes, without a dot: `["pdf", "docx"]`. They are the kinds a file is told to be by what it holds, so any text is `txt` and a TIFF is `tif` |
| `default` | the value a new record starts with: a list for `tags`, an object for `keyvalue`; a file has none |

### Formatted text, tags, pairs and files

```json
{"kind": "model", "name": "Product", "fields": [
  {"name": "name", "type": "text"},
  {"name": "body", "type": "richtext", "optional": true},
  {"name": "labels", "type": "tags", "values": ["new", "sale", "gift"], "max": 3},
  {"name": "specs", "type": "keyvalue", "optional": true},
  {"name": "manual", "type": "file", "optional": true, "accept": ["pdf"]},
  {"name": "photo", "type": "image", "optional": true, "max": 2048}
]}
```

- **Formatted text** keeps paragraphs, two sizes of heading, bold, italic, underline, strikethrough, lists, quotes, code and links. Anything else is taken out as it is written, whoever writes it: scripts and styles with what they hold, other tags with their content left in place, and every attribute but a link's address. A link goes only to the web, to mail, or to a page of the app, and opens with `rel="noopener noreferrer nofollow"`. So it is shown as it is wherever it is read. A search reads its words; a download gives its plain text.
- **Tags** are sent as a list, `["new", "sale"]`. Each is at most 50 characters and listed once. A table filters by them, matching any of those asked for, and counts each.
- **Pairs** are sent as an object; each value is a text of up to 255 characters, or nothing.
- **Files and images** need `storage` among the app's primitives; they are kept on Laravel's default disk, at `{table}/{field}/{a random folder}/{name}.{extension}`: the name it was sent with as an address writes it (`Résumé Final (2).PDF` is kept as `resume-final-2.pdf`), at most 80 letters, and the extension of what it holds. A file is told by what it holds, not by its name: a picture sent as `photo.pdf` is a png, and `accept: ["pdf"]` refuses it. `jpg` and `jpeg` are one kind; a text of any kind (`.md`, `.css`, `.yml`) is a `txt`; a script has no kind, so no field takes one, and one named as PHP is refused by its name too. `check` refuses an `accept` that no file is ever told to be, such as `md` (accept `txt`), `tiff` (accept `tif`) or `py`. Each rule of a file is checked, so a file can be told it is of the wrong kind and too large at once. A request that sends one is `multipart/form-data`; one that changes a record posts and sends `_method=PATCH`. An empty value takes the file away, and a file that is replaced or taken away is deleted, as is a deleted record's. What a record gives back is `{"name": "manual.pdf", "url": "…"}`: the link is signed and lasts an hour, served by the app on a local disk and by the disk itself on S3, with the type of what the file holds. Pictures and PDFs are shown in the browser; anything else is downloaded, and the browser is told not to guess the kind (`nosniff`). A dry run is sent a file as its name, or as `{"name", "size"}` in kilobytes, and tells its kind from the name.
- Tags and pairs with no value read as `[]` and `{}`. Tags or pairs that start with a `default` may be emptied.

### Renames and changes

`"was"` on a model or a field is the name it had before. `highlevel rename` writes it.

```json
{"kind": "model", "name": "Purchase", "was": "Order", "fields": [{"name": "reference", "was": "number", "type": "text"}]}
```

At the next `apply`, a table or column that still has the old name is renamed, with its rows, indexes and foreign keys. Without `"was"` the same edit would drop one column and add another. Once applied, `"was"` asks for nothing and can stay or go.

`"values_was"` on an enum field holds the values renamed since the last `apply`, each new value with the one its rows still hold. `highlevel rename value` writes it.

```json
{"name": "status", "type": "enum", "values": ["draft", "settled", "shipped"], "values_was": {"settled": "paid"}, "default": "draft"}
```

At the next `apply`, a data migration gives the rows that hold the old value the new one (`DB::table('orders')->where('status', 'paid')->update(['status' => 'settled'])` in PHP, whose `down` gives them the old value back, and the same in Go and Rust). It is asked for only while the field was last applied with the old value and not the new; once applied, `"values_was"` asks for nothing and can stay or go. A field renamed in the same edit is renamed first.

A field whose type, optionality, default or uniqueness changes is changed in place. A narrower type needs `--allow-destructive`. A field that becomes required needs a default, which rows with no value are given. A field that clients may filter or sort by gets an index.

`"connection": "analytics"` on the model puts it on a named database connection. A relation between models on different connections keeps the id and an index, with no foreign key, because a database cannot enforce a key across connections.

### Search

`"searchable"` lists the text fields a search looks in: `text`, `longtext`, `richtext`, `email` or `enum` fields.

```json
{"kind": "model", "name": "Order", "fields": […], "searchable": ["number", "note"]}
```

The model gets Laravel Scout's `Searchable` trait, and every list of it in the API takes `?search=`. A search takes the list's filters, sorts and pages: `GET /api/v1/orders?search=gift&status=paid&sort=-total`. Without a sort, the best match comes first (the newest first, with the collection engine); with one, a tie is broken by id, as in a list that is not searched. A link to another page keeps the search, the filters and the sort. A searched model's list is not filtered by tags or by a day, which a search engine cannot filter by: `check` refuses either.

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

Operations: `list`, `show`, `create`, `update`, `delete`, and the name of each of the model's own [endpoints](#endpoints-of-your-own) (`pay`). Each lists who is allowed; any one of them is enough.

| Who | Allows |
| --- | --- |
| `public` | anyone, signed in or not |
| `authenticated` | any signed-in user |
| `role:admin` | users whose `role` is `admin` |
| `owner:field` | the user that `belongs_to` field points to; not valid for `list` or `create` |

An operation that is not listed is denied to everyone. A model has at most one policy. `owner:field` is not valid for an endpoint on the collection either: there is no record to own.

## event and listener

```json
{"kind": "event", "name": "OrderCreated", "domain": "Sales", "model": "Order", "on": "created"}
```

```json
{"kind": "listener", "name": "SendReceiptOnOrderCreated", "domain": "Sales", "event": "OrderCreated", "job": "SendReceipt"}
```

An event is announced when a record of the model is `created`, `updated` or `deleted`. The model's observer is worked out from its events; it is not an entry. A write inside an action's transaction is announced once the writes are kept, after the action's last step, and not at all if they are undone, so a listener never starts work for a record that never was. A searched record goes to its search engine on the same terms.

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

The steps are described under [Steps](#steps). A job gives nothing back, so it cannot `return`; `stop` ends it early and `fail` fails it, which the queue then retries as `retries` says.

A job with no parameters can be run by hand through a command entry.

## command

```json
{"kind": "command", "name": "RunPruneDrafts", "domain": "Sales", "signature": "job:prune-drafts", "job": "PruneDrafts"}
```

`php artisan job:prune-drafts` runs the job in place (`go run . job:prune-drafts` in Go); `--queue` hands it to the queue workers instead. The job must take no parameters. `highlevel add job` writes the command entry with the job when the job has none.

## action

```json
{
  "kind": "action",
  "name": "PayOrder",
  "domain": "Sales",
  "params": [{"name": "order", "type": "Order"}],
  "returns": {"type": "Order"},
  "steps": [
    {"fail": {"text": "Order {order.number} is not a draft."}, "status": 409,
     "when": {"call": "is.not", "args": [{"call": "is.equal", "args": ["$order.status", "draft"]}]}},
    {"count": "OrderItem", "where": {"order": "$order"}, "as": "lines"},
    {"fail": "An order with nothing on it cannot be paid.", "when": {"call": "is.equal", "args": ["$lines", 0]}},
    {"update": "$order", "set": {"status": "paid"}},
    {"notify": "$order.customer", "with": "OrderPaid", "args": ["$order"]},
    {"dispatch": "SendReceipt", "args": ["$order"]},
    {"return": "$order"}
  ]
}
```

An action is a piece of work with a name. A step calls it like a function (`{"call": "PayOrder", "args": ["$order"]}`), and a controller can serve it as an [endpoint of its own](#endpoints-of-your-own). Its name says what it does, `PayOrder` and not `Order`: an action named as one of the models is refused, since the PHP app brings both into the same files by their names.

| Key | Meaning |
| --- | --- |
| `params` | what it is given, as for a job. `"list": true` makes a parameter a list. |
| `returns` | what it gives back: `{"type": "Order"}`, with `"list": true` for a list and `"optional": true` when it may be nothing. Left out, it gives nothing back. |
| `transaction` | `false` to run its writes one by one. By default everything an action writes is one database transaction: when a step fails, nothing is kept. |
| `steps` | what it does, in order |

- An action that returns something must end every path with `return`; `check` says which path does not.
- Inside the transaction, a job a step starts and a notification it sends wait for the commit. Nothing is said about what is then undone.
- An action cannot call itself, directly or through another action.

In Go, an action is a function of the package `logic`, with the context first: `logic.PayOrder(ctx, order) (*models.Order, error)`. A `fail` step gives back an error an endpoint answers with its status and message, and a transaction is the kit's `highlevel.Transaction`, which answers as `DB::transaction` does when work that waits for the commit fails: the writes stay kept and that work's error is the action's, where `db.Transaction` only reports it. Jobs (`logic.SendReceiptJob`), notifications (`logic.OrderShippedNotification`), events (`logic.OrderCreatedEvent`), observers, listeners, commands and the schedule are in the same package, as they call, start and send one another.

## notification

```json
{
  "kind": "notification",
  "name": "OrderShipped",
  "domain": "Sales",
  "params": [{"name": "order", "type": "Order"}],
  "via": ["mail", "database"],
  "subject": "Order {order.number} has shipped",
  "lines": ["Hello {recipient.name},", "Order {order.number} is on its way."],
  "action": {"text": "See the order", "url": "https://shop.test/orders/{order.id}"},
  "data": {"order_id": "$order.id", "number": "$order.number"},
  "notice": {"tone": "success"},
  "queued": true
}
```

A notification is a message the app sends when a `notify` step says so.

| Key | Meaning |
| --- | --- |
| `to` | the model it is sent to. `User` by default. Any model with a field of type `email` can be mailed. |
| `params` | what it is given, as for a job |
| `via` | `["mail"]` (the default), `["database"]`, or both. `mail` needs the app's `mail` primitive. |
| `subject`, `lines` | the mail: its subject and its paragraphs. `{order.number}` puts a value in; `{recipient.name}` reads from whoever it is sent to. A real brace is written twice: `{{`. |
| `action` | a button under the lines: its `text` and the `url` it leads to |
| `data` | what is kept with a notification stored in the app, by name: single values, such as `$order.id` |
| `notice` | what the bell in the app's header shows of one stored in the app: its `title`, `body`, `url` and `tone` (`info`, `success`, `warning`, `danger`), each a text like the lines. Every key is optional; see below. |
| `queued` | `true` sends it from a queue worker, after the caller's transaction commits |

A notification kept in the app is a row of Laravel's `notifications` table, which `apply` creates when a notification asks for it, and the model it is sent to is `Notifiable`: `$user->notifications`. It is kept with its `data` and, under the name `notice`, what the bell shows of it. What `notice` leaves out comes from the mail: the title is the `subject` (else the notification's name in words: `Order shipped`), the body is the `lines` without a greeting such as `Hello {recipient.name},`, and the link is the `action`'s, else the page of the first record the notification is given, when the app has pages and that record has one.

When the app has pages and keeps notifications for its users, the header has a bell. It counts what is unread and lists the signed-in user's notifications, newest first, twenty at a time: all or only the unread, each read or unread again, dismissed, or all marked read at once. Choosing one marks it read and opens its link. While a page is in view the bell looks for new ones every half minute and on coming back to the tab, and what arrived shows as a toast with an Open button: up to three, else one that counts them. A user reaches only their own notifications. `check` refuses a notice on a notification not kept in the app, a tone the app does not have, a `data` key called `notice`, and a model whose table would be `notifications`.

## Steps

A job and an action are a list of steps. Each step is a JSON object that does one thing, named by its **verb**:

| Step | Does |
| --- | --- |
| `{"call": "str.upper", "args": ["$name"], "as": "shout"}` | calls a function: a standard one, a native one or an action. `as` names what it returns. |
| `{"if": <condition>, "then": [steps], "else": [steps]}` | runs one list of steps or the other. `else` is optional. |
| `{"each": "$orders", "as": "order", "do": [steps]}` | runs the steps once for every item of a list |
| `{"find": "Order", "id": "$id", "as": "order"}` | reads one record by its id. No such record ends the steps with "not found" (404 from an endpoint). |
| `{"first": "Order", "where": {…}, "sort": "-created_at", "as": "latest"}` | reads the first record that matches, or nothing |
| `{"query": "Order", "where": {…}, "sort": ["status", "-total"], "limit": 100, "as": "orders"}` | reads every record that matches, as a list. Records the sort leaves tied, or all of them without a sort, come in the order of their ids, in every language and the dry run, as `first` reads them. |
| `{"count": "Order", "where": {…}, "as": "open"}` | counts the records that match |
| `{"sum": "Order.total", "where": {…}, "as": "revenue"}` | one number from a field of the matches. Also `avg`, `min`, `max`. Of a decimal or money field it is text at the field's places (`"1347.50"`), and an average is a decimal (`"449.1667"`), on every database and in every language. |
| `{"create": "OrderItem", "set": {"order": "$order", "quantity": 1}, "as": "item"}` | stores a new record. Every field without a default must be set. |
| `{"update": "$order", "set": {"status": "paid"}}` | changes a record |
| `{"delete": "$order"}` | deletes a record |
| `{"dispatch": "SendReceipt", "args": ["$order"], "delay": 60}` | starts a job. `delay` is in seconds; `"run": "sync"` or `"async"` overrides the job's own mode. |
| `{"notify": "$order.customer", "with": "OrderPaid", "args": ["$order"]}` | sends a notification to a record, or to each record of a list. Nobody there, nothing sent. |
| `{"return": "$order"}` | ends the steps and gives a value back. Actions only. |
| `{"stop": true}` | ends the steps quietly. What was written is kept. |
| `{"fail": "The order is closed.", "status": 409}` | ends the steps with an error. An action's writes are undone. `status` is the HTTP status an endpoint answers with, 422 unless given. |

Every step except `if` also takes `"when": <condition>`: the step runs only when it holds. A condition is a true-or-false value: a reference to one (`"$any_removed"`) or a call that gives one (`{"call": "is.greater", "args": ["$total", 100]}`).

### Values

Wherever a value goes (an argument, a `set`, a `where`, an `id`, what is returned), it is one of four things:

- A string that starts with `$` is a **reference** to a parameter or to an earlier step's `as`: `"$order"`, `"$removed"`. It can reach into a record: `"$order.number"`, `"$order.customer.email"`. A relation that is not set reads as nothing instead of failing.
- `{"call": "num.add", "args": ["$order.total", 5]}` is **what a call returns**, so that a small computation does not need a step and a name of its own. Calls nest.
- `{"text": "Order {order.number} is paid"}` is a **text** with values put in. A real brace is written twice: `{{`.
- An object or a list is put together from values of any of these kinds, in the order it is written: `{"amount": "$order.total", "currency": "usd", "lines": ["$order.number", 1]}`. An object whose only key is `text`, `call` or `object` is read as one of those; to send such an object as it is, wrap it: `{"object": {"text": "Hello from the shop"}}`.
- Anything else is the value itself: `30`, `true`, `null`, `"draft"`. A text that really starts with a dollar sign is written with two: `"$$9.99"`.

A name given with `as` inside `then`, `else` or `do` is known only inside that block.

### Matching records

`where` is an object of fields and what each must be. Every line must hold.

```json
{"where": {"status": "paid", "total": {"gte": 100}, "customer": "$customer", "note": null}}
```

A bare value means "is". Otherwise the test is named: `is`, `not`, `gt`, `gte`, `lt`, `lte`, `in` (a list of values), `contains`, `starts_with`, `ends_with`. A relation is matched by a record or an id; `null` matches a field that is empty. `id`, `created_at` and `updated_at` can be matched and sorted by like any field.

`sort` is a field, or a list of them; a leading `-` sorts from high to low.

### What `check` holds steps to

`check` knows every function's parameters and what it returns, every model's fields and what every earlier step left behind. It rejects, among others: a call with too few or too many arguments, or one of the wrong type; a reference to something that does not exist or is not known yet; a field the model does not have, an enum value it does not have, a required field left out of a `create`; `each` over something that is not a list, `update` of a list; a `when` or an `if` that is not true-or-false; a notification sent to the wrong kind of record; a step after the steps have ended; an action whose steps can end without the `return` it promises.

Optional parameters at the end of a job, an action, a notification or a native function may be left out of `args`.

There is no `while` and no recursion: steps always end. What needs either belongs in a native function.

## Functions

`highlevel functions` lists everything a `call` step can call: the standard functions, the app's native functions and its actions. `highlevel functions str.` lists the ones whose name starts with `str.`.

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
| `str.split(text: text, separator: text)` | list of text | The parts of a text between each separator: `a,b` by `,` to `a` and `b` |
| `str.pad_left(text: text, length: integer, pad: text)` | text | Made a length by adding the pad in front: `7` to `007` |
| `str.base64_encode(text: text)` | text | As base64 |
| `str.base64_decode(text: text)` | text | Base64 read back to its text; empty when it is not base64 |
| `str.url_encode(text: text)` | text | Made safe to put in a URL: a space as `%20` |
| `num.add(a: decimal, b: decimal)` | decimal | a + b |
| `num.subtract(a: decimal, b: decimal)` | decimal | a - b |
| `num.multiply(a: decimal, b: decimal)` | decimal | a * b |
| `num.divide(a: decimal, b: decimal)` | decimal | a / b |
| `num.round(number: decimal, places: integer)` | decimal | Round to decimal places |
| `num.min(a: decimal, b: decimal)` | decimal | The smaller of two |
| `num.max(a: decimal, b: decimal)` | decimal | The larger of two |
| `num.abs(number: decimal)` | decimal | Without its sign |
| `num.floor(number: decimal)` | integer | The whole number at or below |
| `num.ceil(number: decimal)` | integer | The whole number at or above |
| `num.format(number: decimal, places: integer)` | text | As text with thousands separators: `1,234.50` |
| `is.equal(a: any, b: any)` | boolean | Whether two values are equal |
| `is.empty(value: any)` | boolean | Whether a value is missing or blank |
| `is.present(value: any)` | boolean | Whether a value is there and not blank |
| `is.greater(a: decimal, b: decimal)` | boolean | a > b |
| `is.less(a: decimal, b: decimal)` | boolean | a < b |
| `is.at_least(a: decimal, b: decimal)` | boolean | a >= b |
| `is.at_most(a: decimal, b: decimal)` | boolean | a <= b |
| `is.not(value: boolean)` | boolean | The opposite |
| `is.both(a: boolean, b: boolean)` | boolean | Whether both are true |
| `is.either(a: boolean, b: boolean)` | boolean | Whether at least one is true |
| `list.count(list: list)` | integer | How many there are in a list |
| `list.is_empty(list: list)` | boolean | Whether a list has nothing in it |
| `list.first(list: list)` | any, or nothing | The first item of a list; nothing when it is empty |
| `list.last(list: list)` | any, or nothing | The last item of a list; nothing when it is empty |
| `list.contains(list: list, value: any)` | boolean | Whether a list has the value in it |
| `list.join(list: list, separator: text)` | text | The items as one text, the separator between each |
| `list.pluck(list: list, field: text)` | list | One field of each item: the `id` of every object |
| `list.sum(list: list)` | decimal | The numbers of a list added up |
| `auth.user()` | User, or nothing | The signed-in user, when the work is done for a request |
| `date.now()` | datetime | The current moment |
| `date.today()` | datetime | The start of today |
| `date.add_days(date: datetime, days: integer)` | datetime | A date moved by a number of days |
| `date.format(date: datetime, format: text)` | text | A date as text, in PHP's date format letters |
| `date.add_hours(date: datetime, hours: integer)` | datetime | A date moved by a number of hours |
| `date.add_months(date: datetime, months: integer)` | datetime | A date moved by a number of months; 31 January and a month is 3 March, as Carbon counts |
| `date.start_of_month(date: datetime)` | datetime | Midnight on the first of the date's month |
| `date.is_past(date: datetime)` | boolean | Whether the date is before now |
| `date.timestamp(date: datetime)` | integer | Seconds since 1 January 1970, as Unix counts them |
| `date.diff_days(from: datetime, to: datetime)` | integer | Whole days between two dates |
| `json.encode(value: any)` | text | A value as JSON text |
| `json.decode(text: text)` | any | JSON text read back to a value; nothing when it is not JSON |
| `json.get(value: any, path: text)` | any | What is at a dot path inside a value: `data.0.id` |
| `hash.sha256(text: text)` | text | The SHA-256 hash, as 64 hex digits |
| `hash.hmac_sha256(text: text, key: text)` | text | The HMAC of a text with SHA-256 and a key, as hex digits, as webhooks are signed |
| `secret.get(name: text)` | text | A secret the app is given in `.env`, by its name: `STRIPE_SECRET` |
| `log.info(message: text)` |  | Write to the app log |
| `log.warning(message: text)` |  | Write a warning to the app log |
| `log.error(message: text)` |  | Write an error to the app log |
| `mail.send(to: text, subject: text, body: text)` |  | Send a plain-text email (needs the `mail` primitive) |
| `cache.get(key: text)` | any | Read a cached value (needs the `cache` primitive) |
| `cache.put(key: text, value: any, seconds: integer)` |  | Cache a value for a time (needs the `cache` primitive) |
| `cache.forget(key: text)` |  | Remove a cached value (needs the `cache` primitive) |
| `http.get(url: text)` | text | Fetch a URL and return its body (needs the `http` primitive) |
| `http.post(url: text, body: text)` | text | Post a body to a URL and return the reply (needs the `http` primitive) |
| `http.send(method: text, url: text, headers: any, body: any)` | any | Send a request; its reply's `status`, `ok`, `body` and `json` (needs the `http` primitive) |
| `storage.put(path: text, contents: text)` |  | Write a file (needs the `storage` primitive) |
| `storage.get(path: text)` | text | Read a file (needs the `storage` primitive) |
| `storage.exists(path: text)` | boolean | Whether a file exists (needs the `storage` primitive) |
| `storage.delete(path: text)` |  | Delete a file (needs the `storage` primitive) |

A number of any kind fits where a `decimal` is asked for; an `integer` must be a whole number. `num.add`, `num.subtract`, `num.multiply`, `num.min`, `num.max` and `num.abs` give a whole number back when everything they are given is whole, so `{"call": "num.add", "args": ["$post.likes", 1]}` can be stored in an integer field. `any` takes any value.

**Objects and JSON.** `json.decode`, `json.get`, `cache.get` and `http.send` give back `any`: a value whose shape `check` cannot know. A reference reads into it by name, `"$reply.json.id"`, and reads nothing where there is nothing. `json.get` takes a dot path, and a number in it is a place in a list: `{"call": "json.get", "args": ["$reply.json", "data.0.id"]}`. An object or a list put together in a step may hold texts, numbers, booleans, dates and lists, but not a record: put in the field it is about, `"$order.id"`. `json.encode` writes a date as `2026-03-14T09:00:00.000000Z`, as Laravel does, and a money field as its text, `"19.50"`.

**Calling other services.** `http.send` sends a request and gives back its reply as an object: `status` (a number), `ok` (true for a 2xx status), `body` (the text) and `json` (the body read as JSON, or nothing). `headers` is an object of header names and values, or `null`. `body` is sent as JSON when it is an object or a list; as a form when the headers say `Content-Type: application/x-www-form-urlencoded`, as Stripe asks; and as it is when it is a text. A reply that is not a 2xx status is not an error: look at `ok` or `status`.

```json
{
  "call": "http.send",
  "args": [
    "POST", "https://api.example.com/v1/charges",
    {"Authorization": {"text": "Bearer {key}"}},
    {"amount": "$order.total", "reference": "$order.number"}
  ],
  "as": "reply"
}
```

**Secrets.** `secret.get` reads a secret by its name, which is written as it is (`"STRIPE_SECRET"`, in capitals) and not worked out in a step. The app reads it from its `.env`; `apply` lists in `.env.example` every name the steps read, and `doctor` says which ones `.env` leaves empty. A dry run, the PHP tests made from the action tests and `conform` stand `<STRIPE_SECRET>` in for it.

A dry run, the PHP tests and `conform` send no request: `http.send` answers with `{"status": 200, "ok": true, "body": "", "json": null}`, or with the reply a test gives it in `pretend`: `{"http.send": {"status": 402, "json": {"error": {"message": "Your card was declined."}}}}`. `ok`, `body` and `json` follow from what is given. A list of replies answers the requests in turn. A test says what was sent with `expect.sends`, and stands in for a secret with `{"secret.get": {"STRIPE_SECRET": "sk_test_1"}}`; see [tests](run.md#fn-test). Under `conform`, the app's own host gives every request it sends that same empty `200`, in each language.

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

A Go body is a function of package `native` in the app's own module (`app/highlevel/native`), taken with the context of the request or job it runs in, which carries its database, its clock and the user, and giving back an error:

```go
package native

import (
	"context"

	"app/models"
)

func SendReceipt(ctx context.Context, order *models.Order) error {
	// …
	return nil
}
```

Its values are those the models hold: `int64`, `bool` and `string`, a pointer to one when it is optional; `highlevel.Decimal`, `highlevel.Money`, `highlevel.Day` and `highlevel.Moment`, which hold nothing of their own; a record as `*models.Order`, and a list as a slice, `[]models.Order`. A parameter is named in Go's way, `older_than_days` as `olderThanDays`. A Go stub compiles, so `go build ./...` works before a body is written; it gives back `highlevel.NotWritten("send_receipt")`, which fails whatever calls it.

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

### Endpoints of your own

Beyond the five operations, a controller can serve actions:

```json
"endpoints": [
  {"name": "pay", "action": "PayOrder"},
  {"name": "revenue", "method": "get", "on": "collection", "action": "Revenue"}
]
```

| Key | Meaning |
| --- | --- |
| `name` | lowercase with underscores. `pay` is served at `POST /api/v1/orders/{id}/pay`, `mark_shipped` at `/mark-shipped`. |
| `action` | the action it runs |
| `on` | `record` (the default): the URL names one record, which the action is given as its first parameter. `collection`: the URL is `/api/v1/orders/revenue`, and the action is given no record. |
| `method` | `post` (the default), `get`, `put`, `patch` or `delete` |

- Who may call it is the policy rule of the same name: `"pay": ["owner:owner", "role:admin"]`. `check` refuses an endpoint without one.
- The action's other parameters are the endpoint's input, checked by their types before the action runs: in the body, or in the query string for `get` and `delete`. A parameter that is a record is sent as its id.
- What the action returns is the answer: a record through the model's resource, a list of them, a single value as `{"data": 1200.5}`, or 204 when it returns nothing.
- A `fail` step answers with its `status` and `{"message": "…"}`.
- The OpenAPI document and the generated tests cover them like any other endpoint.

`highlevel add endpoint Order pay PayOrder --allow owner:owner,role:admin` adds the endpoint and its rule.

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

The token is sent as `Authorization: Bearer <token>`. `login` and `register` refuse more than 6 attempts a minute from one address. Passwords follow the app's `Password::defaults()`. `register` sends no email in any language: the starter kit's PHP user asks to confirm its address, and Laravel's `Registered` event would email the link at once, which Go's and Rust's kits have no way to send. The event is not fired, and the kit's pages ask for the address at the first sign-in instead.

Routes are worked out from the controllers: `GET /api/v1/orders`, `GET /api/v1/orders/{id}`, `POST`, `PATCH`, `DELETE`. Lists are paginated: `?per_page=50`, at most 100. `highlevel routes` lists them.

## schedule

```json
[
  {"kind": "schedule", "when": "daily at 02:00", "job": "PruneDrafts"},
  {"kind": "schedule", "when": "weekly on monday at 9:00", "job": "WeeklyReport", "run": "async", "timezone": "Europe/London"},
  {"kind": "schedule", "when": "every 5 minutes", "job": "Heartbeat", "overlap": "allow", "servers": "all"}
]
```

A schedule always runs a job, and the job takes no parameters. The schedules due in the same minute run one after another, in the order they are written, in every language.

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
| `SendReceipt.1` | a step of a job or an action, by its number, counting from 1 | a comment above that step |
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

  Tables and columns, observers, routes and middleware are worked out, not written by hand.
- The manifest is the only thing the code generators read. `files.json` records which registry entry each generated file was written from, and the hash of its content.
- `plan` compares the entries with `app.json`. An API change that would break a client, such as a removed route or field, stops `apply` unless `--allow-breaking` is passed.
- Schema changes are worked out from the models, saved as batch records in `migrations/`, and written as Laravel migrations. Laravel's migrator runs them: `php artisan migrate`. The batch records are the source of truth for the schema; if `schema.json` disagrees with them, `plan` and `apply` stop, and `highlevel state --repair` rebuilds it.

## Factories and tests

`apply` writes a factory for every model and a feature test for every API controller, beside the code.

- **Factories** are in `database/factories/`, one per model, and the model uses it: `Order::factory()->create()`. Each made-up value passes the field's own rules: its type, `min`, `max`, `unique`, and the values of an enum. A required relation makes the record it points to.
- **Tests** are in `tests/Feature/Highlevel/`. For each endpoint (in `Api/`) they check who is let in, taken from the policy: a guest is answered 401, a user the policy does not name 403, and a user it names, or the record's owner, gets through. They check what the endpoint takes and answers: the fields of the resource, the required fields of the request, each filter, sort and search, and 404 for a record that does not exist. A token API also gets a test of signing in and out.
- **Tests of actions** are in `tests/Feature/Highlevel/Actions/`: every test written on an action (see `highlevel fn test`), played against the generated code. Each starts from the records its dry run starts from: the sample records, which the base class `DryRunTestCase` holds, with the test's own in their place, at the test's moment (2026-01-15 09:00 when it names none). It signs in as the same user, stands in for (mocks) the same functions in the same way, calls the action, and holds (asserts) what it gives back, the message and status it refuses with, the records afterwards, and the notifications and jobs, to what the test expects.
- **Tests of pages** are in `tests/Feature/Highlevel/Pages/`, one for every page, held to (asserted against) its dry run (see `highlevel page data`). They start from more records than the tests of actions, eight of every model made over the past year (sixteen of one that belongs to another), which the base class `PageTestCase` holds, at the same moment. A guest is answered 401 by the page and each of its blocks; each user opens it, or is refused it and its blocks, as the page's `allow` says; and for each user it opens for, the record it shows and what each block reads are what the dry run shows and reads, a block the user may not see reading nothing. Each table is read each way it can be (each sort both ways, a search, each filter, view and grouping, a second page), and holds the records the dry run holds, in its order, with their count, the filters' counts and the groups' sums. Pages are asked for as Inertia asks for them once the app is loaded, so they need `inertiajs/inertia-laravel`, which the kit has.

Run them with `php artisan test tests/Feature/Highlevel`. They start from empty databases:

- When the default database is in memory, as in a new Laravel app's `phpunit.xml`, the named connections are moved into memory too, so the tests never reach the databases in `.env`. The app's service provider does this for every test, the starter kit's own among them.
- When it is not, each named connection's database is emptied before the first test, but never the one `.env` gives it. A named connection that `phpunit.xml` does not give a database of its own still reaches that one, so the tests stop before anything is emptied, and say what to add to `phpunit.xml`: `<env name="DB_ANALYTICS_DATABASE" value=":memory:"/>`, or the name of a database made for the tests. The default connection's database is Laravel's own `RefreshDatabase`'s to empty, wherever `phpunit.xml` points it: the one in `.env` when `phpunit.xml` names none.

In the tests of endpoints jobs are recorded and not run; in the tests of actions they run, as the dry run runs them. Searches are answered by Scout's collection engine.

The tests are generated files. Your own tests go anywhere else under `tests/`.

## Your own code beside the generated code

Highlevel records a hash of every file it writes. A generated file edited by hand has **escaped**: `highlevel status` flags it, and `highlevel apply` refuses to run until the change is moved out or `--force` is passed. Code of your own has places of its own, none of which Highlevel writes over.

**Your class over a generated one.** A model, a policy, a request and a resource are two classes each. The generated one is abstract and lives under `app/Highlevel/Generated/`, in the same layout as the rest of `app/`; every apply writes it again. Yours is at the usual path and extends it. Highlevel writes it once, nearly empty, and never again:

```php
namespace App\Domains\Sales\Models;

use App\Highlevel\Generated\Domains\Sales\Models\Order as Generated;

class Order extends Generated
{
    public function scopeRecent($query)
    {
        return $query->latest();
    }
}
```

Everything else names yours: controllers, factories, tests, the policy registered with `Gate::policy`, a relation on another model. A method of yours overrides the generated one of the same name; a resource of yours can change `toArray()` and call `parent::toArray($request)`. Your class is never escaped, whatever is in it.

It follows its entry. A model renamed takes your class along, changed as you changed it, with its name and the class it extends renamed; one you never changed is written again under the new name. An entry removed takes an unchanged class with it; a changed one stops `apply` until you delete it or eject it. An app generated before this split moves on its next apply: each class at the usual path becomes yours, unless it was edited by hand, which stops `apply` like any escaped file.

**Your component on a page.** A `custom` block names a React component of your own. Highlevel writes `resources/js/components/custom/<Name>.tsx` once, typed by the props the blocks give it, and the page imports it and draws it with them. It reads the page's record and range with `usePageState()` from `@/components/highlevel/data`.

**Your routes.** The generated routes are in `routes/highlevel/`, loaded by `HighlevelServiceProvider`; yours stay in `routes/web.php`, `routes/api.php` or files of your own. Every generated route is named under `highlevel.`: `highlevel.orders.index` for a page, `highlevel.api.v1.orders.index` for an endpoint. Laravel keeps one route for a method and an address, the one registered last, so a route of yours on the address of a generated one hides one of the two. After each apply, when the folder is a Laravel app with its packages installed and PHP can run, Highlevel boots the app, notes every route another one replaced, and warns of each such pair: which file yours is in, and which of the two Laravel keeps.

**Logic.** Steps call native functions, whose bodies in `highlevel/native/` are yours; an endpoint can run an action of its own.

**Ejecting.** For what none of that covers, `highlevel eject <file>` takes one generated file out of Highlevel's hands, and `highlevel eject models/Order` every file written from an entry. An ejected file loses its header, is never written again, and is not escaped; when what Highlevel would write for it changes, `highlevel plan` says so once. Migrations have run against a database already, and cannot be ejected. `highlevel eject --all --yes` leaves Highlevel: no file says it is generated any more, and `highlevel/state` goes. The code stays as it was and keeps working; `highlevel/native` stays, since the code loads it.

## ui

```json
{
  "kind": "ui",
  "kit": "react",
  "api": "v1",
  "prefix": "admin",
  "nav": { "layout": "header" },
  "appearance": { "default": "light", "toggle": false },
  "brand": { "name": "Northwind", "icon": "ShoppingBag" },
  "tokens": {
    "theme": { "font-sans": "Inter, sans-serif" },
    "light": { "primary": "oklch(0.546 0.245 262.881)", "radius": "0.5rem" },
    "dark": { "primary": "oklch(0.707 0.165 254.624)" }
  },
  "icons": { "Order": "Receipt", "Order.pay": "CreditCard", "Order.status=paid": "BadgeCheck", "domain:Sales": "Store", "notification:OrderPaid": "BellRing" }
}
```

One `ui` entry turns on the app's own pages, drawn on top of the shadcn Laravel starter kit (php-react). The app is made from the kit. Each model with a controller in `api` gets a list, a form to create one and a record page with its endpoints as buttons, in the kit's navigation, through that controller's requests, resource and policy. A record's page is its form, with only what the form does not ask beside it (when it was made, what is worked out), then a table of each kind of record that belongs to it, without the column that points back.

| Key | Default | Meaning |
| --- | --- | --- |
| `kit` | `react` | the kit the pages are written for. `vue` and `svelte` are planned |
| `api` | the first API | the API whose controllers, requests and resources the pages use |
| `prefix` | none | a path in front of every page, such as `admin`. Not a path the kit serves itself (`dashboard`, `settings`, `login`, `user`, `api`, …) |
| `tokens` | none | design tokens laid over the kit's, by mode: `light`, `dark`, and `theme` for those that hold in both (fonts, and names of your own, which become Tailwind classes) |
| `nav` | the kit's sidebar | how the pages are listed (below) |
| `appearance` | light, dark and system | which modes the app has (below) |
| `brand` | the kit's logo | the app's mark, its name beside it, and the browser's icon (below) |
| `icons` | from the names | what marks each slot (below) |

`nav` holds what differs from the kit's sidebar:

| Key | Default | Meaning |
| --- | --- | --- |
| `layout` | `sidebar` | `sidebar`, down the side, or `header`, across the top: the kit's own two layouts |
| `variant` | `inset` | the sidebar's look: `inset` (the page sits on the sidebar's colour), `sidebar` (edge to edge) or `floating` |
| `collapsible` | `icon` | what the sidebar's button does: `icon` (closes it to its icons), `offcanvas` (slides it away) or `none` (no button) |
| `groups` | `true` | each domain's pages under its name in the sidebar, or as a menu in the header; `false` lists every page as a link of its own |
| `bottom` | none | the links at the foot of the sidebar, smaller, in this order; in the header they come last. Each is a model (`Order`), a page of the app's own (`Overview`) or a domain with all its links (`domain:Analytics`). The rest stay at the top |

`appearance` holds what differs from the kit's light, dark and system:

| Key | Default | Meaning |
| --- | --- | --- |
| `dark` | `true` | whether the app has a dark mode. Without one every page is light, and Settings offers no other |
| `default` | `system` | the mode a first visit opens in: `system`, `light` or `dark`. `dark` needs a dark mode |
| `toggle` | `true` | a light/dark button in the top bar, beside the bell and the account menu: one press for the other mode. Without it, the modes are chosen in Settings, which keeps light, dark and system either way |

`brand` holds what differs from the kit's logo. The mark is drawn wherever the kit draws its logo: the sidebar, the header and its menu on a phone, and the sign-in pages, at the size each place gives it. It is one of:

| Key | Meaning |
| --- | --- |
| `letters` | one or two letters, without spaces (`S`, `Nw`), in the app's type |
| `icon` | an icon: lucide's, by its lucide-react name (`ShoppingBag`), or one of the app's own |
| `image` | an image in `highlevel/brand/`, kept as SVG (`mark.svg`). `highlevel ui brand --image` brings one in: an SVG as it is, a PNG, JPEG, WebP or GIF wrapped in one, at most 1 MB. An SVG may not run anything or load anything from elsewhere: no scripts, event handlers, foreign objects, or links other than to itself and to `data:image/` |
| `image_dark` | the image in dark mode, when the light one would not show on a dark sidebar |

With none of them, the kit's own mark. Beside it:

| Key | Default | Meaning |
| --- | --- | --- |
| `name` | the app's name (`APP_NAME`) | the name beside the mark; `""` for the mark alone, as for a logo that holds the name. `highlevel add ui` sets it to the name in `app.json`, in words (`Shop`), as `APP_NAME` is `Laravel` in a new app |
| `tile` | `true` | the mark on a tile of the brand colour (`sidebar-primary`), rounded as the `radius` token says, as the kit draws its own; `false` for the mark alone |
| `favicon` | `true` | the browser's icon drawn from the mark, in light and dark as the visitor's system is, in place of the kit's three icons |

`icons` gives an icon to what it marks, a slot, by the slot's key. An icon is lucide's, by its lucide-react name, or one of the app's own: `highlevel/icons/Ledger.svg` is `Ledger`, named as lucide names its icons, and never with a name lucide has. Lucide's names are those of lucide-react 0.475.0, which Highlevel carries, until lucide-react is installed: then its own.

| Key | Slot | Marks |
| --- | --- | --- |
| `Order` | a model | the model in the navigation, its pages' headers and their empty states |
| `Order.pay` | an endpoint of the model's own | its button |
| `Order.status=paid` | a value of an enum | its badge, its filter and its option in a select |
| `domain:Sales` | a domain | its heading in the navigation |
| `notification:OrderPaid` | a notification | its line under the bell |

A slot left out takes an icon from the words of its name, when a word is one Highlevel knows: a model from its last word, an endpoint from its first (`ship_paid` is a `Truck`). A model with no such word is `Table2`, a notification `Bell`. The values of an enum take theirs together or not at all: if one has none, from its name or set, the others take none from their names. The standard actions (`create`, `edit`, `delete`, `export`, `import`) take no key: each is drawn with one icon on every model. Keys that name nothing are refused; renaming a model, a field, a notification, an endpoint, a value or a domain renames its keys, and removing what a key marks takes the key out. A domain's heading is drawn when the navigation is grouped by domain. A block names the icons it draws (`icon`; `icons`, by value; `model_icon` on a table; `submit_icon`, its endpoint's, on an action), and `apply` imports those, each by its name, in `resources/js/components/highlevel/page-icons.tsx`; a line under the bell carries its notification's name, from each backend alike.

Tokens are named as shadcn/ui names its CSS variables, without the `--`: `background`, `foreground`, `card`, `popover`, `primary`, `secondary`, `muted`, `accent`, `destructive` (each with a `-foreground`), `border`, `input`, `ring`, `chart-1` to `chart-5`, `radius`, `sidebar`, `sidebar-primary`, `sidebar-accent`, `sidebar-border`, `sidebar-ring` (and their `-foreground`), `font-sans`, `font-serif`, `font-mono`, `spacing` (Tailwind's step, 0.25rem, that `p-4`, `gap-4` and `h-9` are counted in) and Tailwind's shadows, `shadow-2xs` to `shadow-2xl`. A shadow set in any mode is given to Tailwind as its token (`@theme inline`), so it follows light and dark; `highlevel ui shape` sets the radius, the spacing and the shadows together. A value is any CSS value without `;`, `{`, `}`, `<`, `>`, `\` or a line break. Keep only what differs from the kit: `highlevel ui show` lists the kit's values. The `tokens` object is the `cssVars` of a shadcn `registry:theme` item, so a theme made for shadcn can be put here as it is (`highlevel ui import`).

## page

A page made of blocks, drawn when `ui` is on. One of its own has a `name`; a model's page names the `resource` and the `view`.

```json
{
  "kind": "page",
  "name": "Overview",
  "icon": "LayoutDashboard",
  "range": "30d",
  "blocks": [
    {"type": "header", "description": "How the shop is doing."},
    {"type": "grid", "columns": 4, "blocks": [
      {"type": "stat", "id": "revenue", "label": "Revenue", "model": "Order", "measure": "sum:total", "format": "money", "range": "page", "compare": true, "trend": true},
      {"type": "stat", "id": "orders", "label": "Orders", "model": "Order", "range": "page", "compare": true}
    ]},
    {"type": "grid", "columns": 3, "blocks": [
      {"type": "chart", "id": "sales", "span": 2, "title": "Orders by day", "model": "Order", "x": "created_at", "series": "status", "range": "page"},
      {"type": "chart", "title": "Orders by status", "model": "Order", "kind": "share", "x": "status"}
    ]},
    {"type": "kanban", "id": "board", "model": "Order", "group": "status", "card": ["number", "customer.name", "total"]}
  ]
}
```

```json
{"kind": "page", "resource": "Order", "view": "list", "blocks": [
  {"type": "header", "buttons": ["ship_paid", "create"]},
  {"type": "table", "id": "records", "columns": ["number", "status", "customer", "total"], "filters": ["status"]}
]}
```

| Key | Default | Meaning |
| --- | --- | --- |
| `name` | | a page of its own, in StudlyCase |
| `resource`, `view` | | a model's page instead: `list`, `create` or `record`. Without an entry, it has its default blocks; with one, the blocks given |
| `title` | the name in words | the page's title; on a record's page `{field}` reads the record: `Order {number}`, or `{name}` alone for a record with a name, the breadcrumb above saying what it is |
| `path` | the name in kebab case | where a page of its own is, under the `ui` prefix. A model's page is where its controller is |
| `icon` | | its icon in the sidebar and beside its title at its head (`LayoutGrid` when left out): lucide's, by its lucide-react name, or one of the app's own. A model's page takes one only on its list, in place of the model's |
| `allow` | `authenticated` | who may open a page of its own, as a policy writes it: `["role:admin"]`. `["public"]` opens it to anyone, signed in or not: such a page only shows, in a layout of its own, each block as its model's policy lets a guest read it. A model's page follows the model's policy |
| `nav` | `true` | whether a page of its own is in the sidebar, or, for a page open to anyone, in the header those pages share |
| `range` | none | a range control above the blocks, starting here: `7d`, `30d`, `90d`, `12m`, `all`, or any of `ranges` |
| `ranges` | `7d`, `30d`, `90d`, `12m`, `all` | the ranges that control offers, of all nine (below): `["today", "mtd", "qtd", "ytd"]`. Five or fewer sit on a bar; more are a menu |
| `domain` | | files a page of its own under a domain |
| `blocks` | | the blocks, in order |

Each block is `{"type": …, "id"?: …, "span"?: 1–4, …props}`. Its `id` names it to the commands and to its data endpoint; without one it is known by its type (`grid`, `grid_2`). `span` is how many columns of a grid it takes.

| Type | Props (required in bold) |
| --- | --- |
| `header` | `title`, `description`, `buttons`: `create`, `delete`, an endpoint by name (`pay`, or `Order.pay` for another model's), or a link `{"label": "Help", "to": "/help"}`. A button the user may not use is not shown |
| `text` | **`body`**; a blank line starts a paragraph, `{field}` reads the record |
| `callout` | **`title`**, `body`, `tone`: `info`, `success`, `warning`, `danger`, `icon` (in place of its tone's) |
| `grid` | **`blocks`**, `columns` (1–4, default 2) |
| `section` | **`title`**, `description`, **`blocks`** |
| `tabs` | **`tabs`**: `[{"label": "Open", "blocks": […]}]` |
| `divider` | |
| `custom` | **`component`** (a React component of your own: `RevenueMap` is `resources/js/components/custom/RevenueMap.tsx`), `props` (what it is given, as JSON) |
| `stat` | **`label`**, `model`, `measure` (`count`, or `sum:`, `avg:`, `min:`, `max:` a number field), `where`, `range` (default `all`), `ranges`, `date` (default `created_at`), `format` (`number`, `money`, `percent`), `compare` (the change from the range before; needs a range), `trend` (a sparkline), `up` (`good` or `bad`: what a rise is), `poll` |
| `progress` | **`label`**, **`target`**, `model`, `measure`, `where`, `range`, `ranges`, `date`, `format`, `poll` |
| `chart` | **`title`**, **`x`** (a date field, by hour, day, week or month as the range calls for; or an enum, a yes/no or a relation), `model`, `kind` (`bar`, `line`, `area`, `share`), `measure`, `series` (a field that splits it), `where`, `range`, `ranges`, `format`, `poll` |
| `table` | `title`, `model`, `columns`, `where`, `views`, `sort` (default `-created_at`), `sortable`, `search` (default true), `filters`, `group`, `groupable`, `actions`, `bulk`, `per_page` (default 25), `page_sizes` (default 10, 25, 50, 100), `poll` (`10s`, `30s`, `1m`, `5m`), `empty`, `import` (default true on the model's own list), `export` (default true), `link` (each row to its record's page). See below |
| `list` | `title`, `model`, `show`, `description`, `meta`, `badge` (fields), `where`, `sort`, `limit` (default 5), `link`, `poll` |
| `timeline` | `title`, `model`, `date`, `show`, `description`, `where`, `limit` (default 10), `link`, `poll` |
| `kanban` | **`group`** (an enum: a column for each value), `title`, `model`, `card` (fields), `where`, `sort`, `limit` (default 20), `movable` (default true: a card moves when the user may update it), `link`, `poll` (not while a card is being moved) |
| `details` | `title`, `columns`. On a record's page only |
| `form` | `title`, `model`, `mode` (`create`, or `update` the page's record), `fields` (those it asks for, in its order; the model's [form](#form) when left out), `widgets`, `submit` |
| `action` | **`endpoint`**, `title`, `description`, `widgets`, `submit` |

`model` is the page's own on a model's page, and needed elsewhere. Fields are named as the model has them, or through a relation: `customer.name`. `where` is written as a step's, and `$record` is the record of a record's page: `{"order": "$record"}`. `range: "page"` follows the page's control. `poll` (`10s`, `30s`, `1m`, `5m`) reads a block again that often while the page is in view, and as soon as it is seen again after a read was due. `widgets` say how a field is asked for: `{"status": "radio"}`; one of `combobox`, `select`, `radio`, `toggle`, `switch`, `checkbox`, `textarea`. `icon` goes beside the title (or label) of `section`, `stat`, `progress`, `chart`, `table`, `list`, `timeline`, `kanban`, `details`, `form` and `action`: lucide's, by name, or one of the app's own. A block with no title draws none.

### Ranges

A range ends now. `7d`, `30d` and `90d` reach back that many days, and `12m` to the first of the month a year ago. `today`, `mtd`, `qtd` and `ytd` start at the top of the day, month, quarter or year. `all` has no start. A chart buckets today by hour; up to 30 days, or a month so far, by day; 90 days or a quarter so far by week; and a year, or all of time, by month.

The range before one, that `compare` measures a change from, is as long and ends where it starts; before today or a month, quarter or year so far, it is as far into the day, month, quarter or year before: the first 9 days of this month against the first 9 of the last, and never past its end.

A block covers its own `range`, or the page's with `"range": "page"`. With `ranges` it has a menu of its own, beside its label or title, and starts on its `range` or the first of them: `{"type": "stat", "label": "New customers", "model": "Customer", "ranges": ["mtd", "qtd", "ytd"], "compare": true}`. What the user picks is sent under the block's id and kept in the address (`?customers[range]=qtd`), so a reload or a link shows the same; a range the menu does not offer is not read. A block follows the page or has a menu, not both.

### Tables

A table is searched, filtered, sorted, grouped and paged on the server, and keeps what it is asked in the address (`?records[search]=ada&records[filter][status][]=paid&records[page]=2`), so a link or a reload shows the same rows.

```json
{"type": "table", "id": "records",
 "columns": [
   {"field": "number", "description": "customer.email", "copyable": true},
   {"field": "status", "editable": true},
   "customer",
   {"field": "total", "summary": "sum"},
   {"field": "note", "limit": 40, "hidden": true},
   {"field": "created_at", "label": "Placed", "as": "since"}
 ],
 "views": [{"label": "Drafts", "where": {"status": "draft"}}, {"label": "To ship", "where": {"status": "paid"}}],
 "search": ["number", "note", "customer.name"],
 "filters": ["status", "customer", "total", "created_at"],
 "sortable": ["number", "total", "created_at"],
 "groupable": ["status", "customer"],
 "poll": "30s"}
```

- **Columns** are a field, or an object. Left out, they are the first six fields the API's resource shows, with a relation it gives by its id (`customer.id`) shown as `customer`, by what its record is called (its first text field, as its picker names it). Where the resource also shows the relation otherwise (`customer.name`), its id is left out; on a record's page, so is the relation that points back to the record. A column object has `field`, `label`, `as` (`text`, `badge`, `icon`, `number`, `money`, `percent`, `progress`, `date`, `datetime`, `since`, `email`, `url`, `image` (a picture, from an `image` field or an address), `file` (a link by its name), `tags` (chips), `pairs`, as the field's kind allows; a field of the new kinds is shown in its own way when `as` is left out, and a yes/no as `icon`: a tick for yes and a dash for no, each named for a screen reader), `description` (a field shown under it), `limit` (characters, the rest on hover), `wrap`, `copyable`, `align`, `hidden` (off until the user turns it on), `toggleable` (default true), `summary` (`sum`, `avg`, `min`, `max` of a number, or `count`, over every record that matches and each group) and `editable` (an enum or a yes/no the user changes in the cell, when the update request takes it and the policy lets them).
- **Views** are tabs over the records, after "All", each with how many it holds as the table is searched and filtered.
- **Search** is true (the text, email and enum columns), false, or the columns to search, one relation away.
- **Filters**: an enum's values (each counted with the other filters on), yes or no, a range of dates or of numbers, one or more records of a relation, or text it contains.
- **Groups**: `groupable` lets the user group the rows by an enum, a yes/no or a relation; `group` starts grouped. Each group says how many it holds and its columns' totals.
- **Actions** are what a row's menu runs, and **bulk** what runs on the rows chosen or on every row that matches: `delete`, or the model's endpoints that run on a record. Both default to every one the controller has; `false` turns them off. An endpoint that takes input asks for it first. Each row is done only where the policy allows; the user is told how many were done, skipped and refused, and why.
- **Pages** offer `page_sizes`; the user's choice of columns and of row height is kept in their browser. With `poll`, the table reads itself again while it is on screen and nothing is chosen.
- **Import** makes records from the rows of a CSV file. The user chooses the file and matches its columns to the fields of the model's form for a new record. Each match is guessed from the column's name: the field's own name, its label, or the relation it names. Each row is checked by the rules of the model's own store request and made as the form makes one. The user can check every row before anything is made. The rows that break a rule are listed by their number in the file, with what was wrong, and can be downloaded to fix and import again; the rest are made. A field that points to another model is found by its id or by what the record is called: its label column, or its email, in any case. Yes and no, an enum written as its value or its words ("Paid"), and numbers written as a spreadsheet writes them ("$1,234.50") are all read. The file can be separated by commas, semicolons or tabs, in UTF-8 or Windows' Western encoding, and holds up to 10,000 rows. A field that needs a value and has no column refuses the whole file before any row is read. Only users the policy lets make records may import them. `import` is on by default for the table on a model's own list; elsewhere it is off unless set to true, and a relation's table fills in the record it belongs to.
- **Export** downloads the rows as a CSV or an Excel workbook (`.xlsx`). It holds every row that matches the search, filters and view, in the table's sort, or the rows chosen. The columns are the ones the table shows, or the ones the user picks. Each column is followed by the line under it, labelled as the table labels it. A yes/no is written as Yes or No and an enum value as words. A relation is written as its column shows it (`customer` by what its record is called, `customer.id` by its id), except in a table whose columns are left out, where it keeps the id the resource gives. Numbers stay numbers, and dates are in the app's time zone. In a workbook, dates are dates with their own format, money has two decimals, and the first row is bold, stays in view and filters the rows below it. A CSV starts with a UTF-8 byte-order mark so Excel reads it as UTF-8, and text that begins with `=`, `+`, `-`, `@`, a tab or a return gets a quote in front so a spreadsheet does not run it. Anyone the policy lets list the records may download them. `export: false` removes the button and the route. The workbook is written with no library and needs PHP's zip extension; a CSV does not.
- **Relations.** On a record's page, a table whose `where` holds `"$record"` in a field that points to the page's model (`{"order": "$record"}`) lists what belongs to the record. A new one is made, and a row is changed, in a dialog on the page. The dialog uses the model's create and update rules, leaves out the field the record fills in, and goes back to the page once it is saved. "New" shows only where the policy lets the user make one, and "Edit" only on the rows it lets them change. With no search and no filters, the table sits under its title with how many it holds; with nothing in it, it says so.

A block that reads records is drawn only for users the model's policy lets list it, and reads only what its `where` allows. The data of every block comes from the page's controller; `highlevel page data <Page>` shows what it would be, from sample records.

## form

How a model's records are asked for. A model has one `form` at most, and every form of the model follows it: its create page, the form on its record's page, and the dialogs other pages open to make or change one.

```json
{
  "kind": "form",
  "model": "Order",
  "sections": [
    {"title": "Order", "fields": [{"field": "number", "placeholder": "A-1001"}, "status", {"field": "total", "prefix": "$"}]},
    {"title": "People", "description": "Who it is for, and who took it.", "fields": ["customer", "owner"]},
    {"title": "Packing", "fields": [
      {"field": "note", "help": "Printed on the packing slip.", "when": {"status": ["paid", "shipped"]}}
    ]}
  ]
}
```

| Key | Default | Meaning |
| --- | --- | --- |
| `model` | | the model |
| `fields` | as the request lists them | the fields in order, for a form without sections |
| `sections` | none | titled parts of the form, in order: `title`, `description`, `columns`, `collapsed` (closed until the user opens it, or until something in it is wrong; it needs a title) and `fields` |
| `columns` | 2 | fields side by side on a wide screen, 1 to 3. A section may say otherwise |
| `another` | true | a form for a new record has a second button, "Create and add another", that saves it and starts again |

A field is its name, or an object:

| Key | Meaning |
| --- | --- |
| `field` | the field, by name |
| `label` | what it is called; its name in words by default |
| `help` | a line under it. The glossary's term for `Order.note` when it has none |
| `placeholder` | what an empty box shows |
| `prefix`, `suffix` | text before or after what is typed, on a text, an email or a number: `$`, `kg` |
| `widget` | how it is asked for, as a block's `widgets` say |
| `span` | `full`: the field takes a whole row |
| `when` | it is shown only while other fields of the form hold one of these values: an enum's values, or `true` or `false` |

- A form asks for what its request takes: the create request's fields for a new record, the update request's for one that exists. A field the requests take and the form leaves out is asked for after the rest, so a field added to a request always reaches the pages.
- A hidden field is not sent. A field a new record must be given cannot be hidden: `check` says so, and asks for it to be optional, to have a default, or to lose its `when`.
- A form block's own `fields` asks for those fields in its order, without the sections. Its `widgets` win over the form's.
- On every form, Ctrl or Cmd with S saves. Leaving the page with changes not saved asks first. When something is wrong, the first field that is wrong is focused, and a closed section opens to show it. A problem with a field the form does not show is said above the fields.
- Renaming or removing a field changes the form with it, `when` included. A section left with nothing goes too.

## module

A module added from the catalogue with `highlevel add module`, in `highlevel/modules/<name>/module.json`, beside the entries it brought. It is written by `add module` and read by `modules` and `remove module`; the entries beside it are ordinary entries. See [modules](modules.md).

```json
{
  "kind": "module",
  "name": "stripe",
  "title": "Stripe",
  "version": "1.0.0",
  "category": "Payments",
  "summary": "Take a payment on Stripe Checkout, see whether it was paid, and refund it.",
  "settings": [
    {"name": "STRIPE_SECRET", "about": "Your secret key: sk_test_… to try it, sk_live_… to take payments.", "where": "https://dashboard.stripe.com/apikeys"}
  ],
  "docs": "https://docs.stripe.com/api/checkout/sessions",
  "files": {"actions/StripeCheckout.json": "fe37d758…"}
}
```

- `name` is the catalogue's name for it, in lower case, and one module of a name is added once.
- `type` is `feature` for a part of an app, with its models, pages and the work on them, and `integration`, the default, for actions that speak to a service. The console and `highlevel modules` list features first.
- `settings` are what it reads from `.env` with `secret.get`, each with what it is and where the service gives it. `secret` is `false` for one that is not kept from sight, such as a model's name.
- `files` holds the SHA-256 of each file as the module wrote it, so that a file changed since is neither written over nor taken out unasked.

## Not yet

The kit's Vue and Svelte versions, and the Go and Rust emitters.
