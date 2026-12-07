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
 *   X-Highlevel-As: <id>        act as that user on the web pages
 *
 *   php -S 127.0.0.1:8765 -t public tests/Highlevel/host.php
 */

use App\Http\Middleware\HandleInertiaRequests;
use Carbon\Carbon;
use Carbon\CarbonImmutable;
use Illuminate\Contracts\Http\Kernel;
use Illuminate\Foundation\Bootstrap\LoadConfiguration;
use Illuminate\Foundation\Http\Middleware\ValidateCsrfToken;
use Illuminate\Http\Request;
use Illuminate\Support\Facades\Artisan;
use Illuminate\Support\Facades\Auth;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Hash;
use Illuminate\Support\Facades\Schema;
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
});

$kernel = $app->make(Kernel::class);
$kernel->bootstrap();

// A form is sent as a signed-in browser sends it, as Laravel's own tests
// send one: the CSRF token is the browser's to keep, and not checked here.
ValidateCsrfToken::except(['*']);

$held = is_file($state) ? (array) json_decode((string) file_get_contents($state), true) : [];
hold($held['now'] ?? null);

$request = Request::capture();
$app->instance('request', $request);

if (str_starts_with($path, '/__highlevel/')) {
    $asked = $request->json()->all();
    $answer = match ($path) {
        '/__highlevel/start' => start($asked, $connections, $state),
        '/__highlevel/records' => records($asked),
        default => null,
    };
    http_response_code($answer === null ? 404 : 200);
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
 * Start again: every table emptied, the given rows put in as they are, the
 * clock held, a token for each user, and the version of the app's assets.
 *
 * @param  array<string, mixed>  $asked
 * @param  list<string>  $connections
 * @return array<string, mixed>
 */
function start(array $asked, array $connections, string $state): array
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

    return ['tokens' => $tokens, 'version' => $version];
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
