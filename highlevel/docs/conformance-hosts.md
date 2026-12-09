# Conformance hosts

How [`highlevel conform`](conformance.md) reaches the app. You need this page to start a host by hand, to read a host's log, or to port Highlevel to another language. To run the suite, `highlevel conform` is enough.

`apply` writes a conformance host beside the app's tests. It serves the app as it is, and adds a few endpoints of its own. It keeps its databases under `storage/framework/testing/highlevel`, never the app's, and its errors beside them, in `server.log`.

| Language | The host | Started by `conform` with |
| --- | --- | --- |
| PHP | `tests/Highlevel/host.php` | PHP's built-in server: `php -S <address> -t public tests/Highlevel/host.php` |
| Go | `tests/highlevel/host_test.go`, a test built only with `-tags conformance` | `go test` |
| Rust | `tests/highlevel/main.rs`, an ignored test named `serve` | `cargo test --no-run --test highlevel`, then the test |

## What every host adds

| Request | What it does |
| --- | --- |
| `POST /__highlevel/start` | Empties every table, puts the given rows in, and holds the clock. Gives each user a token, and the version of the app's assets that Inertia asks for. |
| `POST /__highlevel/records` | Gives the rows of the given tables. |
| `POST /__highlevel/told` | Gives what the app set off since it started again or was last asked, and forgets it (below). |
| `POST /__highlevel/command` | Runs one of the app's commands in the host's own process (below). |
| `POST /__highlevel/due` | Holds the clock at the minute it is given, runs the scheduler, and answers the app's own tasks that started (below). |
| `POST /__highlevel/action` | Runs one of the app's actions in the host's own process, as the user it is given, and answers what it gave back or what it failed with (below). |
| The header `X-Highlevel-As: <id>` | Acts as that user on the web pages. |

**What the app set off.** `told` answers the side effects of what was played, by kind:

```json
{"mail": [{"to", "subject", "lines", "action", "text", "html"}], "jobs": [{"job", "args", "queued"}], "events": [{"event", "record"}]}
```

**Commands.** `command` is given `{"name": "job:prune-drafts", "args": ["--queue"]}`. It answers what the command exits with, and what it printed on standard output as plain text, as artisan prints what a command says: `{"exit": 0, "output": "PruneDrafts was handed to the queue.\n"}`. What it printed on standard error comes beside it, as `errors`, and is not held.

**The scheduler.** `due` is given `{"at": "2026-03-30 08:00:00"}`. It runs the scheduler as `schedule:run` runs it at that minute, and answers the app's own tasks that started, by name, and those of them that failed: `{"due": ["highlevel:PruneDrafts:2"], "failed": []}`. What their jobs set off is told as a write's is. The starter kits' own tasks, such as Go's and Rust's hourly `inspire`, are not the app's, and are not told.

**Actions.** `action` is given `{"action": "PayOrder", "args": {"order": 1}, "as": 2}`: the action's name, its arguments as its tests give them (a record by its id, a moment as its text), and the user it runs for, or `null` for none. It answers `200` with what the action gave back, a record as its id and a list of them as their ids: `{"returns": 1}`. A `fail` step answers with its status and `{"message"}`, a record that is not there with `404`, and any other failure with `500` and `Server Error`, its error written to the host's log. Each language writes the action's arguments for it from the entries: PHP from the map in `tests/Highlevel/host.php`, Go in `tests/highlevel/actions_test.go`, Rust in `tests/highlevel/actions.rs`.

**Where it runs.** Without `--host`, `conform` starts the host of the language last applied (or the one `--lang` names) on a free port of this machine, and stops it after. The host runs jobs in place, keeps mail and the cache in memory, and searches with the collection engine. No request leaves it: each one the app sends to another server (`http.send`, `http.get`, `http.post`) is answered with an empty `200`, the reply a dry run stands in, through the framework's own fake (`Http::fake()` in PHP, `httpclienttest` in Go, `http::client::fake()` in Rust). Each secret the steps read is given its stand-in, `<NAME>`, as the dry run gives it, but for the app's name and address (`APP_NAME`, `APP_URL`), which the host sets itself and the dry run reads as it sets them. With `--host`, `conform` plays against a host that is already answering there.

## PHP

The PHP host hears what is set off as Laravel tells it, with the app unchanged:

- `MessageSent` for the mail: a notification's lines and button as its `MailMessage` holds them, any other email's text a line at each line end, and each email's text and HTML bodies as sent (`null` where it has none);
- `JobProcessing` for the app's jobs. On the `sync` queue, a job run in place comes on the `sync` connection by name, and one dispatched on none;
- the app's events, heard before the app's own listeners.

It serves Laravel's mail templates with the footer's year read from the app's clock, where Laravel's read the machine's.

It runs a command with `Artisan::call` and gives `Artisan::output()`. It runs `schedule:run` the same way, hearing each task start and fail as Laravel announces it (`ScheduledTaskStarting`, `ScheduledTaskFailed`).

## Go

In Go the host is a test, `tests/highlevel/host_test.go`, built only with `-tags conformance`. A test is the one place Laravel for Go lets the clock be held. It serves the app through the framework's test client, on SQLite files of its own.

`conform --lang go` builds and starts it with `go test` (the first build takes a while), and stops it after. To start it by hand:

```
PORT=8765 HIGHLEVEL_DIR=storage/framework/testing/highlevel go test -tags conformance -run TestServe -timeout 0 ./tests/highlevel
```

`HIGHLEVEL_CONNECTIONS` names the app's other database connections.

The host is the app's mailer (the mailer `highlevel`). It keeps each of the app's jobs as the queue is given it, and lets it run. It listens for each of the app's events before the app's own listeners; `tests/highlevel/names_test.go` names them. A notification's email carries its lines and button beside it, as the transport option `highlevel.wrote`.

It runs a command and the scheduler through the test client (`CommandArgs`), hearing `schedule.TaskStarting` and `schedule.TaskFailed`.

## Rust

In Rust the host is a test too: `tests/highlevel/main.rs`, an ignored test named `serve`. It builds the app as its tests do and serves it, with its clock held through the app itself.

`conform --lang rust` builds it first with `cargo test --no-run --test highlevel`. A first build of the framework takes minutes, a rebuild seconds. A failed build shows the compiler's message, and where the whole log is (`rust-test.log`). Then `conform` starts the host, and stops it after. To start it by hand:

```
PORT=8765 HIGHLEVEL_DIR=storage/framework/testing/highlevel cargo test --test highlevel -- --ignored --exact serve
```

The host is the app's mailer too, and reads a notification's email by the same option, `highlevel.wrote`: `{"lines": [...], "action": {"text", "url"} or null}`. It runs a command and the scheduler through the app's console in the test (`command_args`), hearing `ScheduledTaskStarting` and `ScheduledTaskFailed`.

**`told.jsonl`.** Laravel for Rust has no hook for a job run on the `sync` queue, so the app tells its jobs and events itself. While `HIGHLEVEL_TOLD` names a file, the app adds a line of JSON to it for each, as it happens. `conform` sets it to `told.jsonl`, beside the databases.

- As a job starts, before its first step: `["jobs", {"job": "SendReceipt", "args": [1], "queued": true}]`.
- As an event is announced, before its listeners run: `["events", {"event": "OrderCreated", "record": 4}]`.

The host gives the lines back, and empties the file, when asked. The kit's `told.rs` writes them: a job tells it started as its first step, the observer tells an event before announcing it, and a job run where it is started (`in_place(Job.dispatch_sync())`) tells it was not queued.
