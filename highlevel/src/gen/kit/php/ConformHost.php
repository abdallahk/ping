<?php

/*
 * The conformance host: the app as `highlevel conform` plays it, served by
 * PHP's own server. The app is served as it is; this script only adds what
 * a run needs, and every database it uses is a file of the run's own:
 *
 *   POST /__highlevel/start     empty every table, put the given rows in,
 *                               hold the clock, and give each user a token
 *                               and the version of the app's assets
 *   POST /__highlevel/records   the rows of the given tables
 *   POST /__highlevel/told      what the app set off since it started again
 *                               or was last asked: the mail it sent, each
 *                               email whole, the jobs of its own it started
 *                               and the events of its own it announced, each
 *                               in order
 *   POST /__highlevel/command   run one of the app's commands as artisan
 *                               runs it: what it exits with and what it
 *                               printed
 *   POST /__highlevel/due       run the scheduler at the given minute, as
 *                               `schedule:run` does then
 *   POST /__highlevel/action    run one of the app's actions, as a user and
 *                               given its arguments: what it gives back, a
 *                               record as its id; or the status and message
 *                               it refuses with
 *   X-Highlevel-As: <id>        act as that user on the web pages
 *
 *   php -S 127.0.0.1:8765 -t public tests/Highlevel/host.php
 */

use App\Http\Middleware\HandleInertiaRequests;
use Carbon\Carbon;
use Carbon\CarbonImmutable;
use Illuminate\Console\Events\ScheduledTaskFailed;
use Illuminate\Console\Events\ScheduledTaskStarting;
use Illuminate\Contracts\Http\Kernel;
use Illuminate\Database\Eloquent\Model;
use Illuminate\Foundation\Bootstrap\LoadConfiguration;
use Illuminate\Foundation\Http\Middleware\ValidateCsrfToken;
use Illuminate\Http\Request;
use Illuminate\Mail\Events\MessageSent;
use Illuminate\Mail\Markdown;
use Illuminate\Queue\Events\JobProcessing;
use Illuminate\Support\Collection;
use Illuminate\Support\Facades\Artisan;
use Illuminate\Support\Facades\Auth;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Event;
use Illuminate\Support\Facades\Hash;
use Illuminate\Support\Facades\Http;
use Illuminate\Support\Facades\Schema;
use Symfony\Component\HttpKernel\Exception\HttpExceptionInterface;
use {{user}};

$base = dirname(__DIR__, 2);
$path = (string) parse_url($_SERVER['REQUEST_URI'] ?? '/', PHP_URL_PATH);
if ($path !== '/' && is_file($base.'/public'.$path)) {
    return false;
}

require $base.'/vendor/autoload.php';
$app = require $base.'/bootstrap/app.php';

$dir = $base.'/storage/framework/testing/highlevel';
if (! is_dir($dir)) {
    mkdir($dir, 0777, true);
}
$state = $dir.'/state.json';
$told = $dir.'/told.jsonl';
$connections = array_values(array_filter(explode(',', (string) getenv('HIGHLEVEL_CONNECTIONS'))));

$app->afterBootstrapping(LoadConfiguration::class, function ($app) use ($dir, $connections): void {
    $config = $app['config'];
    foreach (array_merge([$config->get('database.default')], $connections) as $name) {
        $file = $dir.'/'.$name.'.sqlite';
        if (! is_file($file)) {
            touch($file);
        }
        $config->set("database.connections.{$name}", ['driver' => 'sqlite', 'database' => $file, 'prefix' => '', 'foreign_key_constraints' => true]);
    }
    $config->set('mail.markdown.paths', [dated($dir), ...(array) $config->get('mail.markdown.paths', [])]);
});

$kernel = $app->make(Kernel::class);
$kernel->bootstrap();

// A form is sent as a signed-in browser sends it, as Laravel's own tests
// send one: the CSRF token is the browser's to keep, and not checked here.
ValidateCsrfToken::except(['*']);

// No request leaves the run: each one the app sends is answered with an
// empty 200, the reply a dry run stands in for another server's.
Http::fake();

$held = is_file($state) ? (array) json_decode((string) file_get_contents($state), true) : [];
hold($held['now'] ?? null);

// The app's own events and jobs, by their classes, as the dry run names them.
$events = {{events}};
$jobs = {{jobs}};
overhear($told, $events, $jobs);

// The app's actions, by name: each one's class and its parameters in order,
// each as [name, type, the class of a record's model, whether a list].
$actions = {{actions}};

$request = Request::capture();
$app->instance('request', $request);

if (str_starts_with($path, '/__highlevel/')) {
    $asked = $request->json()->all();
    $status = 200;
    $answer = match ($path) {
        '/__highlevel/start' => start($asked, $connections, $state, $told),
        '/__highlevel/records' => records($asked),
        '/__highlevel/told' => told($told),
        '/__highlevel/command' => command($asked),
        '/__highlevel/due' => due($asked),
        '/__highlevel/action' => action($asked, $actions, $status),
        default => null,
    };
    http_response_code($answer === null ? 404 : $status);
    header('Content-Type: application/json');
    echo json_encode($answer ?? ['message' => 'Not found.']);

    return true;
}

if (($as = $request->header('X-Highlevel-As')) !== null) {
    Auth::guard('web')->setUser(User::query()->findOrFail((int) $as));
}

$response = $kernel->handle($request);
$response->send();
$kernel->terminate($request, $response);

/** The clock, held at a moment for every request of the run. */
function hold(?string $now): void
{
    if ($now !== null) {
        Carbon::setTestNow(Carbon::parse($now));
        CarbonImmutable::setTestNow(CarbonImmutable::parse($now));
    }
}

/**
 * Laravel's own mail message, its footer dated on the app's clock, which a
 * run holds, rather than the machine's: `now()` for `date('Y')`.
 */
function dated(string $dir): string
{
    $views = dirname((string) (new ReflectionClass(Markdown::class))->getFileName()).'/resources/views';
    foreach (['html', 'text'] as $kind) {
        $file = "{$dir}/mail/{$kind}/message.blade.php";
        $source = str_replace("{{ date('Y') }}", '{{ now()->year }}', (string) file_get_contents("{$views}/{$kind}/message.blade.php"));
        if (! is_file($file) || file_get_contents($file) !== $source) {
            if (! is_dir(dirname($file))) {
                mkdir(dirname($file), 0777, true);
            }
            file_put_contents($file, $source);
        }
    }

    return $dir.'/mail';
}

/**
 * Start again: every table emptied, the given rows put in as they are, the
 * clock held, a token for each user, and the version of the app's assets.
 *
 * @param  array<string, mixed>  $asked
 * @param  list<string>  $connections
 * @return array<string, mixed>
 */
function start(array $asked, array $connections, string $state, string $told): array
{
    $now = is_string($asked['now'] ?? null) ? $asked['now'] : null;
    file_put_contents($state, json_encode(['now' => $now]));
    hold($now);

    $names = array_merge([config('database.default')], $connections);
    if ($asked['fresh'] ?? false) {
        foreach ($connections as $name) {
            Artisan::call('db:wipe', ['--database' => $name, '--force' => true]);
        }
        Artisan::call('migrate:fresh', ['--force' => true]);
    } else {
        foreach ($names as $name) {
            $schema = Schema::connection($name);
            $schema->withoutForeignKeyConstraints(function () use ($schema, $name): void {
                foreach (array_column($schema->getTables(), 'name') as $table) {
                    if ($table !== 'migrations') {
                        DB::connection($name)->table($table)->truncate();
                    }
                }
            });
        }
    }

    // A password is hashed once a start: every user of a sample has the same one.
    $hashed = [];
    foreach ($asked['tables'] ?? [] as $table) {
        $db = DB::connection($table['connection'] ?? null);
        foreach ($table['rows'] ?? [] as $row) {
            $row = array_map(fn ($value) => is_array($value) ? json_encode($value) : $value, $row);
            if (isset($row['password'])) {
                $row['password'] = $hashed[$row['password']] ??= Hash::make($row['password']);
            }
            $db->table($table['table'])->insert($row);
        }
        if ($db->getDriverName() === 'pgsql') {
            $db->statement("SELECT setval(pg_get_serial_sequence('{$table['table']}', 'id'), (SELECT COALESCE(MAX(id), 0) + 1 FROM {$table['table']}), false)");
        }
    }

    $tokens = [];
    if (method_exists(User::class, 'createToken')) {
        foreach (User::query()->orderBy('id')->get() as $user) {
            $tokens[(string) $user->getKey()] = $user->createToken('conform')->plainTextToken;
        }
    }

    // The version a page is asked for at, as Inertia asks once the app is loaded.
    $version = class_exists(HandleInertiaRequests::class) ? (string) app(HandleInertiaRequests::class)->version(request()) : '';

    // Nothing is set off yet: what starting again sets off is not the app's.
    file_put_contents($told, '');

    return ['tokens' => $tokens, 'version' => $version];
}

/**
 * Listen for what the app sets off, and write it down as it happens: each
 * mail sent, each job of the app's started (on the queue, or run where it
 * was started), and each event of the app's announced, heard before the
 * app's own listeners hear it.
 *
 * @param  array<string, string>  $events
 * @param  array<string, string>  $jobs
 */
function overhear(string $told, array $events, array $jobs): void
{
    $write = fn (string $kind, array $entry) => file_put_contents($told, json_encode([$kind, $entry])."\n", FILE_APPEND);

    $listeners = Event::getRawListeners();
    foreach ($events as $class => $name) {
        Event::forget($class);
        Event::listen($class, fn ($event) => $write('events', ['event' => $name, 'record' => $event->record->getKey()]));
        foreach ($listeners[$class] ?? [] as $listener) {
            Event::listen($class, $listener);
        }
    }

    // A job is given to the sync queue whether it is dispatched or run in
    // place: run in place, it is given on the `sync` connection by name.
    Event::listen(JobProcessing::class, function (JobProcessing $event) use ($write, $jobs): void {
        $data = $event->job->payload()['data'] ?? [];
        $name = $jobs[$data['commandName'] ?? ''] ?? null;
        if ($name === null) {
            return;
        }
        $command = unserialize($data['command']);
        $args = [];
        foreach ((new ReflectionClass($command))->getConstructor()?->getParameters() ?? [] as $parameter) {
            $value = $command->{$parameter->getName()};
            $args[] = $value instanceof Model ? $value->getKey() : $value;
        }
        $write('jobs', ['job' => $name, 'args' => $args, 'queued' => $command->connection === null]);
    });

    // A notification's email, as its MailMessage says it; any other, by its
    // text. Each whole: its text, and its HTML where it has one.
    Event::listen(MessageSent::class, function (MessageSent $event) use ($write): void {
        $email = $event->message;
        $said = $event->data;
        $to = array_map(fn ($address) => $address->getAddress(), $email->getTo());
        if (isset($said['introLines'], $said['outroLines'])) {
            $lines = array_merge($said['introLines'], $said['outroLines']);
            $action = isset($said['actionText']) ? ['text' => $said['actionText'], 'url' => $said['actionUrl']] : null;
        } else {
            $lines = explode("\n", (string) $email->getTextBody());
            $action = null;
        }
        $write('mail', [
            'to' => $to,
            'subject' => $email->getSubject(),
            'lines' => $lines,
            'action' => $action,
            'text' => $email->getTextBody(),
            'html' => $email->getHtmlBody(),
        ]);
    });
}

/**
 * What the app set off since it started again or was last asked, kind by
 * kind, each in the order it happened; then forgotten.
 *
 * @return array<string, list<mixed>>
 */
function told(string $told): array
{
    $out = ['mail' => [], 'jobs' => [], 'events' => []];
    $lines = is_file($told) ? file($told, FILE_IGNORE_NEW_LINES | FILE_SKIP_EMPTY_LINES) : [];
    foreach ($lines ?: [] as $line) {
        [$kind, $entry] = json_decode($line, true);
        $out[$kind][] = $entry;
    }
    file_put_contents($told, '');

    return $out;
}

/**
 * One of the app's commands, by the name artisan knows it by and with what
 * it is given, run here as artisan runs it: what it exits with and what it
 * printed, as plain text. A command that throws exits with 1.
 *
 * @param  array<string, mixed>  $asked
 * @return array<string, mixed>
 */
function command(array $asked): array
{
    $line = (string) ($asked['name'] ?? '');
    foreach ($asked['args'] ?? [] as $arg) {
        $line .= ' "'.addcslashes((string) $arg, '"\\').'"';
    }
    try {
        $exit = Artisan::call($line);
    } catch (Throwable $e) {
        return ['exit' => 1, 'output' => Artisan::output(), 'errors' => $e->getMessage()];
    }

    return ['exit' => $exit, 'output' => Artisan::output()];
}

/**
 * The scheduler run at a minute, as `schedule:run` runs it then: each task
 * that is due and lets itself run starts, and each of the app's own (named
 * `highlevel:<Job>:<n>`, not the starter kit's) is named, in order; and so
 * is each of them that failed, as Laravel reports it before going on.
 *
 * @param  array<string, mixed>  $asked
 * @return array<string, list<string>>
 */
function due(array $asked): array
{
    hold(is_string($asked['at'] ?? null) ? $asked['at'] : null);
    $due = [];
    $failed = [];
    Event::listen(ScheduledTaskStarting::class, function (ScheduledTaskStarting $event) use (&$due): void {
        if (str_starts_with((string) $event->task->description, 'highlevel:')) {
            $due[] = $event->task->description;
        }
    });
    Event::listen(ScheduledTaskFailed::class, function (ScheduledTaskFailed $event) use (&$failed): void {
        if (str_starts_with((string) $event->task->description, 'highlevel:')) {
            $failed[] = $event->task->description;
        }
    });
    Artisan::call('schedule:run');

    return ['due' => $due, 'failed' => $failed];
}

/**
 * One of the app's actions, by its name, run here as the user given and
 * given its arguments as a test gives them: a record by its id, a moment as
 * its text. It answers with what the action gives back (a record as its id,
 * a list of them as their ids); or, where the action refuses, with the
 * status and message it refuses with; or, where it breaks, as Laravel
 * answers then, with the error reported in the log.
 *
 * @param  array<string, mixed>  $asked
 * @param  array<string, array{0: class-string, 1: list<array{0: string, 1: string, 2: ?class-string<Model>, 3: bool}>}>  $actions
 * @return array<string, mixed>
 */
function action(array $asked, array $actions, int &$status): array
{
    $name = (string) ($asked['action'] ?? '');
    if (! isset($actions[$name])) {
        $status = 404;

        return ['message' => "The app has no action {$name}."];
    }
    [$class, $params] = $actions[$name];
    if (($as = $asked['as'] ?? null) !== null) {
        Auth::setUser(User::query()->findOrFail((int) $as));
    }
    $given = (array) ($asked['args'] ?? []);
    $args = [];
    foreach ($params as [$param, $type, $model, $list]) {
        $value = $given[$param] ?? null;
        $args[] = match (true) {
            $value === null => null,
            $model !== null && $list => $model::query()->findMany($value),
            $model !== null => $model::query()->findOrFail($value),
            $type === 'date' || $type === 'datetime' => Carbon::parse($value),
            $type === 'decimal' || $type === 'money' => (string) $value,
            default => $value,
        };
    }
    try {
        $returned = app($class)->handle(...$args);
    } catch (HttpExceptionInterface $e) {
        $status = $e->getStatusCode();

        return ['message' => $e->getMessage()];
    } catch (Throwable $e) {
        report($e);
        $status = 500;

        return ['message' => 'Server Error'];
    }

    return ['returns' => shown($returned)];
}

/** What an action gives back, as a run reads it: a record as its id. */
function shown(mixed $value): mixed
{
    return match (true) {
        $value instanceof Model => $value->getKey(),
        $value instanceof Collection => $value->map(fn ($item) => shown($item))->values()->all(),
        is_array($value) => array_map(shown(...), $value),
        $value instanceof DateTimeInterface => CarbonImmutable::instance($value)->utc()->format('Y-m-d H:i:s'),
        $value instanceof Stringable => (string) $value,
        default => $value,
    };
}

/**
 * The rows of the given tables, in the order of their ids.
 *
 * @param  array<string, mixed>  $asked
 * @return array<string, mixed>
 */
function records(array $asked): array
{
    $tables = [];
    foreach ($asked['tables'] ?? [] as $table) {
        $tables[] = DB::connection($table['connection'] ?? null)->table($table['table'])->orderBy('id')->get()
            ->map(fn ($row) => (array) $row)->all();
    }

    return ['tables' => $tables];
}
