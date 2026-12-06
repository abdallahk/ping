#!/usr/bin/env bash
# End-to-end test: generate the example app into a real Laravel project and
# run it against real databases.
#
#   tests/e2e/run.sh                  every driver: sqlite pgsql mysql mariadb
#   tests/e2e/run.sh pgsql mysql      only these
#
# For each driver: migrations, the feature test of the API (search included,
# on Scout's database and collection engines), the tests Highlevel generates
# for the app, search on Meilisearch, every
# endpoint held against the generated OpenAPI document, renames and column
# changes that must keep the data, and a full rollback.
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

# Two empty databases, `shop` and `analytics`, and the settings to reach them.
prepare_database() {
    local driver=$1 port user
    case $driver in
        sqlite)
            : > database/database.sqlite
            : > database/analytics.sqlite
            printf 'DB_CONNECTION=sqlite\n' >> .env
            return ;;
        pgsql)
            port=${E2E_PGSQL_PORT:-54329} user=postgres
            for db in shop analytics; do
                "${COMPOSE[@]}" exec -T pgsql psql -q -U postgres -c "drop database if exists $db with (force)" -c "create database $db" >/dev/null
            done ;;
        mysql|mariadb)
            user=root
            if [ "$driver" = mysql ]; then port=${E2E_MYSQL_PORT:-33069}; else port=${E2E_MARIADB_PORT:-33079}; fi
            local client=mysql
            [ "$driver" = mariadb ] && client=mariadb
            for db in shop analytics; do
                "${COMPOSE[@]}" exec -T "$driver" "$client" -uroot -psecret -e "drop database if exists $db; create database $db" 2>/dev/null
            done ;;
        *) echo "unknown driver: $driver" >&2; exit 2 ;;
    esac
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

# Change one JSON file with a line of PHP that edits $j.
edit_json() {
    php -r '$j = json_decode(file_get_contents($argv[1]), true); eval($argv[2]); file_put_contents($argv[1], json_encode($j, JSON_PRETTY_PRINT | JSON_UNESCAPED_SLASHES)."\n");' "$1" "$2"
}

run_driver() {
    local driver=$1
    local app="$WORK/$driver"
    say "$driver: a fresh Laravel app with the example's entries"
    rm -rf "$app"
    cp -a "$TEMPLATE" "$app"
    cd "$app"
    cp -r "$ROOT/examples/shop/highlevel" .
    cp "$ROOT/examples/shop/tests/HighlevelTest.php" tests/Feature/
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

    say "$driver: migrate, then the feature test of the generated app"
    php artisan migrate --force --no-interaction | tail -n 4
    php artisan db:wipe --database=analytics --force --quiet
    php artisan test --filter=HighlevelTest
    echo "  the tests Highlevel generates for the app"
    php artisan db:wipe --database=analytics --force --quiet
    php artisan test tests/Feature/Highlevel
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
    "$HL" rename model Order Purchase >/dev/null
    "$HL" rename field PageView customer visitor >/dev/null
    rm tests/Feature/HighlevelTest.php
    "$HL" apply --allow-breaking | grep -E '^  (rename|change|add|drop|create) ' || true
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
    "$HL" apply --allow-breaking --allow-destructive | grep -E '^  (rename|change|add|drop|create) ' || true
    php artisan migrate --force --no-interaction | tail -n 3
    php "$HERE/php/verify.php" changed

    say "$driver: every migration rolls back, and runs again"
    php artisan migrate:rollback --force --no-interaction --quiet
    php "$HERE/php/verify.php" unchanged
    php artisan migrate:rollback --force --no-interaction --quiet
    php "$HERE/php/verify.php" seeded
    php artisan migrate --force --no-interaction --quiet
    php "$HERE/php/verify.php" changed

    say "$driver: the generated tests follow the renames and changes"
    php artisan db:wipe --database=analytics --force --quiet
    php artisan test tests/Feature/Highlevel

    cd "$WORK"
    [ -n "${E2E_KEEP:-}" ] || rm -rf "$app"
}

for driver in "${DRIVERS[@]}"; do
    run_driver "$driver"
done

say "All passed: ${DRIVERS[*]}"
