#!/usr/bin/env bash
# End-to-end test: generate the example app into a real Laravel project and
# run it against real databases.
#
#   tests/e2e/run.sh                  every driver: sqlite pgsql mysql mariadb
#   tests/e2e/run.sh pgsql mysql      only these
#
# For each driver: Pint on every PHP file, migrations, the feature test of
# the API (search included, on Scout's database and collection engines), the
# tests Highlevel generates for the app (its pages too, through Inertia),
# search on Meilisearch, every endpoint held against the generated OpenAPI
# document, renames and column changes that must keep the data, a full
# rollback, a job run by hand, and a `highlevel dev` session that applies a
# change while the app is served.
#
# Needs php, composer, cargo and docker. The databases and Meilisearch run in
# Docker; PHP and the highlevel binary run on this machine.
# E2E_WORK is where the Laravel apps are built (default: target/e2e), and
# E2E_KEEP=1 leaves the databases running afterwards.
set -euo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)
WORK=${E2E_WORK:-$ROOT/target/e2e}
COMPOSE=(docker compose -f "$HERE/docker-compose.yml")
DRIVERS=("$@")
[ ${#DRIVERS[@]} -gt 0 ] || DRIVERS=(sqlite pgsql mysql mariadb)

say() { printf '\n\033[1m== %s\033[0m\n' "$*"; }

say "Building highlevel"
(cd "$ROOT" && cargo build --quiet)
HL="$ROOT/target/debug/highlevel"

# One Laravel app with Sanctum, made once and copied for each driver.
TEMPLATE="$WORK/template"
if [ ! -f "$TEMPLATE/artisan" ]; then
    say "Creating the Laravel app (once)"
    rm -rf "$TEMPLATE"
    mkdir -p "$WORK"
    composer create-project --quiet --no-interaction --prefer-dist laravel/laravel "$TEMPLATE"
    (cd "$TEMPLATE" && php artisan install:api --no-interaction --quiet)
    # A package installed from source brings its whole history; the copies do not need it.
    find "$TEMPLATE/vendor" -name .git -prune -exec rm -rf {} +
    php -r '
        $file = $argv[1];
        $code = file_get_contents($file);
        if (! str_contains($code, "HasApiTokens")) {
            $code = str_replace("use Illuminate\\Notifications\\Notifiable;", "use Illuminate\\Notifications\\Notifiable;\nuse Laravel\\Sanctum\\HasApiTokens;", $code);
            $code = preg_replace("/use HasFactory, Notifiable;/", "use HasApiTokens, HasFactory, Notifiable;", $code);
            file_put_contents($file, $code);
        }
    ' "$TEMPLATE/app/Models/User.php"
    grep -q HasApiTokens "$TEMPLATE/app/Models/User.php"
fi
if [ ! -d "$TEMPLATE/vendor/meilisearch/meilisearch-php" ]; then
    say "Adding Laravel Scout and the Meilisearch client"
    (cd "$TEMPLATE" && composer require --quiet --no-interaction --prefer-dist laravel/scout meilisearch/meilisearch-php)
    find "$TEMPLATE/vendor" -name .git -prune -exec rm -rf {} +
fi
if [ ! -d "$TEMPLATE/vendor/inertiajs/inertia-laravel" ]; then
    say "Adding Inertia, which the tests of the pages ask the pages through"
    (cd "$TEMPLATE" && composer require --quiet --no-interaction --prefer-dist inertiajs/inertia-laravel)
    find "$TEMPLATE/vendor" -name .git -prune -exec rm -rf {} +
fi

MEILI_URL="http://127.0.0.1:${E2E_MEILISEARCH_PORT:-7709}"
services=(meilisearch)
for driver in "${DRIVERS[@]}"; do
    [ "$driver" = sqlite ] || services+=("$driver")
done
if [ ${#services[@]} -gt 0 ]; then
    say "Starting ${services[*]} in Docker"
    "${COMPOSE[@]}" up -d --wait "${services[@]}"
fi
cleanup() {
    if [ ${#services[@]} -gt 0 ] && [ -z "${E2E_KEEP:-}" ]; then
        "${COMPOSE[@]}" down --volumes >/dev/null 2>&1 || true
    fi
}
trap cleanup EXIT

# Two empty databases, `shop` and `analytics`, and the settings to reach them;
# and `analytics_test`, which the generated tests are given in place of
# `analytics`, as they never empty the database .env gives a named connection.
prepare_database() {
    local driver=$1 port user
    case $driver in
        sqlite)
            : > database/database.sqlite
            : > database/analytics.sqlite
            : > database/analytics_test.sqlite
            TESTS_ANALYTICS="$PWD/database/analytics_test.sqlite"
            printf 'DB_CONNECTION=sqlite\n' >> .env
            return ;;
        pgsql)
            port=${E2E_PGSQL_PORT:-54329} user=postgres
            for db in shop analytics analytics_test; do
                "${COMPOSE[@]}" exec -T pgsql psql -q -U postgres -c "drop database if exists $db with (force)" -c "create database $db" >/dev/null
            done ;;
        mysql|mariadb)
            user=root
            if [ "$driver" = mysql ]; then port=${E2E_MYSQL_PORT:-33069}; else port=${E2E_MARIADB_PORT:-33079}; fi
            local client=mysql
            [ "$driver" = mariadb ] && client=mariadb
            for db in shop analytics analytics_test; do
                "${COMPOSE[@]}" exec -T "$driver" "$client" -uroot -psecret -e "drop database if exists $db; create database $db" 2>/dev/null
            done ;;
        *) echo "unknown driver: $driver" >&2; exit 2 ;;
    esac
    TESTS_ANALYTICS=analytics_test
    cat >> .env <<ENV
DB_CONNECTION=$driver
DB_HOST=127.0.0.1
DB_PORT=$port
DB_DATABASE=shop
DB_USERNAME=$user
DB_PASSWORD=secret
DB_ANALYTICS_HOST=127.0.0.1
DB_ANALYTICS_PORT=$port
DB_ANALYTICS_DATABASE=analytics
DB_ANALYTICS_USERNAME=$user
DB_ANALYTICS_PASSWORD=secret
ENV
}

# Empty databases with every migration run.
fresh() {
    php artisan db:wipe --database=analytics --force --quiet
    php artisan migrate:fresh --force --no-interaction --quiet
}

# Every PHP file in the app is as Laravel's formatter, Pint, leaves it.
pint_clean() {
    if ! vendor/bin/pint --test -q; then
        vendor/bin/pint --test -v || true
        echo "$1 is not as Pint leaves it" >&2
        exit 1
    fi
    echo "  ok  $1 is as Pint leaves it"
}

# Change one JSON file with a line of PHP that edits $j.
edit_json() {
    php -r '$j = json_decode(file_get_contents($argv[1]), true); eval($argv[2]); file_put_contents($argv[1], json_encode($j, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES)."\n");' "$1" "$2"
}

# `highlevel dev` in the app in this folder: the API answers, the worker takes
# the waiting job, a changed entry reaches the API, and stopping leaves nothing behind.
dev_session() {
    local port=${E2E_DEV_PORT:-8765} log="$WORK/dev.log" pid i
    local url="http://127.0.0.1:$port/api/v1/page-views"
    post() { curl -s -X POST -H 'Content-Type: application/json' -H 'Accept: application/json' -d "$1" "$url"; }
    local cport=${E2E_CONSOLE_PORT:-8766} token
    local console="http://127.0.0.1:$cport"
    "$HL" dev --port "$port" --console-port "$cport" > "$log" 2>&1 &
    pid=$!
    # Whatever happens next, the session is stopped.
    trap 'kill -TERM $pid 2>/dev/null || true; cleanup' EXIT
    for i in $(seq 1 60); do
        post '{"path": "/pricing", "seen_at": "2026-03-01T10:00:00Z"}' 2>/dev/null | grep -q '"path":"\\/pricing"' && break
        if [ "$i" = 60 ]; then cat "$log"; echo "the app did not come up" >&2; exit 1; fi
        sleep 0.5
    done
    echo "  ok  the API answers on port $port"
    for i in $(seq 1 40); do
        grep -q 'PruneDrafts .* DONE' "$log" && break
        if [ "$i" = 40 ]; then cat "$log"; echo "the worker did not run the waiting job" >&2; exit 1; fi
        sleep 0.5
    done
    echo "  ok  the queue worker ran the waiting job"

    "$HL" add field PageView 'referrer:text?' >/dev/null
    edit_json highlevel/domains/analytics/resources/v1/PageViewResource.json "\$j['fields'][] = 'referrer';"
    edit_json highlevel/domains/analytics/requests/v1/StorePageViewRequest.json "\$j['fields'][] = 'referrer';"
    for i in $(seq 1 40); do
        post '{"path": "/blog", "seen_at": "2026-03-01T10:00:00Z", "referrer": "news"}' | grep -q '"referrer":"news"' && break
        if [ "$i" = 40 ]; then cat "$log"; echo "the new field did not reach the API" >&2; exit 1; fi
        sleep 0.5
    done
    echo "  ok  a field added while it runs is stored and shown, with no restart"

    # The console is served beside the app. A change made in it is applied the same way.
    token=$(curl -s "$console/" | grep -o 'highlevel-token" content="[^"]*' | cut -d'"' -f3)
    ask() { curl -s -X POST -H "X-Highlevel-Token: $token" -H 'Content-Type: application/json' -d "$2" "$console$1"; }
    curl -s -H "X-Highlevel-Token: $token" "$console/api/state" | grep -q "\"app\":\"http://127.0.0.1:$port\"" \
        || { echo "the console does not know where the app runs" >&2; exit 1; }
    [ "$(curl -s -o /dev/null -w '%{http_code}' "$console/api/state")" = 403 ] || { echo "the console answered without its token" >&2; exit 1; }
    ask /api/tool/add_field '{"model": "PageView", "field": "campaign:text?"}' | grep -q '"ok":true' || { echo "the console did not add the field" >&2; exit 1; }
    ask /api/write "$(php -r '
        $out = [];
        foreach (["resources/v1/PageViewResource", "requests/v1/StorePageViewRequest"] as $f) {
            $path = "highlevel/domains/analytics/$f.json";
            $j = json_decode(file_get_contents($path), true);
            $j["fields"][] = "campaign";
            $out[$path] = $j;
        }
        echo json_encode($out);')" | grep -q '"ok":true' || { echo "the console did not write the entries" >&2; exit 1; }
    for i in $(seq 1 40); do
        post '{"path": "/docs", "seen_at": "2026-03-01T10:00:00Z", "campaign": "spring"}' | grep -q '"campaign":"spring"' && break
        if [ "$i" = 40 ]; then cat "$log"; echo "the field added in the console did not reach the API" >&2; exit 1; fi
        sleep 0.5
    done
    echo "  ok  the console runs beside the app, and a field added in it is live"

    # Dropping a column waits for consent; given in the console, the database follows.
    ask /api/tool/remove '{"what": "field", "names": ["PageView", "campaign"]}' | grep -q '"ok":true' || { echo "the console did not remove the field" >&2; exit 1; }
    for i in $(seq 1 40); do
        grep -q 'allow-destructive' "$log" && break
        if [ "$i" = 40 ]; then cat "$log"; echo "dev did not hold back the destructive change" >&2; exit 1; fi
        sleep 0.5
    done
    post '{"path": "/held", "seen_at": "2026-03-01T10:00:00Z", "campaign": "kept"}' | grep -q '"campaign":"kept"' \
        || { echo "the column was dropped without consent" >&2; exit 1; }
    ask /api/tool/apply '{"allow_destructive": true, "allow_breaking": true, "allow_stubs": true}' > "$WORK/console-apply.out"
    grep -q '"migrated":{"ok":true' "$WORK/console-apply.out" || { cat "$WORK/console-apply.out"; echo "the console's apply did not migrate" >&2; exit 1; }
    post '{"path": "/after", "seen_at": "2026-03-01T10:00:00Z", "campaign": "gone"}' | grep -q '"campaign"' \
        && { echo "the dropped field is still in the API" >&2; exit 1; }
    echo "  ok  a destructive change waits for consent, and the console's apply migrates"

    kill -TERM "$pid"
    wait "$pid"
    trap cleanup EXIT
    if pgrep -f "artisan (serve|queue:listen|schedule:work)|php -S 127.0.0.1:$port" >/dev/null; then
        pgrep -af "artisan|php -S" >&2
        echo "highlevel dev left processes running" >&2
        exit 1
    fi
    echo "  ok  stopping it stops the server, the worker and the scheduler"
}

run_driver() {
    local driver=$1
    local app="$WORK/$driver"
    say "$driver: a fresh Laravel app with the example's entries"
    rm -rf "$app"
    cp -a "$TEMPLATE" "$app"
    cd "$app"
    cp -r "$ROOT/examples/shop/highlevel" .
    cp "$ROOT"/examples/shop/tests/Highlevel*Test.php tests/Feature/
    # Both of the app's connections use the driver under test.
    edit_json highlevel/app.json "\$j['connections'] = ['default' => '$driver', 'analytics' => '$driver'];"
    sed -i '/^DB_/d; /^SCOUT_/d' .env
    prepare_database "$driver"
    # Searches are answered by the database unless a step says otherwise.
    printf 'SCOUT_DRIVER=database\n' >> .env
    # The feature test runs on these databases, not the in-memory ones.
    sed -i '/name="DB_CONNECTION"\|name="DB_DATABASE"\|name="DB_URL"/d' phpunit.xml
    "$HL" check
    "$HL" apply | tail -n 3
    pint_clean "the generated code"

    say "$driver: migrate, then the feature test of the generated app"
    php artisan migrate --force --no-interaction | tail -n 4
    php artisan db:wipe --database=analytics --force --quiet
    php artisan test --filter=HighlevelTest
    echo "  the pages' tables, as the browser asks them"
    php artisan db:wipe --database=analytics --force --quiet
    php artisan test --filter=HighlevelPagesTest
    echo "  the tests Highlevel generates for the app"
    DB_ANALYTICS_DATABASE="$TESTS_ANALYTICS" php artisan test tests/Feature/Highlevel
    if php artisan test tests/Feature/Highlevel/Api >/dev/null 2>&1; then
        echo "the generated tests ran on the analytics database .env gives them" >&2
        exit 1
    fi
    echo "  ok  without one of their own, they stop before emptying the one .env gives them"
    if [ "$driver" = sqlite ]; then
        echo "  the same tests in memory, as a new Laravel app runs them"
        DB_DATABASE=:memory: DB_ANALYTICS_DATABASE=/nonexistent/analytics.sqlite php artisan test tests/Feature/Highlevel
    fi
    echo "  the same searches on Scout's collection engine"
    php artisan db:wipe --database=analytics --force --quiet
    SCOUT_DRIVER=collection php artisan test --filter=test_lists_are_searched

    say "$driver: search on Meilisearch"
    fresh
    (
        export SCOUT_DRIVER=meilisearch SCOUT_PREFIX="${driver}_" MEILISEARCH_HOST="$MEILI_URL" MEILISEARCH_KEY=highlevel-e2e-key
        php artisan scout:delete-all-indexes --quiet
        php artisan scout:sync-index-settings | sed 's/^/  /'
        php "$HERE/php/search.php"
    )

    say "$driver: every answer has the shape the OpenAPI document gives it"
    fresh
    php "$HERE/php/contract.php" | grep -v '^  ok  .* \(is in the document\|declares [0-9]*\|fits its request schema\|has no body\)$'
    # Start again from empty databases.
    fresh

    say "$driver: renames keep the data"
    php "$HERE/php/seed.php"
    "$HL" rename field Order number reference >/dev/null
    "$HL" rename field OrderItem order purchase >/dev/null
    "$HL" rename model Order Purchase > "$WORK/rename.out"
    grep -q 'Note: highlevel/native/prune_drafts.php is written by hand and names `Order`' "$WORK/rename.out"
    echo "  ok  the rename points out the hand-written code that names the model"
    # As the note says: that code is changed by hand.
    sed -i 's/\bOrder\b/Purchase/g' highlevel/native/prune_drafts.php highlevel/native/send_receipt.php
    sed -i 's/->number\b/->reference/g' highlevel/native/send_receipt.php
    "$HL" rename field PageView customer visitor >/dev/null
    rm tests/Feature/HighlevelTest.php tests/Feature/HighlevelPagesTest.php
    "$HL" apply --allow-breaking --verbose | grep -E '^  (rename|change|add|drop|create) ' || true
    php artisan migrate --force --no-interaction | tail -n 3
    php "$HERE/php/verify.php" renamed

    say "$driver: columns change in place"
    "$HL" change field Purchase 'note:text=none' >/dev/null
    "$HL" change field Purchase 'total:decimal:min(0)=0' >/dev/null
    "$HL" change field Customer 'email:email' >/dev/null
    "$HL" change field Customer 'name:text:unique:max(120)' >/dev/null
    "$HL" change field OrderItem 'description:longtext' >/dev/null
    edit_json highlevel/domains/sales/controllers/v1/PurchaseController.json "\$j['filters'] = ['customer']; \$j['sorts'] = ['total', 'note', 'created_at'];"
    edit_json highlevel/domains/sales/controllers/v1/CustomerController.json "\$j['filters'] = [];"
    "$HL" format >/dev/null
    if "$HL" apply --allow-breaking >/dev/null 2>&1; then
        echo "apply went ahead with a change that loses data" >&2
        exit 1
    fi
    echo "  ok  narrowing a column is refused without --allow-destructive"
    "$HL" apply --allow-breaking --allow-destructive --verbose | grep -E '^  (rename|change|add|drop|create) ' || true
    php artisan migrate --force --no-interaction | tail -n 3
    php "$HERE/php/verify.php" changed
    pint_clean "the code after the renames and changes"

    say "$driver: every migration rolls back, and runs again"
    php artisan migrate:rollback --force --no-interaction --quiet
    php "$HERE/php/verify.php" unchanged
    php artisan migrate:rollback --force --no-interaction --quiet
    php "$HERE/php/verify.php" seeded
    php artisan migrate --force --no-interaction --quiet
    php "$HERE/php/verify.php" changed

    say "$driver: the generated tests follow the renames and changes"
    DB_ANALYTICS_DATABASE="$TESTS_ANALYTICS" php artisan test tests/Feature/Highlevel

    say "$driver: a job run by hand"
    "$HL" schedule run PruneDrafts
    "$HL" schedule run PruneDrafts --queue
    [ "$(php artisan tinker --execute 'echo DB::table("jobs")->count();')" = 1 ]
    echo "  ok  the job waits on the queue"
    # A job whose function is still a stub fails, and so does the command.
    "$HL" add native ping_ops >/dev/null
    "$HL" add job PingOps --do 'ping_ops()' >/dev/null
    "$HL" apply --allow-stubs >/dev/null
    if "$HL" schedule run PingOps 2> "$WORK/run.err"; then
        echo "a failing job was reported as run" >&2
        exit 1
    fi
    grep -q 'NotWritten: Native function ping_ops is not written yet' "$WORK/run.err"
    echo "  ok  a job that fails is a failed command"

    say "$driver: highlevel dev serves the app and applies a change while it runs"
    dev_session

    cd "$WORK"
    [ -n "${E2E_KEEP:-}" ] || rm -rf "$app"
}

for driver in "${DRIVERS[@]}"; do
    run_driver "$driver"
done

say "All passed: ${DRIVERS[*]}"
