# Running and trying the app: `dev`, `try`, `fn`, `schedule`

These commands run the app while you work, and play its parts as dry runs: in memory, from the entries, with nothing written, sent or queued. A dry run needs neither the generated app nor PHP, so it works before the first `apply`.

- [`highlevel dev`](#dev): the app, a queue worker, the scheduler, Vite and the console, applying each change.
- [`highlevel try`](#try): a dry run of one way into the app, such as an endpoint, a job or the scheduler.
- [`highlevel fn test`](#fn-test): the tests written with the app's actions.
- [`highlevel fn call`](#fn-call): one function, called with arguments.
- [`highlevel functions`](#functions): what a `call` step can call.
- [`highlevel schedule list`](#schedule-list) and [`schedule run`](#schedule-run): the schedules, and a job run now.

To hold the running app to the dry runs over HTTP, see [conformance](conformance.md).

## `dev`

```
highlevel dev [--host <address>] [--port <n>] [--no-queue] [--no-schedule] [--no-vite] [--no-migrate]
              [--allow-destructive] [--no-console] [--console-port <n>] [--open] [--verbose]
```

```console
$ highlevel dev
apply | Nothing to do. The generated code matches the app's entries.
dev   | App      http://127.0.0.1:8000
dev   | Console  http://127.0.0.1:7878/
dev   | Changes under highlevel/ are applied as they are made. Press Ctrl-C to stop.
dev   | Each apply is summed up; `highlevel dev --verbose` lists every file it writes.
```

Runs the app for development and keeps it in step with the entries. It serves the [console](console.md), and in a PHP app starts Laravel's own processes, as the kit's `composer run dev` does, printing their output under a label each:

| Label | Process | Purpose |
| --- | --- | --- |
| `web` | `php artisan serve` | the app, on `http://127.0.0.1:8000`, or the next free port when 8000 is taken |
| `queue` | `php artisan queue:listen --tries=1` | runs queued jobs, each with the code as it is at that moment |
| `cron` | `php artisan schedule:work` | starts scheduled jobs when they are due |
| `vite` | `npm run dev` | rebuilds the pages as an apply changes them, once `npm install` has run |

Before they start, and again whenever a file in `highlevel/` changes (`state/` aside), it runs `highlevel apply --allow-stubs --allow-breaking`, then `php artisan migrate --force`. Nothing is restarted: the processes read the code afresh for every request, job and minute, and Vite sends the changed pages to the browser.

When the entries are invalid, a change would lose data, or a generated file was edited by hand, the problem is printed under `apply`. The app keeps running as it was last applied until the next change. The console says so too: its header reads "Not applied", with the reason, and its Review offers each way on (see [the console](console.md#review-and-apply)). A stub, a function not written yet, is allowed here: it fails with "not written yet" when called.

When `php artisan migrate` fails after an apply, the code is applied and the database is not. What the migrator said is printed under `db`, then the ways on:

```console
db    | The migration failed: the code is applied, and the database is not up to date with it.
db    | Put the cause right, then run `php artisan migrate` (Migrate again in the console's Review, http://127.0.0.1:7878/, does it); or change the entries, and dev applies them and migrates again.
```

The console says so too: its header reads "Not migrated", with the migrator's message, until a migration succeeds, and its Review shows what the migrator said and offers "Migrate again" (see [the console](console.md#review-and-apply)).

A change that loses data waits for consent. A flag cannot reach a running `dev`, so it says where to give it:

```console
apply | error: this would lose data:
apply |   drop column orders.gift
apply | `highlevel dev` asks first. To go ahead, in the console's Review (http://127.0.0.1:7878/), tick "Drop the tables and columns listed, and the data in them" and press Apply, which migrates the database too; or run `highlevel apply --allow-destructive`, then `php artisan migrate`, in another terminal. Or restart dev with --allow-destructive to allow it as you go.
```

The console that `dev` serves knows where the app runs and links to it. A change made there is applied like any other. An apply made from its Review gives the consents `dev` gives, is followed by `php artisan migrate` as `dev`'s own are (unless `dev` was started with `--no-migrate`), and is printed here as they are:

```console
apply | Applied from the console's Review: 2 files created, 8 updated.
```

| Option | Meaning |
| --- | --- |
| `--host <address>` | Address the app listens on. Default `127.0.0.1`. |
| `--port <n>` | Port the app listens on. Default `8000`. |
| `--no-queue` | Do not run a queue worker. |
| `--no-schedule` | Do not run the scheduler. |
| `--no-vite` | Do not run Vite (`npm run dev`), which rebuilds the pages as they change. |
| `--no-migrate` | Apply, but leave the database alone. |
| `--allow-destructive` | Let a change drop tables and columns, and the data in them. |
| `--no-console` | Do not serve the console. |
| `--console-port <n>` | Port the console listens on. Default `7878`; `0` picks a free one. |
| `--open` | Open the console in the browser. |
| `--verbose`, `-v` | List every file each apply writes, not only the summary. |

Ctrl-C stops it, with everything it started. If one of the processes stops by itself, `dev` stops the others and exits with 1. However `dev` ends, it stops what it started, and what those started in turn: on Ctrl-C, a `kill`, a closed terminal, an error, or when nothing reads its output any more (a `| tee` that was stopped). On Linux the app, the queue worker and the scheduler stop even when `dev` itself is killed with `kill -9`.

In a Go or Rust app, `dev` runs the kit's `npm run dev` in place of the three: it builds the app and its queue worker again as their code changes, and runs Vite. Each change to the entries is applied and migrated as in PHP (`go run . migrate`, `cargo run -- migrate`). The app listens where `APP_URL` in `.env` says, so `--host`, `--port`, `--no-queue` and `--no-schedule` are for PHP apps.

In a project whose app is not made yet, `dev` serves the console alone and says so; the console's **Make the app** makes it, as `highlevel new` does. With `--no-console`, it stops there instead. Outside a project, `dev` serves a [work directory](console.md#a-work-directory).

## `try`

```
highlevel try <entry point> [--as <who>] [--data <json>] [--records <json>] [--pretend <json>] [--now <moment>]
```

```console
$ highlevel try POST /api/v1/orders/1/pay
200 POST /api/v1/orders/1/pay   as Ada Lovelace (admin)

  ✓ Signed in
      Ada Lovelace (admin) is signed in
  ✓ Finds the order
      Order #1 (A-1001)
  ✓ Allowed
      as its owner
  PayOrder(Order #1 (A-1001))
    – refuse “Order {order.number} is not a draft.” (409), only if order.status ≠ “draft”
        skipped: order.status ≠ “draft” is not so
    ✓ lines = count OrderItem where order = order
        lines = 1
…
    ✓ change order: status = “paid”
        Order #1 (A-1001): status “draft” → “paid”
    ✓ tell order.customer: OrderPaid(order)
        OrderPaid for Customer #1 (Ada Lovelace), once the writes are kept
    ✓ start SendReceipt(order)
        waits for the writes to be kept
…
Answers 200
  {
    "data": {
      "id": 1,
      "number": "A-1001",
      "status": "paid",
…
  }

In the app this would have
  updated Order #1
  OrderPaid to Customer #1 (Ada Lovelace): “Order A-1001 is paid”
  job SendReceipt on a queue worker
  log info: “Receipt sent for order A-1001”

Stood in for
  send_receipt. It is written by hand in PHP, which a dry run does not run.

A dry run: nothing was written, sent or queued.
```

A dry run of one way into the app: what it would check, do, set off (its side effects) and answer. It is played in memory from the entries. Nothing is written, sent or queued, and neither PHP nor the generated app is needed.

| Entry point | Written as |
| --- | --- |
| An endpoint | the method and the path, with a record's id where the path has `{id}`, and a query if any: `GET "/api/v1/orders?status=paid&sort=-total"` |
| A job, as a schedule or a command starts it | `job <Name>` |
| An action, called directly | `action <Name>` |
| A record changing | `event <Name> [id]`: the jobs that listen are played |
| A command, as artisan runs it | `command <name> [-- --queue]`, by the name artisan knows it by (`job:prune-drafts`) or its entry's name; also `command highlevel:user <email> [-- --role=<role> …]`, which every app has (see [users and roles](users-and-roles.md)) |
| The scheduler, at a minute | `schedule`, at `--now`: each task due then runs its job in place, or hands it to the queue, as `schedule:run` does; a task whose job fails there fails, and the scheduler goes on to the next |

A task's minute is read on the clock of its own time zone, as Laravel's `->timezone()` reads it. So a task kept in London moves when the clocks change:

```console
$ highlevel try schedule --now '2026-03-30 08:00'
the schedule at 2026-03-30 08:00:00 UTC   as nobody signed in

  ✓ highlevel:PruneDrafts:2 is due: weekly on monday at 9:00, in Europe/London
  · PruneDrafts: handed to the queue
…
Due: highlevel:PruneDrafts:2
…
```

**The order.** It is played in the order the generated code works: the token (401), the record in the path (404, a record that is not there), the policy (403), what is sent, the request (422), then the work and the answer. A refusal is a result, so the command still exits with 0. It exits with 1 only when the scenario cannot be played, such as an endpoint that does not exist:

```console
$ highlevel try GET /api/v1/nothing
error: no endpoint answers GET /api/v1/nothing. `highlevel routes` lists them
```

**Transactions and the queue.** An action or a job in a transaction is rolled back when a step fails. What waited for the writes to be kept, such as a queued job or a notification, is then dropped. Queued jobs run after the entry point has finished.

| Option | Meaning |
| --- | --- |
| `--as <who>` | Who calls: `guest`, a user's id, or a role. Left out, the first user the policy lets in. |
| `--data <json>` | What is sent: the request body, the query, or the arguments of a job or action by name. Left out, values that fit are sent. Given, exactly this is sent. |
| `--records <json>` | The records to start from, by model, in place of the sample ones: `{"Order": [{"id": 1, "status": "paid", "customer": 1}]}`. A relation is the id it points to. |
| `--pretend <json>` | What a function that cannot run here returns, by name: `{"prune_drafts": 4}`. |
| `--now <moment>` | The moment it is played at: `2026-03-14` or `"2026-03-14 09:30"`. |

Each of the three JSON options also takes `@file`.

**The records.** It starts from three sample records of every model, with values that look like what each field holds. There is one user for every role the policies name, plus one with none. `--records` replaces a model's records with yours. A field you leave out takes its default, or a plausible value where one has to be there.

**What is stood in for (mocked).** Native functions are written by hand in the app's language, which a dry run does not run. `cache.get`, `http.get`, `http.post`, `storage.get` and `storage.exists` reach outside the app. Each returns a plain value of its type unless `--pretend` says otherwise, and the report lists them under "Stood in for":

```console
$ highlevel try job PruneDrafts --pretend '{"prune_drafts": 4}'
job PruneDrafts   as nobody signed in

  ✓ PruneDrafts is started
  PruneDrafts(), in place
    ✓ removed = prune_drafts(30)
        removed = 4
…
Stood in for
  prune_drafts → 4. It is written by hand in PHP, which a dry run does not run.
```

**Files and formatted text.** A file is sent as its name, `{"photo": "front.jpg"}`, or as its name and size in kilobytes, `{"photo": {"name": "front.jpg", "size": 3000}}`. It is checked for its kind and size as an upload would be, and kept at `{table}/{field}/dry-run/{name}`. Formatted text is cleaned as the app cleans it, so the answer and the records show what would be kept. An empty text takes a value away where the field may be empty, as Laravel reads it.

**What it catches beyond refusals.** Where the generated code would throw, the answer is a 500 with the reason: a required field nothing sets, a value that must be unique and is not, a relation to a record that does not exist, or a delete of a record others still point to.

With `--json` the answer holds:

- `entry`, with the `inputs` it takes;
- `scenario`: who called, what was sent, the moment, and the records it started from;
- `outcome`: the status and body, or `done`, `returned`, `failed`;
- `trace`: one line per check and step, each with the place `at` which it happened and its `state`;
- `effects` (the side effects): `writes`, `told`, `jobs`, `logs`, `other`;
- `pretended`, and the `records` as they would be afterwards.

## `fn test`

```
highlevel fn test [Action]
```

```console
$ highlevel fn test
AddItem
  ✓ a line adds to the total
  ✓ a paid order takes no more lines
  ✓ an order stops at 10000, and the line is not kept
PayOrder
  ✓ a draft with a line is paid
  ✓ an order that is already paid is refused
  ✓ an order with nothing on it cannot be paid
…
9 passed.
```

Plays the tests written with the app's actions and says which pass. A test is a dry run of the action, as `try action` plays it, held to (asserted against) what it expects. Nothing is written, sent or queued and no PHP is run. So the tests run in a few milliseconds, before the first `apply`, and in CI with nothing but the binary. The exit code is 1 when a test fails, with what was expected beside what happened.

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

`highlevel add test` writes one from the command line; see [changing the app](change.md#add).

| Key | Meaning |
| --- | --- |
| `name` | What the test shows, in a few words. Unique within the action. |
| `given` | The arguments by name. A record is its id. |
| `records` | The records to start from, by model, in place of the sample ones. Say only the fields that matter: a field left out takes its default, or a plausible value where one has to be there. |
| `pretend`, `as`, `now` | As for `try`: what a native function returns (the mock), who calls, the moment. A test that names no moment is played at 2026-01-15 09:00, so that it plays the same way every time. |
| `pretend."http.send"` | The reply to each request the action sends: an object of its `status`, `body` or `json`, or a list of them answered in turn, the last one again once the list runs out. Left out, every request is answered with an empty `200`. |
| `pretend."secret.get"` | The secrets the action reads, by name: `{"STRIPE_SECRET": "sk_test_1"}`. A secret left out reads as its stand-in, `<STRIPE_SECRET>`. |
| `expect.returns` | What it gives back. Of a record, only the fields written are compared; a number is a number however it is written (`50.5`, `"50.50"`). `null` expects nothing back. |
| `expect.fails`, `expect.status` | The message it refuses with, exactly, and optionally the status. Without `fails`, a refusal fails the test. |
| `expect.records` | The records as they are left, by model. Each is found by its `id`, and only the fields written are compared. After a refusal this shows that the writes were undone. |
| `expect.tells`, `expect.starts` | The notifications it sends and the jobs it starts, in order. An empty list means none. |
| `expect.sends` | The requests it sends with `http.send`, in order, each with its `method` and `url`, and optionally `headers` and `body`. Only the headers written are compared, by name in any case. A body written as text is compared whole; one written as an object, by the fields written. An empty list means none. |

**Records that point to others.** The records a test gives are held together as the database's foreign keys would hold them. A given record that points to one that is not there is refused (`OrderItem #1 points to Order #9, which is not among the records`). A sample record that points to one the test left out goes, with those that point to it. Relations across connections have no key and are left as they are.

**Tests do not go stale.** `check` reads the tests with everything else: a parameter, model, field, notification or job that a test names has to exist. `rename` follows into them, and `remove field` takes the field out of them.

With `--json` the answer holds `ok`, `passed`, `failed`, `functions` (each action with its `tests`: `name`, `ok`, the `problems` in words, and the `outcome`) and `untested` (the actions with no test).

**The same tests in the PHP app.** `apply` also writes each test as a PHPUnit test of the generated PHP app, in `tests/Feature/Highlevel/Actions/{Action}Test.php`. So the code is held to the same expectations as its dry run. (A Go or Rust app gets no such tests; [`conform`](conformance.md) holds it to the dry runs instead.)

```
php artisan test tests/Feature/Highlevel/Actions
```

Each starts from the records its dry run starts from, at the same moment, signed in as the same user, and calls the action with the same arguments. What the dry run stood in for is mocked the same way:

- a native function gives back what it was taken to give back;
- every HTTP request is answered with the reply pretended for it, in turn, and what was sent is held to `expect.sends`;
- each secret reads as the text pretended for it, or as its stand-in;
- the cache and the default disk give back what they were pretended to hold, and writing to them does what it does;
- new ids and random letters are made as the dry run makes them.

Jobs run as they would, and the notifications sent and the jobs started are recorded as they happen. A refusal is a `fail` step's message and status. Where the dry run breaks on the way, such as the database refusing a record, the test asserts that the code breaks too.

## `fn call`

```
highlevel fn call <function> [arguments…] [--data <json>] [--as <who>] [--records <json>] [--pretend <json>] [--now <moment>]
```

```console
$ highlevel fn call str.slug 'Hello World'
hello-world
$ highlevel fn call num.round 2.456 1
2.5
$ highlevel fn call prune_drafts 30 --pretend '{"prune_drafts": 7}'
7

prune_drafts is not run here: It is written by hand in PHP, which a dry run does not run. `--pretend` says what it returns.
```

Calls one function and prints what it gives back: a standard function, a native one, or an action. Each argument is read as JSON when it is JSON and as text otherwise; a record is its id. `--data` gives the arguments by name.

A native function is not run: it answers with what `--pretend` says, or a plain value of its type. An action is played as `try action` plays it, and takes the same options:

```console
$ highlevel fn call Revenue --data '{"since": "2026-01-01"}'
action Revenue   as nobody signed in
  with {"since":"2026-01-01"}
…
Gives back “1347.50”

A dry run: nothing was written, sent or queued.
```

## `functions`

```
highlevel functions [prefix]
```

```console
$ highlevel functions str.s
str.slug         (text: text) -> text                 A URL-safe form: `Hello World` to `hello-world`
str.starts_with  (text: text, part: text) -> boolean  Whether the text starts with the part

A step calls one by name: {"call": "str.upper", "args": ["$order.number"], "as": "code"}
```

Lists what a `call` step can call: the standard functions, then the app's native ones and its actions. Each comes with its parameters, what it returns and what it does. With a prefix it lists only the names that start with it. A standard function that needs a primitive, an infrastructure service such as mail, says so (`needs mail`). A native function and an action show their glossary term.

## `schedule list`

```
highlevel schedule list
```

```console
$ highlevel schedule list
WHEN                      CRON           JOB          RUN    TIMEZONE    NOTES
daily at 02:00            0 2 * * *      PruneDrafts  sync   UTC         
weekly on monday at 9:00  0 9 * * 1      PruneDrafts  async  Europe/London  
```

Lists every schedule: the cadence as written, its cron form, the job, whether it runs in place (`sync`) or on the queue (`async`), the time zone, and notes such as `paused`.

## `schedule run`

```
highlevel schedule run <Job> [--queue]
```

```console
$ highlevel schedule run SendReceipt
error: `SendReceipt` takes parameters (order: Order). Only a job that takes none can be run this way, as on a schedule.
```

Runs a job once, now, in this process, the way a schedule would start it: `highlevel schedule run PruneDrafts`. The job must take no parameters, as above; it does not need a schedule. What runs is the code as last applied, so a job added since then asks for `highlevel apply` first.

The job's output is passed through, and the command says how long the job took. A job that throws makes the command fail with exit code 1, with the exception's class and message. `--queue` hands the job to the queue workers instead and returns at once. With `--json` the answer holds `ok`, `job`, `ran` (`sync` or `queued`), `duration_ms` and the job's `output`.

It runs a PHP app. In a Go or Rust app, `highlevel try job <Job>` plays the job as a dry run.
