#!/usr/bin/env bash
# Every module in one app, in one language, held to its dry runs: the
# example shop with each module of the catalogue added, made from that
# language's starter kit, then `highlevel conform`, which plays every
# endpoint, page, command and schedule of the app, and every test of each
# module's actions, against the app running. Before that, the code is held to
# the language's formatter: Pint, gofmt or rustfmt leaves it as it is.
#
#   tests/modules/run.sh go          # or php, or rust
#
# Run with every language in turn, it holds the modules alike in PHP, Go and
# Rust. HIGHLEVEL_KITS names a checkout of shadcn/laravel-starter-kits, and
# MODULES_APP the folder the app is made in (default: target/modules/<lang>,
# made anew). Needs the highlevel binary on PATH, Node.js, and the language's
# own tools: PHP 8.4 with Composer and pnpm, Go, or rustup with rustfmt.
set -euo pipefail

LANG_NAME=${1:?which language: php, go or rust}
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
KITS=${HIGHLEVEL_KITS:?HIGHLEVEL_KITS must name a checkout of shadcn/laravel-starter-kits}
APP=${MODULES_APP:-$ROOT/target/modules/$LANG_NAME}

say() { printf '\n\033[1m== %s\033[0m\n' "$*"; }

say "The $LANG_NAME app, from the starter kit"
rm -rf "$APP"
mkdir -p "$APP"
cd "$APP"
git init -q
# As the README starts: the entries first, then the app made around them.
highlevel init --lang "$LANG_NAME"
highlevel new --from "$KITS/$LANG_NAME-react"

say "The example's entries, and every module"
cp -r "$ROOT/examples/shop/highlevel/." highlevel/
# The example is written for PHP; the app is in this language too.
if [ "$LANG_NAME" != php ]; then
    sed -i "s/\"targets\": \[\"php\"\]/\"targets\": [\"php\", \"$LANG_NAME\"]/" highlevel/app.json
fi
for module in $(highlevel modules --json | jq -r '.modules[].name'); do
    highlevel add module "$module" > /dev/null
done
highlevel check

say "The code"
if [ "$LANG_NAME" = php ]; then
    # The example searches with Scout, and keeps its analytics apart.
    composer require --no-interaction --quiet laravel/scout meilisearch/meilisearch-php
    touch database/analytics.sqlite
fi
highlevel apply --lang "$LANG_NAME"
if [ "$LANG_NAME" = go ]; then
    go mod tidy
fi
npm run build

say "The code, as the language's formatter writes it"
case "$LANG_NAME" in
    php) vendor/bin/pint --test ;;
    go)
        unformatted=$(gofmt -l $(git ls-files --cached --others --exclude-standard '*.go'))
        if [ -n "$unformatted" ]; then
            printf 'gofmt would change:\n%s\n' "$unformatted"
            exit 1
        fi
        ;;
    rust) cargo fmt --check ;;
esac

say "Every case, against the $LANG_NAME app"
highlevel conform --lang "$LANG_NAME"
