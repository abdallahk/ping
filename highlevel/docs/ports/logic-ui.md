> Research notes for docs/v0.6.md, read from the three ports' documentation and source (Laravel PHP 13 with Sanctum 4, go.laravel.com 0.2.0, laravel-rust 0.2.0). Nothing here was run; the conformance suite is what settles each point.

# Common denominator: logic, background work, services and UI (PHP / Go / Rust)

**Scope.** Items 1 to 11 of the brief. The spec is what Highlevel (`/home/user/ping/highlevel`) generates for Laravel PHP.

**Sources (all read-only):**
- Highlevel: `src/gen/php.rs`, `php_steps.rs`, `pages.rs`, `php_fn_tests.rs`, `php_page_tests.rs`, `kit.rs`, `gen/kit/*.php`, `src/stdlib.rs`, `docs/spec.md`.
- The generated app at `/tmp/claude-0/s/051810120375/scratchpad/e2e3`, including its vendor tree, which was used to check PHP framework behaviour.
- Go `go.laravel.com@v0.2.0`: docs under `/root/go/pkg/mod/go.laravel.com@v0.2.0/docs` and its source.
- Rust `laravel-rust-0.2.0` plus its sibling crates: docs under `/root/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/laravel-rust-0.2.0/docs` and their source.
- Kits under `/home/user/shadcn/laravel-starter-kits/{php-react,go-react,rust-react}`.

**Citations.** Doc citations are `file.md:line`, relative to each port's `docs/` folder. Source citations name the file. "Not found" means I searched the docs and source and found nothing.

**Verdicts:**
- **COMMON**: all three ports give the same observable behaviour through their own APIs.
- **BRIDGE-IN-\<port\>**: Highlevel writes a small library into the generated app, built on that port's own APIs, that reproduces PHP's observable behaviour. Each bridge comes with a design and a test.
- **NARROW**: used only where a bridge is impossible, with the reason.
- **BRIDGE-IN-PHP**: means the PHP output itself needs a small addition so that the three ports can be compared. It is used twice: for the held clock, and for moving the uuid/random hooks.

Generated bridge code lives in one place per port: `internal/highlevel/` in Go (package `hl`) and `src/highlevel/` in Rust (module `hl`). The PHP kit files already live under `app/Highlevel/`.

---

## Verdicts at a glance

| # | Area | Verdict |
|---|---|---|
| 1 | Transactions and after-commit | Ordering: COMMON. When after-commit work fails, PHP propagates the error; Go returns nil: **BRIDGE-IN-GO** (small). |
| 2 | Queues and jobs | Dispatch, sync, delay, tries, timeout, queue and worker: COMMON with settings Highlevel must emit. Job identity: COMMON once names are pinned. `jobs`/`failed_jobs` table shape and payload bytes: **NARROW** (each payload is a language-specific serialisation). |
| 3 | Events, listeners, model events | Observer timing (PHP runs inside the transaction; Go and Rust wait for commit): **BRIDGE-IN-GO**, **BRIDGE-IN-RUST** (register listeners to run at dispatch). Async job with a model argument on a `deleted` event: fails in PHP too, so add a `check` rule for all three ports. |
| 4 | Notifications | Database channel, `notifications` table and bell endpoints: **BRIDGE-IN-GO**, **BRIDGE-IN-RUST**. MailMessage look: **BRIDGE-IN-GO**, **BRIDGE-IN-RUST**. Log mailer: COMMON in kind, but the log text differs. Read and mark read: part of the bridge. |
| 5 | Scheduling and commands | Cron, name, overlap, one-server, job vs call: COMMON. Per-entry timezone: **BRIDGE-IN-GO**, **BRIDGE-IN-RUST**. Commands: COMMON when output goes to stdout (`Line`/`line`, not `Info`). |
| 6 | Services | Cache, http and storage: COMMON through thin wrappers. A missing storage file means null in PHP and an error in the ports: wrapper in the bridge. `str.slug`, `str.limit` (wide characters), `date.format` (PHP letters), and uuid/random sequences: **BRIDGE-IN-GO**, **BRIDGE-IN-RUST**. `str.title`: **BRIDGE-IN-GO** only. |
| 7 | Held clock in a running server | PHP: **BRIDGE-IN-PHP** (`Carbon::setTestNow`). Rust: **BRIDGE-IN-RUST**, trivial, through the public `Application::travel_to`. Go: **BRIDGE-IN-GO** through a laraveltest-hosted relay server, because there is no public API. |
| 8 | Inertia | Render, defer, partial reload, flash, version, 303, SSR: COMMON. Shared props (`auth.user`, `sidebarOpen`, `notifications`) and the appearance view data: **BRIDGE-IN-GO**, **BRIDGE-IN-RUST**. Error pages (PHP uses HTML; the ports use an Inertia `Error` component): **BRIDGE-IN-GO**, **BRIDGE-IN-RUST**. |
| 9 | Kit frontends | 60 php-react files are missing from go-react and rust-react, and neither port has Wayfinder: **BRIDGE-IN-GO**, **BRIDGE-IN-RUST** (ship the shell, generate `@/actions` and `@/routes`). |
| 10 | Auth back ends | Login, register, reset, verification: **BRIDGE-IN-GO**, **BRIDGE-IN-RUST** (Fortify-shaped handlers on the ports' auth APIs). Two-factor, password confirmation, passkeys: **BRIDGE-IN-GO**, **BRIDGE-IN-RUST** (passkeys is a large bridge). |
| 11 | Testing support | Client, acting-as, refresh database, fakes, time travel: COMMON. Recorders for "jobs that ran" and "notifications told", the cache/disk "pretend" stand-ins, and uuid/random sequences: **BRIDGE-IN-GO**, **BRIDGE-IN-RUST** (and **BRIDGE-IN-PHP** for the sequences). |

---

## 1. Transactions and after-commit work

**What Highlevel's PHP needs:**
- Every action body runs in `DB::transaction(function () use (...) { ... })` (`src/gen/php.rs` `handle_body`).
- An async dispatch step adds `->afterCommit()` (`php_steps.rs:463-505`).
- A non-queued notify step is wrapped as `DB::afterCommit(fn () => Notification::send(...))`.
- A queued notification calls `$this->afterCommit()` in its constructor.
- From the spec: "Inside the transaction, a job a step starts and a notification it sends wait for the commit."

| Need | PHP | Go | Rust | Observable differences | Verdict |
|---|---|---|---|---|---|
| Wrap action in a transaction | `DB::transaction(fn)`; the exception propagates and rolls back. | `db.Transaction(ctx, func(ctx context.Context) error)`, `db.TransactionValue`, `db.TransactionWithAttempts` (database.md:669-731) | `db::transaction(async \|tx\| {...}).await`, `transaction_with_attempts` (database.md:722-771) | none | COMMON |
| Run code after commit | `DB::afterCommit(fn)`: runs now if there is no transaction, is discarded on rollback, waits for the outermost commit. | `db.AfterCommit(ctx, func(ctx context.Context) error)`, same rules (database.md:733-767) | `db::after_commit(async move \|\| {...})`, same rules (database.md:805-830) | none | COMMON |
| Job dispatched in a transaction waits for commit | `->afterCommit()` per dispatch (`config/queue.php` has `after_commit => false`) | Automatic for `queue.Dispatch(ctx, …)` with the transaction ctx (queues.md:467-487) | Automatic for `.dispatch().await` (queues.md:491-512) | none | COMMON |
| `dispatchSync` inside a transaction | Runs now and sees uncommitted rows | `queue.DispatchSync` runs now (queues.md:488-498) | `.dispatch_sync()` runs now (queues.md:517-523) | none | COMMON |
| Non-queued notification after commit | `DB::afterCommit(fn () => Notification::send(..))` | `notification.Send` does **not** wait (notifications.md:233), so wrap it: `db.AfterCommit(ctx, func(ctx) error { return notification.Send(ctx, n, to) })` | `notification::to(&u).send(n)` does not wait (laravel-rust-notifications `notification.rs:524-537`), so wrap it in `db::after_commit` | none once wrapped | COMMON (the generator emits the wrap) |
| Queued notification after commit | `$this->afterCommit()` | `notification.Queue(ctx, …)` waits (notifications.md:233) | `.queue(n)` waits (notifications.md:214) | none | COMMON |
| A held callback fails after commit | The exception propagates. The request fails (500); the command or job fails. | `db.Transaction` **reports** the error as `*db.AfterCommitError` and **returns nil** (database.md:765; events.md:432). The handler still succeeds. | `db::transaction` **returns** `AfterCommitError`; the data stays committed (events.md:371) | Go turns a failure into a success | **BRIDGE-IN-GO** |

**BRIDGE-IN-GO `hl.AfterCommit`.**
- **Design:** generated code calls `hl.AfterCommit(ctx, &errs, fn)` instead of `db.AfterCommit` directly. It wraps `fn` so that any error is stored in `*errs` as well as returned. `hl.Transaction(ctx, fn)` calls `db.Transaction(ctx, …)`; when that returns nil it returns the first stored error, so the caller fails as PHP does.
- **Jobs and listeners whose work waits for commit:** the same capture is done inside the generated listener and job wrappers (see item 3). There is no other hook, because `Dispatch` returns nil while the transaction is open.
- **APIs:** `db.Transaction`, `db.AfterCommit`, `errors.Join`.
- **Test:** a generated feature test whose notify step uses a notification that returns an error from `Messages` (or a failing `notificationtest` fake). Assert that the HTTP status is 500 (as in PHP) and that the record is committed.

Rust needs no bridge: propagate `AfterCommitError` with `?`.

---

## 2. Queues and jobs

**What Highlevel's PHP needs:**
- The job class: `class X implements ShouldQueue { use Queueable; public int $tries = retries+1; public int $timeout; }`. `onQueue(..)` is set in the constructor. Model parameters are constructor properties; `SerializesModels` comes through `Queueable`.
- Dispatch: `Job::dispatch(args)`, with `->delay(now()->addSeconds(n))` and `->afterCommit()` where needed, or `Job::dispatchSync(args)`.
- The worker is `queue:work` on the database driver (`.env` `QUEUE_CONNECTION=database`).

| Need | PHP | Go | Rust | Observable differences | Verdict |
|---|---|---|---|---|---|
| Define a job | Class with `handle()` | Struct with `Handle(ctx context.Context) error`, listed in `jobs.All` (queues.md:64) | `#[derive(Queueable)] struct X {..}` plus `#[job(..)] impl X { async fn handle(self) -> laravel::Result<()> }`, discovered automatically (queues.md:321-445) | none | COMMON |
| Async dispatch | `X::dispatch(a)` | `queue.Dispatch(ctx, jobs.X{..}) (JobID, error)` (queues.md:434) | `X{..}.dispatch().await?` (queues.md:465) | none | COMMON |
| Delay | `->delay(now()->addSeconds(n))` | `queue.Delay(d).Dispatch(ctx, j)`, `queue.DelayUntil(t)` on the app clock (queues.md:447-459) | `.dispatch().delay(n.seconds())` (queues.md:480) | none | COMMON |
| Sync dispatch | `X::dispatchSync(a)` | `queue.DispatchSync(ctx, j) error` (queues.md:492-495) | `.dispatch_sync().await?` (queues.md:517-523) | none | COMMON |
| Queue name | `$this->onQueue('q')` | `JobOptions() queue.Options{Queue: "q"}` or `queue.OnQueue("q")` (queues.md:580) | `#[job(queue = "q")]` or `.on_queue()` (queues.md:489) | none | COMMON |
| Tries | `$tries = retries+1`; backoff 0 | `Tries` (default 1); `Backoff` defaults to no delay (queues.md:578-588) | `#[job(tries = n, backoff = [..])]` (queues.md:587-626) | none | COMMON |
| Timeout | `$timeout`; worker default 60 s | `Timeout` (default 60 s; ends the ctx) | `#[job(timeout = ..)]` | Go cannot kill a goroutine; the ctx is cancelled (queues.md:592) | COMMON (cooperative cancellation is enough for generated code, which passes ctx) |
| Model argument whose row is gone | `SerializesModels` throws ModelNotFound and the **job fails** | Default **deletes** the job (queues.md:340). Set `JobOptions(){FailWhenMissingModels: true}` (queues.md:344-348). | Default deletes. Set `#[job(fail_when_missing_models)]` (queues.md:407-410). | Differs unless set | COMMON when the generator always sets the option |
| Job identity (name) | Payload `displayName`/`job` = class FQCN; Highlevel's test recorder maps `resolveName()` to the entry name | Name defaults to `app/jobs.X`; `JobName() string` overrides it (queues.md:387-390) | Defaults to `app::jobs::X`; `#[job(name = "..")]` overrides it (queues.md:421-424) | Names differ by default | COMMON when the generator pins every job's name to the Highlevel entry name, or to the PHP FQCN string for byte-equal `failed_jobs` lookups |
| Worker | `php artisan queue:work --queue= --tries= --timeout= --stop-when-empty` | `./app queue:work [conn] --queue --concurrency --sleep --max-jobs --max-time --stop-when-empty` (queues.md:1136-1187) | `./app queue:work --queue=..` (queues.md:74) | Flag sets differ slightly; `--stop-when-empty` exists in all three | COMMON |
| Failed jobs commands | `queue:failed/retry/forget/flush` | Same names | Same names | none | COMMON |
| `jobs` table | `id, queue, payload longText, attempts unsignedSmallInteger, reserved_at/available_at/created_at` as **unix ints** (e2e3 migration) | `queue.CreateTables(ctx)` (queue/migration.go): same columns, but `reserved_at`/`available_at`/`created_at` are **timestamps** | `laravel::queue::tables!()`: same shape as Go (queues.md:135) | Column types and payload format differ | **NARROW**: a payload is a PHP-serialized object or a Go/Rust JSON struct. No bridge can make a Go worker read PHP payloads (or the reverse) without rewriting the port's queue driver. Conformance must observe job name, arguments and effects, not `jobs` rows. |
| `failed_jobs` table | `uuid, connection, queue, payload, exception, failed_at` | `job_id(36), connection, queue, payload, error, failed_at` | Same as Go | `uuid`→`job_id`, `exception`→`error` | NARROW, same reason (the row is a by-product of the queue driver). Conformance compares counts and the job name only. |
| Job events | `JobProcessing`, `JobProcessed`, `JobFailed` (fired by sync too) | `queue.JobProcessed`, `queue.JobFailed` only, and not for sync/`DispatchSync` (queues.md:1308-1376). No "processing" event. | `JobProcessed`/`JobFailed` | No before-event, and none on sync | See item 11 (recorder bridge via job middleware) |
| UUID consumed per push | Each push calls `Str::uuid()` for the payload `uuid` (vendor `Queue.php:180,319`) | No | No | Matters only for uuid sequences in tests | Handled by the item 6/11 sequence bridge |

Notes:
- PHP `Job::dispatch()` without `afterCommit()`, run on the sync connection inside a transaction, executes immediately inside it. This is relevant to listeners (item 3).
- Go and Rust test clients default to the `sync` connection (Go `tests.New` Env, `QUEUE_CONNECTION=sync`; Rust queues.md:105), as PHP's phpunit.xml does.

---

## 3. Events, listeners, queued listeners, model lifecycle events

**What Highlevel's PHP needs:**
- An observer method `created|updated|deleted(Model $record)` calls `EventName::dispatch($record)`.
- An event class uses `Dispatchable, SerializesModels` with `__construct(public Model $record)`.
- A listener is a **sync** class whose `handle()` calls `Job::dispatch($event->record)` or `Job::dispatchSync(...)`, without `afterCommit()`. It is registered with `Event::listen` in `HighlevelServiceProvider`.
- PHP observers and listeners therefore run **inside** the action's transaction, at the moment of the write.

| Need | PHP | Go | Rust | Observable differences | Verdict |
|---|---|---|---|---|---|
| Model lifecycle hook | Observer; runs synchronously inside the transaction | `model.Created[M]`, `model.Updated[M]` (`e.Changes`, `e.Changed(col)`), `model.Deleted[M]` after single-model writes (models.md:1279-1314) | `laravel::model::{Created, Updated, Deleted}<M>`, with `event.changes` on Updated (models.md:1581-1609) | Go and Rust listeners **wait for commit and are skipped on rollback** (models.md:1309, models.md:1600). PHP runs them at once, and the listener's own failure rolls the action back. | **BRIDGE-IN-GO**, **BRIDGE-IN-RUST** |
| Domain event plus listener | `Event::dispatch`; listener is sync | `event.Dispatch(ctx, ev)`; `laravel.Listen(fn)` waits for commit (events.md:390) | `#[derive(Event)]`, `#[listener] async fn(event: Event<T>)`; waits for commit (events.md:330) | Same as above | Same bridge |
| Run at dispatch time | (default) | `laravel.ListenAtDispatch(fn)` (events.md:439-461), or an event `AtDispatch() bool` method (events.md:468) | `#[listener(at_dispatch)]` (events.md:376-385), `#[event(at_dispatch)]` | none once used | (this is the bridge) |
| Queued listener | Not generated by Highlevel; listeners dispatch jobs | `laravel.ListenQueued(fn)` (events.md:252) | `#[listener(queued, ..)]`; the event must derive `Queueable` and cannot subscribe to `Deleted` | n/a | COMMON (unused) |
| Bulk writes and muting | Observers are skipped on query-builder bulk writes; `Model::withoutEvents` | Bulk writes skip events; `event.Muted(ctx)` | `quietly()`, `model::without_events` | none | COMMON |
| Changed columns on update | `$record->wasChanged()`, `getChanges()` (not used by the generator) | `e.Changes` | `event.changes` | n/a | COMMON |

**BRIDGE-IN-GO and BRIDGE-IN-RUST: "observer" listeners.**
- **Design.** For each Highlevel `event` on `created|updated|deleted`:
  - Go: generate a function `func OnOrderCreated(ctx context.Context, e model.Created[models.Order]) error`, registered with `laravel.ListenAtDispatch`. It builds the Highlevel event struct (`events.OrderPlaced{Record: e.Model}`) and dispatches it with `event.Dispatch(ctx, ev)`. The generated event type has `func (OrderPlaced) AtDispatch() bool { return true }`, so its listeners also run inside the transaction, as PHP's sync listeners do.
  - Rust: generate `#[listener(at_dispatch)] async fn on_order_created(event: Event<Created<Order>>)` and mark the domain event `#[event(at_dispatch)]`.
  - Each generated listener body dispatches the job with the transaction ctx (Go `queue.Dispatch(ctx, …)`, Rust `.dispatch()`), so the push waits for commit. That matches PHP on the production database queue, where the jobs-row insert belongs to the same transaction.
- **Sync-queue timing.** One gap remains: on the **sync** connection, PHP runs a listener's `Job::dispatch()` inside the transaction, while Go and Rust run it after commit. The cheapest fix is on the PHP side: have `php.rs` `listener()` emit `->afterCommit()` as the steps already do. That matches the spec sentence "a job a step starts … wait[s] for the commit" and makes all three ports identical, with no further bridge.
- **APIs.**
  - Go: `laravel.ListenAtDispatch`, `model.Created/Updated/Deleted`, `event.Dispatch`, `AtDispatch()`, `queue.Dispatch`.
  - Rust: `#[listener(at_dispatch)]`, `#[event(at_dispatch)]`, `laravel::model::{Created,Updated,Deleted}`, `.dispatch()`.
- **Test.** A generated feature test:
  1. Make an action that creates a record and then fails in a later step. Assert that the job is **not** pushed (`queuetest.AssertNothingPushed` / `queue::fake().assert_nothing_pushed()`).
  2. Make a listener whose job dispatch errors. Assert that the action rolls back (`AssertDatabaseCount`/`assert_database_count`).
  3. Run the same scenario against PHP for parity.

**`check` rule (all three ports; not a narrowing).** An async job with a model argument fired from a `deleted` event cannot work in any port:
- PHP: ModelNotFound, so the job fails. On the sync queue it throws inside the transaction and rolls the delete back.
- Go and Rust: the model is missing, so the job is deleted or failed.
- Rust: a queued listener on `Deleted` is refused at compile time.

Highlevel's `check` should refuse a `deleted`-event job that takes the record, or require it to take plain values (id and fields) instead.

---

## 4. Notifications

**What Highlevel's PHP needs:**
- `via()` returns `['mail', 'database']`.
- `toMail()` returns `(new MailMessage)->subject(..)->line(..)->action(text, url)`.
- `toArray()` returns the data keys plus `'notice' => [title, body, url, tone]`. The default url is `route(recordPage, $this->param, false)`.
- The `notifications` table (`2026_01_01_000000_highlevel_notifications.php`): `uuid id primary, string type, morphs notifiable, text data, timestamp read_at nullable, timestamps`.
- The bell endpoints come from `src/gen/kit/NotificationsController.php`:
  - `index`: `cursorPaginate(20)`, newest first, `?unread`. Returns `{items:[{id,title,body,url,tone,read,at}], next, unread}`.
  - `update`: `{read: bool}` calls `markAsRead`/`markAsUnread`.
  - `readAll` sets `read_at = now()`.
  - `destroy`.
  - Routes: `patch _notifications` and `patch _notifications/{notification}`.
- `Inertia::share('notifications', fn () => user ? ['url' => route('highlevel.notifications.index', [], false), 'unread' => unreadNotifications()->count()] : null)`.
- Mail uses `MAIL_MAILER=log`.

| Need | PHP | Go | Rust | Observable differences | Verdict |
|---|---|---|---|---|---|
| Send to recipients | `Notification::send($to, new X(..))` | `notification.Send/Queue/SendAll/QueueAll(ctx, n, notifiables...)` (notifications.md:177-215) | `notification::to(&u).send(n)` / `.queue(n)` (notifications.md:154-204) | none | COMMON |
| Queued notification | `implements ShouldQueue` plus `afterCommit()`. **One `SendQueuedNotifications` job per recipient per channel**, whose `displayName()` is the notification class (vendor `SendQueuedNotifications.php:158`). | `notification.Queue` (jobs per notifiable) | `.queue(n)` | Jobs seen on the queue differ in number and name | Harmless if conformance ignores framework jobs (see the item 11 note) |
| Mail channel | `toMail` | `Messages(n *models.User) (notification.Messages, error)` returns `{Mail: mailable}`; the notifiable needs `MailAddress() mail.Address` (notifications.md:52-156) | `#[notification] impl X { fn mail(&self, user: &User) -> impl Mailable }`; `mail_address()` (notifications.md:45-129) | none | COMMON |
| **Database channel** | `DatabaseChannel` inserts `{id: notification uuid, type: get_class(n), notifiable_type, notifiable_id, data: json, read_at: null}` (vendor `DatabaseChannel.php:30-43`) | **Not found.** The channels are mail, SMS and Slack, plus custom ones through `notification.NewChannel(name, Notifiable.Route, send)` (notifications.md:321-355) | **Not found.** The channels are mail, SMS and Slack, plus custom ones through `#[notification::channel(name = "..")]` (notifications.md:324-354) | No rows, so no bell | **BRIDGE-IN-GO**, **BRIDGE-IN-RUST** |
| Reading and marking read | `$user->notifications()`, `unreadNotifications()`, `markAsRead/markAsUnread`, `DatabaseNotification` model | Not found | Not found | — | Part of the same bridge |
| Mail look | `MailMessage`: greeting "Hello!", lines, button, "Regards,\nAPP_NAME", subcopy "If you're having trouble clicking…" | No line/action builder. `mail.Message{Subject, View, Data, Text, HTML}` plus view components `mail::layout`, `mail::button` (mail.md) | No line/action builder. `#[derive(Mailable)] #[mail(subject=..)]` renders `resources/views/mail/<kebab>.html` with `mail.button(label, url)` | Different HTML and text bodies | **BRIDGE-IN-GO**, **BRIDGE-IN-RUST** |
| Log mailer | `MAIL_MAILER=log` writes the whole MIME message to `storage/logs/laravel.log` | Default `log`: from, to, subject and text at info; HTML at debug (mail.md:41-58) | Same (mail.md:43-60) | Log line format differs | COMMON in kind. Conformance must read mail through the test fakes, not the log. |
| Mail fake | `Mail::fake()`/`Notification::fake()` | `mailtest.New`, `notificationtest.New` (records instead of sending: AssertSentTo, `Sent[T].Queued`) (notifications.md:387-426) | `mail::fake()`, `notification::fake()` (notifications.md:365-383) | Port fakes skip the channels, so they write no database rows | See item 11 |

**BRIDGE-IN-GO and BRIDGE-IN-RUST: database channel, bell and `HasNotifications`.**

*Migration.* The generator writes the same `notifications` migration in the port's schema API:
- Columns: `uuid id pk, string type, string notifiable_type, bigint notifiable_id, index(notifiable_type, notifiable_id), text data, timestamp read_at null, timestamps`.

*Channel.*
- Go: `var Database = notification.NewChannel("database", Notifiable.NotificationKey, send)`, registered in `bootstrap.Options` with `NotificationChannels: []notification.Channel{hl.Database}`.
- Rust: `#[notification::channel(name = "database")] impl Database { async fn send(route, message) -> Result }`.
- The notification's `Messages` / `#[notification]` impl returns the channel message: a struct with `Type` (the PHP FQCN string, e.g. `App\Domains\Sales\Notifications\OrderShipped`), `Data` (the `toArray` map with `notice`) and the notification id.

*send() inserts one row:*
- `id`: `hl.UUID(ctx)`, one per notifiable, consumed at the moment PHP's `NotificationSender` calls `Str::uuid()` (vendor `NotificationSender.php:117,232`).
- `type`: the PHP FQCN string.
- `notifiable_type`: PHP's morph class, e.g. `App\Models\User`. Highlevel knows it.
- `notifiable_id`, `read_at`: null; `created_at`/`updated_at` from the app clock (`date.Now(ctx)` / `laravel::now()`).
- `data` is encoded with a generated **PHP-compatible JSON encoder**. PHP encodes the `array` cast with `json_encode($v, 0)`, which escapes `/` as `\/` and non-ASCII as `\uXXXX` (vendor `Eloquent/Casts/Json.php:24-28`). Go's `encoding/json` escapes `<>&`; serde does neither. The bridge writes `hl.PHPJSON(v)` so the stored text is byte-equal.
  - Go: build on `json.Encoder` with `SetEscapeHTML(false)`, then post-process `/` and runes above 0x7F into `\uXXXX`, with UTF-16 surrogate pairs.
  - Rust: a `serde_json::ser::Formatter` impl with a custom `write_string_fragment`.

*Read API.* `hl.Notifications(ctx, user)` and `hl.MarkRead/MarkUnread/ReadAll/Delete` as plain query-builder calls on the `notifications` table:
- Go: `db.Table("notifications")…` or a generated `models.DatabaseNotification` with `model.Query[...]`.
- Rust: a generated `#[derive(Model)]`.

*Bell controller.* Port `NotificationsController.php` one-to-one: the same routes, names (`highlevel.notifications.index`, …) and JSON shape.
- Cursor pagination: Go `model.Query[...]().Latest("created_at").CursorPaginate(...)` if present, otherwise hand-rolled with the same opaque-cursor format. The `next` cursor **format** differs between ports unless the generator also hand-rolls PHP's base64 JSON cursor. Recommend hand-rolling it: base64url of `{"created_at":..,"id":..,"_pointsToNextItems":true}`.
- The `Inertia::share` "notifications" entry is in item 8.

*Tests.*
- Generated feature tests post the action and then `AssertDatabaseHas("notifications", {type, notifiable_id, read_at: nil})`.
- Then GET `/_notifications` and compare the JSON with a golden file produced by the PHP app for the same seed (ids come from the uuid sequence, times from the held clock).
- Round-trip `PATCH` read and unread.
- Unit-test `hl.PHPJSON` against fixtures produced by PHP `json_encode` (slashes, emoji, `é`, nested arrays, integer vs float `1.0`→`1.0`).

**BRIDGE-IN-GO and BRIDGE-IN-RUST: MailMessage look.**
- **Design:** a generated view `resources/views/mail/highlevel-notice.html` that reproduces Laravel's `notifications::email` markup: greeting, intro lines, a centred button with the action, outro lines, "Regards,<br>{{app name}}", and the subcopy with the raw URL. The text part mirrors Laravel's plain-text template.
  - Go: `mail.Message{Subject, View: "mail/highlevel-notice", Data: {...}}` with `mail::layout` and `mail::button`.
  - Rust: a `#[derive(Mailable)]` struct with `#[mail(subject = "{subject}")]` that renders the same view with `mail.button(label, url)`.
  - The generator turns `->line()` and `->action()` into a `lines_before` / `action` / `lines_after` data struct.
- **Test:** render the PHP notification with `(new X(..))->toMail($user)->render()` once and store it as a fixture. Assert in the ports that the rendered text body equals the fixture (`notificationtest` `Sent.Mail` text / `notification::fake()` rendered mail). Compare the text body only; HTML differs in CSS inlining.

---

## 5. Scheduling and console commands

**What Highlevel's PHP needs:**
- In the provider: `callAfterResolving(Schedule::class, fn ($schedule) => ...)`.
  - sync entries: `$schedule->call(fn () => Job::dispatchSync())`.
  - async entries: `$schedule->job(new Job)`.
  - Every entry: `->cron(expr)->name('highlevel:Job:i')->timezone(tz)`.
  - When requested: `->withoutOverlapping()` (overlap=skip) and `->onOneServer()` (servers=one).
  - Paused entries are emitted as comments.
- Commands: signature `'{sig} {--queue : ...}'`.
  - `--queue`: `Job::dispatch()` and `$this->info('X was handed to the queue.')`.
  - Otherwise: `Job::dispatchSync()` and `$this->info('X ran.')`.
  - Returns `self::SUCCESS`.

| Need | PHP | Go | Rust | Observable differences | Verdict |
|---|---|---|---|---|---|
| Where the schedule is defined | Provider callback | `func Schedule(ctx context.Context, s *schedule.Schedule)` in `commands/schedule.go` (scheduling.md:47) | `#[schedule::tasks] fn schedule(schedule: &mut Schedule)` (scheduling.md:35-43) | none | COMMON |
| Closure task | `$schedule->call(fn)` | `s.Call(name, func(ctx) error)` (scheduling.md:48) | `schedule.call(fn)` (scheduling.md:43) | Go requires a name | COMMON |
| Job task | `$schedule->job(new Job)` | `s.Job(jobs.X{})` (scheduling.md:111-120) | `schedule.job(X)` (scheduling.md:130-149) | none | COMMON |
| Cron expression | `->cron('…')` | `.Cron("…")` | `.cron("…")` | none | COMMON |
| Name | `->name(..)` | `.Name(..)` | `.name(..)` | none | COMMON |
| Without overlapping | `->withoutOverlapping()` (24 h lock) | `.WithoutOverlapping()` (scheduling.md:230) | `.without_overlapping()` | none | COMMON |
| One server | `->onOneServer()` (cache lock) | `.OnOneRunner()` (cache lock, `.UseCache`) | `.on_one_runner()` | Name only | COMMON |
| **Timezone** | `->timezone('Europe/Paris')` | **None**. Times are evaluated in UTC (scheduling.md:163, 214-228). | **None**. UTC only (scheduling.md:190, 249-260). | A daily-at-08:00 entry fires at a different instant | **BRIDGE-IN-GO**, **BRIDGE-IN-RUST** |
| Running | `schedule:run` from cron every minute; `schedule:work`; `schedule:list` | Same three commands (scheduling.md:131-154) | Same (scheduling.md:158-181) | none | COMMON |
| Command definition | Signature string | A type with `Name() string`, `Description() string`, `Flags(flags *flag.FlagSet)`, optional `Arguments() []laravel.Argument`, and `Run(ctx context.Context, c *console.Console) error`, listed in `commands.All` (console.md:70-141) | `#[command("name")] pub async fn f(#[arg(long)] queue: bool, console: &mut Console) -> laravel::Result<()>` (clap) (console.md:46-132) | Flag parsing: Go uses the `flag` package (`-queue` and `--queue` both work) | COMMON |
| Output | `$this->info()` writes **stdout** (plain when not a TTY) | `c.Info` goes to **stderr** with a marker; `c.Line` goes to stdout (console.md:212-231) | `console.info` goes to stderr; `console.line` goes to stdout (console.md:226-262) | The stream differs if `Info` is used | COMMON when the generator emits `c.Line("X ran.")` / `console.line(..)` |
| Exit code | `self::SUCCESS` = 0; an exception gives 1 | `nil` gives 0; an error gives 1 | `Ok` gives 0; `Err` gives 1 (console.md:170) | none | COMMON |
| Command test | `$this->artisan('x')->expectsOutput(..)->assertSuccessful()` | `client.Command("x").AssertSuccessful().AssertOutputContains(..)` | `app.command("x")` | none | COMMON |

**BRIDGE-IN-GO and BRIDGE-IN-RUST: timezone-aware cron.**
- **Design:** for each entry that has a `timezone`, the generator emits an every-minute task with a `when` predicate built on a small generated matcher.
  - Go: `s.Job(jobs.X{}).EveryMinute().When(hl.CronIn("0 8 * * *", "Europe/Paris"))`.
  - Rust: `schedule.job(X).every_minute().when(hl::cron_in("0 8 * * *", "Europe/Paris"))`.
  - The matcher converts the app clock to the zone (Go `date.Now(ctx).In(time.LoadLocation(tz))`; Rust `laravel::now().in_tz(tz)?`) and matches the five cron fields (minute, hour, day of month, month, day of week, with the usual `*`, `,`, `-`, `/`).
  - DST rules follow PHP's `CronExpression` with `timezone`: PHP evaluates the expression against local wall-clock time. A skipped wall-clock time never fires; a repeated wall-clock time fires twice (once per instance). The matcher does the same, because it tests local wall-clock fields each UTC minute.
  - `Name`, `WithoutOverlapping` and `OnOneRunner` chain on as usual. Entries without a timezone use `.Cron(expr)` directly.
  - `schedule:list` then shows "every minute" for zoned entries. That is a cosmetic difference; accept it.
- **APIs:** Go `schedule.Schedule.Job/Call`, `.EveryMinute()`, `.When(func(ctx) (bool, error))`, `date.Now`, `time.LoadLocation`. Rust `.every_minute()`, `.when(async || ..)`, `laravel::now().in_tz()`.
- **Test:** a table-driven unit test of the matcher over a DST transition (Europe/Paris on the last Sunday of March and October), with expected fire instants taken from PHP's `Schedule` via `CronExpression::isDue($dt, $tz)`. Then a feature test: travel to the instant, run `schedule:run` through `client.Command` / `app.command`, and assert that the job was pushed.

---

## 6. Services (cache, http, storage, uuid, random, log, strings, dates)

The function catalogue is in `src/stdlib.rs`. For each: the PHP mapping, then the ports.

| Need | PHP | Go | Rust | Observable differences | Verdict |
|---|---|---|---|---|---|
| `cache.get/put/forget` with TTL (seconds) | `Cache::get`, `Cache::put(k, v, secs)`, `Cache::forget`; `CACHE_STORE=database` | `cache.Get[T](ctx, k) (T, bool, error)`, `cache.Put(ctx, k, v, ttl time.Duration)`, `cache.Forget` (cache.md:173-285). Default store is `memory` when unset (cache.md:69); database writes join the transaction. | `cache::get::<T>(k).await -> Option<T>`, `cache::put(k, v, n.seconds())`, `cache::forget` (cache.md:51-67); default `memory` | Values are JSON in the ports and PHP-serialized in PHP, so cross-language sharing of the cache table is impossible. Each app reads only its own values. | COMMON once the generated `.env` sets `CACHE_STORE=database` |
| `http.get(url)` / `http.post(url, body)` | `Http::get(u)->body()`; `Http::withBody(b)->post(u)->body()` (default content type `application/json`) | `httpclient.Get(ctx, u)` then `res.Text()`; `httpclient.Body([]byte(b), "application/json").Post(ctx, u)` (http-client.md:51, 131) | `client::get(u).await?.text()`; `client::post(u).body(b, "application/json")` (http-client.md:45, 102-143) | The content type must be passed explicitly | COMMON (the generator passes `application/json`) |
| HTTP fake | `Http::fake(['*' => Http::response(text)])` or a callback | `httpclienttest.New(client).Respond(pattern, httpclienttest.Text/JSON/Status/AnswerFunc)`, `AssertSent` (http-client.md:670-699) | `client::fake().with(pattern, resp)`, `assert_sent_count` | none | COMMON |
| `storage.put/get/exists/delete` | `Storage::put/get/exists/delete`. `get` returns **null** when the file is missing. Local root is `storage/app/private`. | `storage.Put/Get/Exists/Delete(ctx, path)`. `Get` returns an **error** when missing, and has an 8 MiB default limit (`GetWithLimit`) (filesystem.md:190-251). Root is `storage/app/private` (filesystem.md:37). | `storage::put/get/exists/delete`; `get` errors when missing (filesystem.md:187-222); same root | Missing file: null vs error. Size limit in Go. | COMMON through a wrapper: `hl.StorageGet` returns `(nil, nil)` on `fs.ErrNotExist` and uses `GetWithLimit` with a large limit. Rust maps NotFound to `None`. |
| Storage fake | `Storage::fake()` | `laraveltest.FakeDisk("local")`, then `client.Disk(name).AssertExists` (testing.md:941) | `storage::fake("local")?` (filesystem.md:499) | none | COMMON |
| Signed temporary URLs (Files.php) | `URL::temporarySignedRoute('highlevel.files', +60 min)` plus the `signed` middleware | `storage.TemporaryURL` (filesystem.md) | Temporary URLs (filesystem.md "temporary-urls") | The URL query format differs (`expires` & `signature`) | COMMON in behaviour. The URL text differs, and conformance should follow the link rather than compare it. |
| `str.uuid()` | `(string) Str::uuid()` (v4); `Str::createUuidsUsingSequence` in tests | `str.UUID()` v4, `crypto/rand`, **no hook** (str/random.go) | `str::uuid() -> Uuid` v4 (strings.md:164), getrandom, **no hook** (core `str/random.rs`) | Not deterministic in tests | **BRIDGE-IN-GO**, **BRIDGE-IN-RUST** (plus BRIDGE-IN-PHP, see below) |
| `str.random(n)` | `Str::random(n)`; `createRandomStringsUsing` | `str.Random(n)`, no hook | `str::random(n)` (strings.md:162), no hook | Same | Same bridge |
| `str.upper/lower/trim/length/contains/replace` | `Str::upper`, `mb_strlen`, … | `strings` / `str` | `Str` trait | none for these | COMMON |
| `str.title` | `Str::title` (mb, **lowercases the rest**: "hELLO" becomes "Hello") | `str.Title` does **not** lowercase the rest (str/str.go:35; strings.md:55) | `.title()` lowercases the rest (core `str/case.rs:63-76`) | Go differs | **BRIDGE-IN-GO**: `hl.Title(s) = str.Title(strings.ToLower(s))`. Test it against `Str::title` fixtures, including `ß`, `İ` and apostrophes. |
| `str.slug` | `Str::slug` **transliterates** ("Café" becomes `cafe`) | `str.Slug` keeps accents (`café`); use `str.Slug(str.ASCII(s))` (strings.md:60-64) | `.slug()` keeps accents (strings.md:53-57); use `.ascii().slug()` | Accented input | **BRIDGE-IN-GO**, **BRIDGE-IN-RUST**: the generator emits the ASCII-first form. Test it against `Str::slug` fixtures (German umlauts: PHP's `ascii()` uses voku/portable-ascii with language `en`, so "ü" becomes "u", not "ue"; verify each fixture). |
| `str.limit(s, n)` | `Str::limit` counts **display width** (`mb_strwidth`; CJK and emoji count 2), then rtrims and adds "..." | `str.Limit` counts runes, then rtrims (str/text.go:228-235) | `.limit(n)` counts chars, then rtrims (core `str/text.rs:3-8`) | Wide characters | **BRIDGE-IN-GO**, **BRIDGE-IN-RUST**: `hl.Limit` with an East-Asian-width table equal to `mb_strwidth` (U+1100–115F, U+2E80–A4CF, AC00–D7A3, F900–FAFF, FE30–FE4F, FF00–FF60, FFE0–FFE6, 20000–3FFFD count 2). Test with PHP fixtures. |
| `date.now/today/add_days/diff_days` | `now()`, `today()`, `Carbon::parse()->addDays()`, `diffInDays` (Carbon 3: `diffInDays($date = null, bool $absolute = false): float`, so signed and fractional; vendor `Carbon/Traits/Difference.php:286`) | `date.Now(ctx)`, `date.Today`, `t.AddDate`, `date.DiffInDays` (time.md:35-176) | `laravel::now()`, `laravel::time::today()`, jiff spans (time.md:34-137) | `diffInDays` sign and fraction semantics; the app timezone (PHP `config('app.timezone')` vs the port's UTC) | COMMON through `hl.DiffInDays` returning PHP's value (generate it with Carbon 3 semantics, fixture-tested). Keep the app timezone UTC in PHP (the default). |
| `date.format(d, fmt)` | `->format()` with **PHP letters** (`Y-m-d H:i`, `D, d M Y`, `jS F`) | Go layouts (`2006-01-02`) | `strftime` `%Y-%m-%d` (time.md:60-73) | Format language | **BRIDGE-IN-GO**, **BRIDGE-IN-RUST**: `hl.FormatPHP(t, "Y-m-d")` translates PHP letters at runtime (d D j l N S w z W F m M n t L o Y y a A g G h H i s u v e T P O U, with `\` escapes). English names only, matching PHP's `format()` (not `translatedFormat`). Test against a fixture table produced by PHP. |
| `log.info/warning/error` | `Log::info(..)` to `storage/logs/laravel.log` (stack/single) | `slog`; `LOG_CHANNEL` default `stderr` (logging.md:33-43) | `tracing`; same env (logging.md:33-43) | Destination and line format | COMMON in kind. Set `LOG_CHANNEL=stderr` or `daily` per port. Conformance must not compare log bytes. |
| `mail.send(to, subject, body)` | `Mail::raw(body, fn ($m) => $m->to()->subject())` | `mail.To(addr).Send(ctx, mail.Message{Subject, Text})` | `mail::to(addr).send(..)` with a text body | none | COMMON |
| Native functions | `App\Highlevel\Native` with `pretend()`/`forget()`; bodies in `highlevel/native/<name>.php` | Hand-written Go in `highlevel/native/<name>.go`, behind the same `hl.Native` pretend switch | Same in Rust | Bodies are written per language by the user | COMMON (the user supplies a body per port) |

**BRIDGE-IN-GO, BRIDGE-IN-RUST and BRIDGE-IN-PHP: deterministic ids.**
- **Problem.** PHP's `Str::createUuidsUsingSequence` and `createRandomStringsUsing` are **global**, so framework calls consume from the same sequence:
  - each queue push (payload `uuid`, vendor `Queue.php:180, 319`);
  - each notification id;
  - session ids, CSRF tokens and file names (`Str::random(40)`).
  
  The value a user's `str.uuid()` step gets therefore depends on framework internals that differ by port.
- **Design.** Move the hook out of `Str` in **all three** ports. Highlevel's generated code calls `Highlevel\Ids::uuid()` / `::random($n)` (PHP), `hl.UUID(ctx)` / `hl.Random(ctx, n)` (Go) and `hl::uuid()` / `hl::random(n)` (Rust).
  - By default each delegates to the port's own function (`Str::uuid`, `str.UUID`, `str::uuid`).
  - In tests each takes a sequence from the test base: `pretendUuids` / `pretendRandom`.
  - The same ids are used for the database-notification `id` (item 4) and the `Files` path names, so those match too.
  - Framework-internal ids (queue payload, session) stay random. They are never observed.
  - Scope: Go stores the sequence in an app service (services.md), so parallel tests don't share it. Rust uses a `task_local!` or the test `Application`'s container.
- **Test.** The same dry-run fixture (`00000000-0000-4000-8000-%012d`, `k7f2q9x4m1b8`…) runs in all three ports, and the ids written are asserted to be equal.

---

## 7. Clock: can a running server hold the clock for an out-of-process conformance test?

| Need | PHP | Go | Rust | Observable differences | Verdict |
|---|---|---|---|---|---|
| Hold "now" at a fixed instant for HTTP, queue:work and schedule:run processes | No built-in env switch. `Carbon::setTestNow($t)` (Date facade) affects `now()`, Eloquent timestamps, `InteractsWithTime` (queue `available_at`, cache TTL) and signed URLs. | **No public API.** `date.Now(ctx)` = `scope.ClockOf(ctx, "date.Now").Now()` (date/now.go). `scope.Clock{stopped atomic.Pointer[time.Time]}` with `StopAt`/`Run` (internal/scope/clock.go). The app keeps it in the unexported field `clock scope.Clock` (laravel.go:418-419). `internal/` cannot be imported, and `laravel.Options` has no clock field. Only `laraveltest.Client.TravelTo/Travel/Freeze/FreezeSecond/TravelBack/Now` can stop it (laraveltest/clock.go; testing.md:1057). | **Yes, through public API.** `laravel::now()` reads `Context::expect().clock().now()` (core `clock.rs`). `Application::travel_to(&self, impl Into<Timestamp>)`, `travel`, `freeze_time`, `freeze_second` and `travel_back` are public inherent methods (laravel-rust `src/testing.rs:90-170`). `pub mod testing` is unconditional (lib.rs:130, doc-hidden only). `app::create()` returns `Application`, with `Application::run(self) -> ExitCode` (foundation/console.rs:44) and `serve` (console.rs:192). | Go needs a harness | **BRIDGE-IN-PHP** (small), **BRIDGE-IN-RUST** (trivial), **BRIDGE-IN-GO** (harness) |

**BRIDGE-IN-PHP.**
- **Design:** `app/Highlevel/HeldClock.php`, a provider registered only when `APP_ENV !== 'production'`. In `register()`: `if ($at = env('HIGHLEVEL_NOW')) { Carbon::setTestNow(Carbon::parse($at)); CarbonImmutable::setTestNow(Carbon::parse($at)); }`.
- **What it covers:** HTTP (php-fpm or `artisan serve`), `queue:work` (each job uses Carbon) and `schedule:run`. Each process reads the env var.
- **What it misses:** PHP's native `time()` and `microtime()` used by a few framework internals, such as the session `last_activity` integer and rate-limiter `availableAt`. Laravel's `InteractsWithTime::currentTime()` uses `Carbon::now()->getTimestamp()`. Check the specific uses during conformance; they are not observed by Highlevel output.
- **Test:** boot with `HIGHLEVEL_NOW=2026-01-15T09:00:00Z`, create a record over HTTP and assert that `created_at` equals the held instant.

**BRIDGE-IN-RUST.**
- **Design:** generated `src/main.rs`:
  ```rust
  fn main() -> std::process::ExitCode {
      let app = app::create();          // or app::configure() as the kit does; must return Application
      if let Ok(at) = std::env::var("HIGHLEVEL_NOW") {
          app.travel_to(at.parse::<laravel::time::Timestamp>().expect("HIGHLEVEL_NOW"));
      }
      app.run()
  }
  ```
  This holds the clock for `serve`, `queue:work` and `schedule:run`, because every subcommand goes through `run()`.
- **Caveats:**
  - `travel_to` lives in a `#[doc(hidden)]` module, so it is not a stability promise. Pin the crate version.
  - The rust-react kit's `main.rs` is `app::configure().run()`. Confirm that `configure()` returns an `Application` that has these methods. `travel_to` is defined on `Application` in `src/testing.rs`.
- **Test:** the same as PHP.

**BRIDGE-IN-GO.**
- **Design:** a generated conformance host `highlevel/conformance/serve_test.go` behind `//go:build highlevel_conformance`, run as `go test -tags highlevel_conformance -run TestServe -timeout 0 ./highlevel/conformance`. Its steps:
  1. `client := laraveltest.New(t, bootstrap.Options(), laraveltest.Env{"DB_…": real DB, "QUEUE_CONNECTION": "database", "CACHE_STORE": "database", "SESSION_DRIVER": "database", "MAIL_MAILER": "log"})`. Do **not** pass `laraveltest.RefreshDatabase`.
  2. `client.TravelTo(parse(os.Getenv("HIGHLEVEL_NOW")))`.
  3. `http.Serve(listener, relay)`, where `relay` builds a `*http.Request` copy and calls `client.NewBrowser().WithoutRedirects().Do(req)` (webtest/webtest.go:376). It writes `res.Status`, `res.Header` and `res.Body` back.
  4. A control endpoint (`POST /__highlevel/command {args}`) runs `client.Command(args...)` for `queue:work --stop-when-empty` and `schedule:run`. Both share the app and its held clock.
- **Caveats:**
  - Responses are buffered: no streaming, and SSE/WebSocket are not relayed. CSV export streams are fine once buffered.
  - laraveltest applies test-environment defaults, such as `APP_ENV=testing`, so every default must be overridden explicitly in `Env`.
  - Cookies pass through, since the relay forwards headers verbatim. Check that the browser keeps no cookie jar of its own; otherwise create a fresh `client.NewBrowser()` per request.
- **Rejected alternative:** reflect plus `unsafe` on the unexported `App.clock` field after `laravel.New`. It is fragile and breaks on any refactor.
- **Test:** the same as PHP. In addition, check `schedule:run` through the control endpoint at a held instant that matches one cron entry, and assert that the job row exists.

---

## 8. Inertia

**What Highlevel's PHP needs:**
- `Inertia::render('highlevel/<seg>/<view>', ['record' => …, 'links' => [...route(...)...], 'forms' => […], 'data' => Inertia::defer(fn () => $this->blocks($request))])`.
- Partial reloads of `data` and JSON block endpoints.
- `Inertia::flash('toast', [...])`, read by `use-flash-toast` through `router.on('flash')`.
- Shared props: `name`, `auth.user`, `sidebarOpen` (cookie `sidebar_state`), and Highlevel's `notifications`.
- The appearance cookie goes to the Blade view (`HandleAppearance`). The root view is `app.blade.php`.
- The test sends `X-Inertia` and `X-Inertia-Version` from `app(HandleInertiaRequests::class)->version(...)`.
- Package versions: inertia-laravel ^3.0; @inertiajs/react ^3.0 (php-react) vs ^3.8 (go-react, rust-react).

| Need | PHP (inertia-laravel 3.x) | Go | Rust | Observable differences | Verdict |
|---|---|---|---|---|---|
| Render | `Inertia::render(c, props)` | `inertia.Render(c, inertia.Props{..})`, `inertia.RenderPage` (inertia.md:223) | `inertia::render("C", props!{..})` | none | COMMON |
| Deferred | `Inertia::defer(fn, group)` | `inertia.Defer(fn, group).Rescue()` (inertia.md:299-357) | `inertia::defer(async move \|\| ..)` (inertia.md:242-291) | none | COMMON |
| Partial reload | `X-Inertia-Partial-Data/Except/Component` | Same protocol; `ReloadOnly/ReloadExcept` in tests | Same; `reload_only/reload_except` (inertia.md:1009-1016) | none | COMMON |
| Lazy, optional, always, merge, once, scroll | Yes | `inertia.Lazy/Optional/Always/Merge/Once/Scroll` | Same names | none | COMMON |
| Flash | `Inertia::flash(k, v)` goes to the page's `flash` | `inertia.Flash(r, k, v)` (inertia.md:682-697) | `inertia::flash(k, v)?` (inertia.md:574-583) | none | COMMON |
| 302 to 303 after PUT/PATCH/DELETE | Yes | Yes (inertia.md:723) | Yes (inertia.md:628) | none | COMMON |
| Asset version | md5 of the Vite manifest (`parent::version`) | Hash of the Vite manifest; `Version` func (inertia.md:1009) | `fn version(&self)` (inertia.md:927) | Hash values differ by algorithm. Each app is consistent with itself. | COMMON (tests read the version from the app, as `PageTestCase` does) |
| SSR | `php artisan inertia:start-ssr`, port 13714 | `INERTIA_SSR=true`, 127.0.0.1:13714 | `INERTIA_SSR=true` (inertia.md:941) | none | COMMON |
| Root view | `app.blade.php`: `@vite([... pages/{component}.tsx])`, `<x-inertia::head>`, `<x-inertia::app/>`, dark-mode inline script, `class="{{ $appearance == 'dark' ? 'dark' : '' }}"` | `resources/views/app.html` with `{{.Head}} {{.Body}}`; per-response data through `inertia.ViewData(r, k, v)` (inertia.md:159-185) | `app.html` with `{{ inertia }} {{ inertia_head }}`; `.with_view_data(k, v)` (inertia.md:142-160) | Appearance class and inline script missing in the ports | **BRIDGE-IN-GO**, **BRIDGE-IN-RUST** (below) |
| **Shared props** | `HandleInertiaRequests::share`: `name`, `auth.user`, `sidebarOpen`, plus Highlevel's `notifications` (`Inertia::share` in the provider) | Kit `Share` func returns `name`, `status` only. `inertia.Middleware{Share: func(r *web.Request) (inertia.Props, error)}`. | Kit `share` returns `name`, `status` (inertia.md:88, 376-389) | `auth.user`, `sidebarOpen` and `notifications` are missing | **BRIDGE-IN-GO**, **BRIDGE-IN-RUST** |
| **Error pages** | php-react: no Inertia error page. A 404/500/403 on an Inertia visit returns Laravel's HTML error view (`withExceptions` only sets the JSON rule), which the Inertia client shows in its modal. Full page loads get the HTML view. | Kit sets `ErrorPage: "Error"`, so errors render the `pages/Error.tsx` component with `error{status,message}` (inertia.md:897-902). HTML error views `resources/views/errors/404.html`, `4xx.html` and `5xx.html` are supported (errors.md:386). | Kit `error_page() -> Some("Error")` (inertia.md:794-800). HTML views `errors/404.html` etc. (errors.md:342). | The drawn page differs | **BRIDGE-IN-GO**, **BRIDGE-IN-RUST** |
| Fallback 404 route | Laravel's 404 | Kit `route.Fallback` sends 404 through the error page | Kit `fallback` aborts with 404 | Same as above | Same bridge |

**BRIDGE-IN-GO and BRIDGE-IN-RUST: shared props and root view.**
- **Shared-props design.** The generated middleware share function returns exactly PHP's keys:
  - `name`: `APP_NAME`.
  - `auth.user`: Go `auth.User[models.User](r)`; Rust `request.user()` / `Auth<User>`. Serialise the user with **PHP's visible fields** (id, name, email, email_verified_at, two_factor_enabled when 2FA is on, created_at, updated_at, all ISO-8601 with microseconds `Y-m-d\TH:i:s.u\Z`, as Laravel's `serializeDate` writes them). Use a generated `hl.UserJSON(u)` so the timestamp format matches.
  - `sidebarOpen`: `!cookie || cookie == "true"` from the `sidebar_state` cookie, read **unencrypted**. PHP excepts `appearance` and `sidebar_state` from cookie encryption. Go and Rust cookie reads through the request cookie API must not decrypt these two cookies. If the ports encrypt cookies by default, the generator adds them to the port's "not encrypted" list.
  - `notifications`: `{url: "/_notifications", unread: count}` or `null`.
  - Dotted keys nest in Go and Rust as in PHP.
- **Root-view design.** Port `app.blade.php` to `app.html`: inline dark-mode script, background style, favicons, and the `dark` class from the `appearance` cookie through `inertia.ViewData(r, "appearance", v)` / `.with_view_data(..)`. A middleware that reads the cookie for every request is better: Go uses view sharing (`views.md` "sharing data with all views", if present); Rust shares data with every view (inertia.md:142 mentions it).
- **Test.** A page test acts as a user, GETs `/dashboard` with `X-Inertia`, and asserts the props `auth.user.email`, `sidebarOpen == true` and `notifications.unread == 0` (Go `AssertProp`; Rust page assertions). Then set the cookie `sidebar_state=false` and assert false. A golden-file comparison against the PHP JSON page object covers key order and date formats.

**BRIDGE-IN-GO and BRIDGE-IN-RUST: error pages.**
- **Design.** Leave the Inertia `ErrorPage` empty: Go omits `ErrorPage`; Rust's `error_page()` returns `None`. Generate `resources/views/errors/{401,402,403,404,419,429,500,503}.html` that copy Laravel's `minimal.blade.php` markup ("404 | Not Found" centred, with the same CSS). Drop `pages/Error.tsx` from the kit.
- **Test.** GET an unknown URL with and without `X-Inertia`, and assert status 404 and that the body contains `Not Found`, compared with the PHP snapshot.

---

## 9. Kit frontends

**What Highlevel's PHP needs.**
- `src/kit.rs` patches the php-react files `resources/css/app.css`, `components/app-sidebar.tsx`, `app-header.tsx`, `app-sidebar-header.tsx`, `layouts/app-layout.tsx`, `app.tsx`, `components/appearance-tabs.tsx`, `layouts/settings/layout.tsx`, `layouts/auth/auth-{card,simple,split}-layout.tsx` and `resources/views/app.blade.php`. If `app-sidebar.tsx` is missing, it tells the user to use the php-react kit.
- Generated TSX imports:
  - `@/components/ui/{button,input,dialog,dropdown-menu,select,skeleton,sidebar,navigation-menu}`
  - `@/hooks/use-appearance`, `@/hooks/use-mobile`, `@/hooks/use-current-url`
  - `@/lib/utils`, `@/types` (NavItem), `@/components/app-logo-icon`
  - Wayfinder actions, e.g. `@/actions/App/Domains/Sales/Http/Controllers/Web/OrderController`, used as `OrderController.index.url()`, `.create.url()`, `OverviewController.show.url()`.
- Its own library: format.ts, fields.tsx, data.ts, controls.tsx, charts.tsx, records.tsx, table.tsx, forms.tsx, page.tsx, notifications.tsx, appearance.tsx, header-nav.tsx, nav.tsx, modes.ts, brand.

**File counts.** php-react has 89 files under `resources/js`. go-react has 33. rust-react has 33, with the same list as go-react; its `app.tsx` adds a `laravel:restarted` reload listener, and `Welcome.tsx` and `welcome/terrain.*` differ.

**Shared files.** The 25 `components/ui/*` files other than `input-otp` are the same library; they differ only in prettier width. `hooks/use-flash-toast.ts` (the FlashToast type lives in `@/types/ui` in php-react, inline in go/rust), `hooks/use-mobile.tsx`, `lib/utils.ts` and `app.tsx` exist in all three. `app.tsx` contents differ (below).

**Exact list: in php-react, missing from both go-react and rust-react (60 files).**
- components (28): `alert-error, app-content, app-header, app-logo-icon, app-logo, app-shell, app-sidebar-header, app-sidebar, appearance-tabs, breadcrumbs, delete-user, heading, input-error, manage-passkeys, manage-two-factor, nav-footer, nav-main, nav-user, passkey-item, passkey-register, passkey-verify, password-input, text-link, two-factor-recovery-codes, two-factor-setup-modal, ui/input-otp, user-info, user-menu-content` (`.tsx`)
- hooks (6): `use-appearance.tsx, use-clipboard.ts, use-current-url.ts, use-initials.tsx, use-mobile-navigation.ts, use-two-factor-auth.ts`
- layouts (8): `app-layout.tsx, app/app-header-layout.tsx, app/app-sidebar-layout.tsx, auth-layout.tsx, auth/auth-card-layout.tsx, auth/auth-simple-layout.tsx, auth/auth-split-layout.tsx, settings/layout.tsx`
- pages (12): `auth/{confirm-password, forgot-password, login, register, reset-password, two-factor-challenge, verify-email}.tsx, dashboard.tsx, settings/{appearance, profile, security}.tsx, welcome.tsx`
- types (6): `auth.ts, global.d.ts, index.ts, navigation.ts, ui.ts, vite-env.d.ts`

**In go-react and rust-react only (4):** `pages/Error.tsx`, `pages/Welcome.tsx`, `welcome/terrain.ts`, `welcome/terrain.wgsl`.

| Need | PHP | Go | Rust | Observable differences | Verdict |
|---|---|---|---|---|---|
| App shell (sidebar and header layouts, nav, user menu, breadcrumbs, appearance) | Present | Missing (list above) | Missing | No shell, so Highlevel pages cannot compile or render | **BRIDGE-IN-GO**, **BRIDGE-IN-RUST** |
| `app.tsx` layout resolver | `createInertiaApp({ layout: welcome→null, auth/*→AuthLayout, settings/*→[AppLayout, SettingsLayout], default AppLayout; withApp: <Toaster/>; title: `${t} - ${appName}` })`, plus `initializeTheme()` | `import '../css/app.css'; createInertiaApp({ serverHead: true, progress: {color: '#F53003'} })` | The same, plus `laravel:restarted` | No layouts, title or theme | Same bridge |
| Route URLs in the frontend | **Wayfinder**: `@laravel/vite-plugin-wayfinder` (`formVariants: true`) in `vite.config.ts`; composer `laravel/wayfinder ^0.1.14`. The generated `resources/js/actions/**` and `resources/js/routes/**` (gitignored) expose `.url()`, `.form()`, `{url, method}`. | **Not found**: no Wayfinder, Ziggy or route-type generator in docs, source or vite config | **Not found** | Imports from `@/actions` and `@/routes` fail | **BRIDGE-IN-GO**, **BRIDGE-IN-RUST** |
| Auth pages and settings pages | Present (Fortify-backed) | Missing | Missing | — | Item 10 |
| Types (`@/types`) | Present | Missing | Missing | — | Same bridge |
| `@ui-sdk` components | Same set, plus `ui/input-otp` | Missing `input-otp` | Missing `input-otp` | 2FA challenge page needs it | Same bridge |

**BRIDGE-IN-GO and BRIDGE-IN-RUST: kit shell.**
- **Design.**
  - Highlevel embeds the 60 php-react files listed above, at the php-react version it targets, as **its own kit files**, exactly as it already embeds TSX library files. It writes them into go-react and rust-react apps, and then applies the same `kit.rs` patches. Because the patches then target identical files, `kit.rs` needs no port-specific logic.
  - It replaces `app.tsx` with the php-react version, keeping the rust `laravel:restarted` listener for Rust, and deletes `pages/Error.tsx` (item 8).
  - `pages/Welcome.tsx` becomes `pages/welcome.tsx`. Component names are lowercase in php-react, so the Go and Rust handlers render `"welcome"`.
  - `package.json` dependencies come from php-react: `@inertiajs/react` (pin one version across the three ports, ^3.8), `input-otp`, `@laravel/passkeys` (only if passkeys are kept), `lucide-react`, and `class-variance-authority` if it is not already present.
  - The `@/*` path alias in `tsconfig.json` and `vite.config.ts` stays the same as php-react's.
  - Pages that import passkey or two-factor components follow the item 10 decision.
- **Test.**
  - `npm run build` and `tsc --noEmit` in each generated app.
  - A Playwright smoke test (or Highlevel's page tests) that logs in and screenshots `/dashboard` and a generated record page in all three ports, with pixel or DOM-snapshot comparison against PHP.

**BRIDGE-IN-GO and BRIDGE-IN-RUST: Wayfinder-compatible route modules.**
- **Design.**
  - Highlevel already has the full route table: name, method, URI, controller and action. It generates `resources/js/actions/<PHP controller namespace path>/<Controller>.ts` and `resources/js/routes/<name segments>/index.ts` in the Go and Rust apps. It uses the **PHP** namespace paths (e.g. `@/actions/App/Domains/Sales/Http/Controllers/Web/OrderController`) so the generated TSX is byte-identical across ports.
  - It also writes `resources/js/wayfinder/index.ts` with the small runtime that Wayfinder exports: `queryParams`, `applyUrlDefaults`, and the `RouteDefinition`/`RouteFormDefinition` types.
  - Covered API: `fn(args?) → {url, method}`, `fn.url(args?, {query, mergeQuery})`, `fn.get/.post/.patch/.put/.delete(args?)`, `fn.form(args?) → {action, method}` (with a `_method` query for PATCH/PUT/DELETE, as Wayfinder's formVariants do), `fn.definition`, and argument shapes (scalar, array, object keyed by parameter name, model with `id`/route key). Kit routes (login, register, password.*, verification.*, two-factor.*, profile.*, security.*, appearance.*, logout, dashboard, home) are included so the 60 kit files compile.
  - These are generated at code-generation time, not by a Vite plugin, so no build-time PHP is needed. Optionally, add the same files to PHP and drop Wayfinder, so one generator serves all three ports. For PHP the plugin can stay.
- **APIs.** None in the ports; this is pure generated TypeScript. The ports' route registration (Go `route.Get(..).Name(..)`, Rust `route.get(..).name(..)`) must use the **same URIs and names** as PHP, which another part of the denominator covers.
- **Test.**
  - A generated vitest file asserts `OrderController.show.url(5) === '/orders/5'`, `.form()` shapes, and query merging.
  - In the PHP app, compare the generated modules with Wayfinder's own output for the same routes, using a snapshot diff of `url()` results over every route.

---

## 10. Auth back ends

**php-react with Fortify.**
- Views map to Inertia pages through `Fortify::loginView` etc.: `auth/login`, `auth/register`, `auth/forgot-password`, `auth/reset-password`, `auth/verify-email`, `auth/two-factor-challenge`, `auth/confirm-password`.
- Rate limiters: `login` keyed on `Str::transliterate(Str::lower(email)).'|'.ip` at 5/min, `two-factor` at 5/min, and passkeys.
- Settings routes: `profile.edit/update/destroy`, `security.edit` (with `RequirePassword`), `user-password.update` (`throttle:6,1`), `appearance.edit`, and `.well-known/passkey-endpoints`.
- Chisel features: email-verification, registration, 2fa, passkeys and password-confirmation, all on.
- Tables: `password_reset_tokens`, `sessions` (`last_activity` int), the users columns `two_factor_secret`, `two_factor_recovery_codes` and `two_factor_confirmed_at`, and a `passkeys` table.

| Need | PHP | Go | Rust | Observable differences | Verdict |
|---|---|---|---|---|---|
| Session guard | `web` guard, `auth` middleware | `auth.Session[models.User]{}`, `auth.Authenticate`, `auth.RedirectIfAuthenticated`, `auth.RedirectIntendedRoute` | `auth.session::<model::Users<User>>()`, `#[laravel::auth::page(login\|home\|reset_password\|verification_notice\|verify_email)]` (authentication.md:108-127) | none | COMMON |
| Login | Fortify `POST /login`, throttled, with remember and the 2FA redirect | `auth.Attempt(r, email, pw, remember)`, plus `rate` limiting (authentication.md:185-284) | `auth.attempt(&e, &p).remember(b).await?`, plus `rate_limit::check/hit/clear` (authentication.md:156-194) | No routes or pages in the kits | **BRIDGE-IN-GO**, **BRIDGE-IN-RUST** |
| Register | Fortify `CreateNewUser` | `auth.Login(r, &user, false)` after create (authentication.md:294-340) | `auth.login(&user).await?` (authentication.md:247) | Same | Same bridge |
| Logout | `POST /logout` | `auth.Logout(r)` (authentication.md:541-551) | `auth.logout()` | — | Same bridge |
| Password reset | Broker; token **hashed in `password_reset_tokens`**; mail is `ResetPassword` notification text; 60 min expiry; 60 s throttle | `auth.SendResetLink[models.User](r, email)`, `auth.ResetPassword`, `auth.ValidateResetToken`. Tokens live in the **cache** (passwords.md:33). 60 s throttle (passwords.md:108). Mail is queued. | `Passwords<User>` extractor, `.reset(email, token, pw)`. Tokens in the **cache**, 60 min. | Storage location (table vs cache); reset mail body; the queued vs sync send | Same bridge. The table location is acceptable unless conformance inspects it. If it must match, the bridge writes and reads `password_reset_tokens` itself, with a bcrypt-hashed token, using the port's hash API. |
| Email verification | `MustVerifyEmail`, signed `verification.verify` route, `verified` middleware | `auth.SendVerificationLink`, `auth.VerifyEmail`, `auth.RequireVerifiedEmail`; routes `verification.notice` and `verification.verify` (authentication.md:166) | `#[derive(MustVerifyEmail)]`, `auth::page(verification_notice\|verify_email)` | Signed-URL format differs (not observed) | Same bridge |
| **Two-factor (TOTP)** | Fortify: encrypted `two_factor_secret`, 8 recovery codes, QR SVG via `/user/two-factor-qr-code`, challenge page | **Not found** (docs and source) | **Not found** | Missing feature | **BRIDGE-IN-GO**, **BRIDGE-IN-RUST** |
| **Password confirmation** | `password.confirm` middleware; `auth.password_confirmed_at` session key, 3 h timeout | **Not found** (`auth.CurrentPassword` exists as a validation rule) | **Not found** | Missing | **BRIDGE-IN-GO**, **BRIDGE-IN-RUST** |
| **Passkeys (WebAuthn)** | `laravel/passkeys` plus `@laravel/passkeys` | **Not found** | **Not found** | Missing | **BRIDGE-IN-GO**, **BRIDGE-IN-RUST** (large) |
| Profile, password update, delete account | Settings controllers | `auth.UpdatePassword`, `auth.CurrentPassword` (validation) | Password change API (passwords.md) | — | Same bridge as login |

**BRIDGE-IN-GO and BRIDGE-IN-RUST: Fortify-shaped auth.**

*Design.* Generated handlers under `app/http/auth` (Go) and `src/http/auth` (Rust) reproduce Fortify's routes, names, validation messages and redirects. They render the php-react pages from item 9.
- Routes:
  - `GET/POST /login`, `POST /logout`, `GET/POST /register`.
  - `GET /forgot-password`, `POST /forgot-password` (name `password.email`), `GET /reset-password/{token}` (`password.reset`), `POST /reset-password` (`password.update`).
  - `GET /email/verify` (`verification.notice`), `GET /email/verify/{id}/{hash}` (`verification.verify`), `POST /email/verification-notification` (`verification.send`).
  - `GET/POST /user/confirm-password` (`password.confirm`), `GET /user/confirmed-password-status`.
  - `/two-factor-challenge`, `/user/two-factor-authentication` (POST/DELETE), `/user/confirmed-two-factor-authentication`, `/user/two-factor-qr-code`, `/user/two-factor-secret-key`, `/user/two-factor-recovery-codes`.
  - Settings: `/settings/profile`, `/settings/security`, `/settings/password`, `/settings/appearance`.
- Rate limits: copy Fortify's keys (`transliterate(lower(email))|ip`) using the port's `rate` / `rate_limit` API.
- Responses: flash messages and status strings (`status` session key: "A new verification link has been sent…") must match `lang/en` texts.
- Validation: error messages through the ports' validation, with the **same English messages as Laravel's `lang/en/validation.php`**. This belongs to another part of the denominator (validation messages).

*Two-factor design.*
- Columns `two_factor_secret` and `two_factor_recovery_codes`, encrypted with the port's crypt (Go `crypt.EncryptString/DecryptString`, encryption.md:65-123; Rust `crypt::encrypt_string` / `Encrypted<String>`, encryption.md:83-171), plus `two_factor_confirmed_at`.
- Codes: TOTP (RFC 6238, SHA-1, 6 digits, 30 s, verification window as Fortify applies it; php-react leaves `'window' => 0` commented out in `config/fortify.php:181`, so pragmarx/google2fa's default applies, which should be read from the vendored package when the bridge is built), built on Go `crypto/hmac`, `crypto/sha1` and `encoding/base32`, and the Rust `hmac`, `sha1` and `data-encoding` crates. Use the app clock (`date.Now`, `laravel::now()`) so held-clock tests work.
- Secret: 16 base32 characters, from `hl.Random` so it is deterministic in tests.
- Recovery codes: 8 × `Str::random(10).'-'.Str::random(10)`.
- QR: an SVG matching Fortify's `{svg, url}` JSON. Go has no stdlib QR, so this needs a module (e.g. `rsc.io/qr`); Rust uses the `qrcode` crate with the SVG renderer. The SVG bytes will differ from BaconQrCode; compare the decoded `otpauth://` URL instead.
- Login flow: when 2FA is confirmed, `/login` stores `login.id` and `login.remember` in the session and redirects to `/two-factor-challenge`, as Fortify does.

*Password confirmation design.*
- `POST /user/confirm-password` checks the password with `auth.CurrentPassword` / the port's hash check and sets `auth.password_confirmed_at = now` in the session.
- A `hl.RequirePassword(timeout 10800 s)` middleware redirects to `password.confirm` with the intended URL, or returns 423 for JSON.

*Passkeys design.*
- Go uses `github.com/go-webauthn/webauthn`; Rust uses `webauthn-rs`.
- A `passkeys` table with the same columns as the Laravel package migration.
- Endpoints matching `@laravel/passkeys`'s client calls, including `.well-known/passkey-endpoints`.
- This is a large bridge. If it is not worth building, Highlevel should **chisel passkeys off in PHP too**, since the php-react chisel supports it. That keeps all three ports equal without narrowing the spec, because passkeys are a kit feature, not a Highlevel spec feature.

*Test.* Port Fortify's feature tests that ship in php-react's `tests/Feature/Auth/*` and `Settings/*` into generated Go and Rust feature tests: login success and failure, throttle, register, reset (with the mail fake catching the link), verify (signed URL), the 2FA enable/confirm/challenge flow under a held clock, recovery code, confirm-password timeout, profile update, and delete. The same assertions run in PHP.

---

## 11. Testing support

**What Highlevel's PHP tests use** (from `php_fn_tests.rs` and `php_page_tests.rs`):
- `DryRunTestCase::startFrom($now)` calls `travelTo` and inserts records with `Model::withoutEvents` + `forceCreate`.
- `ActionTestCase`:
  - `Storage::fake()`.
  - The `Queue::before(JobProcessing)` recorder.
  - The `NotificationSending` recorder, once per notification id and recipient.
  - `pretendCache` (Mockery on `Cache::get`) and `pretendDisk`.
  - `pretendUuids` / `pretendRandom`.
  - `Native::pretend`.
  - `Http::fake`.
- `PageTestCase`: `actingAs`, the `X-Inertia` and version headers, `getJson`.
- Endpoint tests: `postJson`, `assertJsonPath`, `assertJsonValidationErrors`, `assertDatabaseCount`, `Storage::assertExists`.

| Need | PHP | Go | Rust | Observable differences | Verdict |
|---|---|---|---|---|---|
| In-process client | `$this->get/postJson/getJson` | `tests.New(t)` gives `client.Get/PostJSON/GetJSON/Do` | `#[laravel::test] async fn t(app: Application)`, `app.get(..)` | none | COMMON |
| Acting as a user | `actingAs($u)` | `client.ActingAs(&u)` (testing.md:390) | `.acting_as(&user)` | none | COMMON |
| Refresh database | `RefreshDatabase` (transaction per test) | `laraveltest.RefreshDatabase` (database copy per package plus a transaction per test) | `refresh_database()` | none | COMMON |
| Database assertions | `assertDatabaseHas/Count/Missing` | `AssertDatabaseHas/Missing/Count` | `assert_database_*` | none | COMMON |
| Queue fake | `Queue::fake()` | `queuetest.New(client)`: `AssertPushed[T]`, `AssertPushedTimes`, `AssertNotPushed`, `AssertNothingPushed` (records after commit) | `queue::fake()`: `assert_pushed*` | none | COMMON |
| Mail, notification, event, http, storage fakes | `Mail::fake`, `Notification::fake`, `Event::fake`, `Http::fake`, `Storage::fake` | `mailtest`, `notificationtest`, `eventtest`, `httpclienttest`, `laraveltest.FakeDisk` | `mail::fake`, `notification::fake`, `event::fake`, `client::fake`, `storage::fake` (testing.md:881-900) | Port notification fakes skip channels (no database rows) | COMMON (Highlevel's PHP uses `Event::listen`, not `Notification::fake`) |
| Time travel | `travelTo`, `travel`, `freezeTime` | `client.TravelTo/Travel/Freeze/FreezeSecond/TravelBack/Now` (testing.md:1057) | `app.travel_to/travel/freeze_time/freeze_second/travel_back` | none | COMMON |
| Insert without events | `Model::withoutEvents(fn () => forceCreate)` | `event.Muted(ctx)` plus the model create | `model::without_events(..)` / `quietly()` | none | COMMON |
| **Record "jobs that ran"** | `Queue::before(JobProcessing)` with `resolveName()` mapped through `NAMES` | No before-event; `JobProcessed` does not fire for sync or `DispatchSync` (queues.md:1308-1376) | `JobProcessed` only | No hook | **BRIDGE-IN-GO**, **BRIDGE-IN-RUST** |
| **Record "notifications told"** | `Event::listen(NotificationSending)`, once per id@recipient | `notificationtest` replaces sending | `notification::fake()` replaces sending | The fakes suppress the database rows that the tests also assert | **BRIDGE-IN-GO**, **BRIDGE-IN-RUST** |
| **Pretend cache** | Mockery on `Cache::get` so it always returns a value; writes go through | No fake; a custom store can be registered through `app.CacheStore` / `CacheStores` (cache.md:509-551) | No fake; custom store via the cache config | — | **BRIDGE-IN-GO**, **BRIDGE-IN-RUST** |
| **Pretend disk** | Mockery partial on `Storage::disk()` | `FakeDisk` gives a real temp directory; no read override | `storage::fake` likewise | — | **BRIDGE-IN-GO**, **BRIDGE-IN-RUST** |
| uuid/random sequences | `Str::createUuidsUsingSequence` / `createRandomStringsUsing` | No hook | No hook | — | Item 6 bridge (`hl.UUID`/`hl.Random`, all three ports) |

**BRIDGE-IN-GO and BRIDGE-IN-RUST: recorders.**
- **Jobs.** Every generated job declares a recording middleware.
  - Go: `func (X) Middleware() []queue.Middleware { return []queue.Middleware{hl.Started("entry-name")} }`, where `queue.Middleware` is `func(ctx context.Context, next func(context.Context) error) error`. It runs for queued, sync and `DispatchSync` jobs alike (queues.md:677-795).
  - Rust: `#[middleware]` on the job (queues.md, job middleware) calls `hl::started("entry-name")`.
  - `hl.Started` appends to a per-app recorder service (Go: an app service; Rust: the `Application` container) only when the recorder is installed, i.e. in tests. In production it does nothing.
  - Run it **before** `next` to match `JobProcessing`, so a job that then fails is still recorded, as in PHP.
- **Notifications.** Generated notify steps call `hl.Notify(ctx, n, to...)` (Go) / `hl::notify(n, &to)` (Rust). The function de-duplicates by `id@recipient`, records the entry name, and then calls the real `notification.Send/Queue` / `notification::to(..).send/queue`, so database rows are still written through the item 4 channel.
- **PHP quirk to fix rather than copy.** With a queued notification on the sync queue, `SendQueuedNotifications::displayName()` returns the notification class, and `NAMES` maps notification classes too. PHP's `started` list therefore records a queued notification as a "job" once per channel (twice for mail + database). This is inferred from vendor `SendQueuedNotifications.php:158` and `php_fn_tests.rs:296-300`; I did not run it. Recommendation: split `NAMES` into `JOBS` and `NOTIFICATIONS` in `php_fn_tests.rs`, so the PHP spec does not depend on this framework detail.
- **Test.** Generated action tests in each port assert `started == [..]` and `told == [..]` against the same expected lists that the PHP test asserts.

**BRIDGE-IN-GO and BRIDGE-IN-RUST: pretend cache and pretend disk.**
- **Cache.** A generated `hl.PretendStore`, a `cache.Store` implementation (Go) or a custom store (Rust). `Get` always returns the pretended value; `Put`/`Forget` delegate to the `memory` store.
  - Go: install it per test with a laraveltest `with` option that sets `app.CacheStore`.
  - Rust: through the test app's cache config.
- **Disk.** Generated storage calls go through `hl.Storage` (item 6), which consults a test-installed override map (`get`/`exists` return pretended values; `put`/`delete` delegate to the fake disk).
- **Test.** A dry-run fixture with `pretendCache("x")` and `pretendDisk({get: "..."})` produces the same records in all three ports.

---

## Cross-cutting notes for the coordinator

1. **Generated `.env` defaults must be pinned per port**, because the ports' defaults differ from PHP's:
   - `QUEUE_CONNECTION=database`
   - `CACHE_STORE=database` (Go and Rust default to `memory`)
   - `SESSION_DRIVER=database`
   - `MAIL_MAILER=log`
   - `FILESYSTEM_DISK=local`
   - `LOG_CHANNEL=stderr` (or `daily` in all three)
   - App timezone UTC in PHP. The ports have none (Go time.md:52; Rust time.md:49).
2. **Timestamps written by the ports** (`created_at`, `read_at`) must use the same column type and precision as PHP's `timestamp` (seconds). That is covered by the data-layer denominator. The bell JSON `at` must be serialised in PHP's format (`toIso8601String` or whatever `NotificationsController` emits).
3. **NARROW items, all of them.** The queue `jobs`/`failed_jobs` row shapes and the payload bytes. A worker can only read payloads serialised by its own language, so conformance observes job names, arguments, attempts and effects.
4. **Fixed in PHP output, not bridged:**
   - `->afterCommit()` on listener dispatches (item 3).
   - The `Highlevel\Ids` uuid/random wrapper (item 6).
   - The `HeldClock` provider (item 7).
   - The split recorder map (item 11).
   - Optionally, chiselling off passkeys (item 10).
