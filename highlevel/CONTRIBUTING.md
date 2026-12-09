# Developing Highlevel

Highlevel is one Rust crate. Build it with `cargo build`; the binary is `target/debug/highlevel`. The console's files and the kit files it writes into apps are compiled into the binary, so build again after changing them.

The kit files are under `src/gen/kit/`: `php/`, `go/` and `rust/` hold each language's own, with the Rust conformance host in `rust_host/`; `react/` holds the components every app's pages are made of; `shell/` holds php-react's shell, which Highlevel writes into Go and Rust apps; and `shared/` holds what Go, Rust and the dry run take from Laravel: what `Str::ascii` makes of each letter, and its error page.

The source is not run through `rustfmt`: keep to the style of the lines around a change.

## The tests

```
cargo test
```

A few unit tests also read the starter kits' own files, where they find them: clone [shadcn/laravel-starter-kits](https://github.com/shadcn/laravel-starter-kits) beside this repository, or set `HIGHLEVEL_KITS` to the clone.

The unit tests cover the source reader, the checker, every kind of step, the standard functions, the app manifest, the operations, the OpenAPI document, the change watcher, the dry run, the MCP tool table, the console's guard on its API and the reading of an agent's output.

`tests/cli.rs` drives the binary through whole projects:

- check, plan, apply, a second apply that changes nothing, a new field that produces a second migration, an escaped file, a destructive change, every edit command and checked writes;
- dry runs, the tests of actions (written, played, failing when the steps change, following a rename) and direct calls of functions;
- a `dev` session with its console, and a job run, against a stand-in (a fake) for PHP;
- the pages on a stand-in for the starter kit: tokens set, refused, imported from a shadcn theme and exported, the stylesheet, the kit wired once, the pages taken away again; pages composed block by block and read from sample records;
- a conversation with the MCP server, and an agent's first minute in an empty folder;
- the console's HTTP API from an empty folder to an applied app, with an agent run, resumed and stopped against a stand-in for Claude Code.

`tests/first_run.rs` covers `new`, `init` and `doctor` against stand-ins for the kits and their installers, the console's Make the app, run to the end and stopped, and the questions `init` and `new` ask at a terminal, which `script` gives them on Linux. `tests/tutorial.rs` runs the [tutorial](docs/tutorial.md) as it is written.

`tests/console/walk.js` drives the console in a real browser (Node with Playwright and Chromium): the wizard from an empty folder to a storyboard, every editor on the example app, refusals, the art board, the entry points and composing, the play button, the function library and its tests, the Design and Pages views, Review with and without an app, Make the app and its log when a step fails, an apply, an agent that changes the app through the MCP server while the storyboard follows, and the console in Arabic, right to left, and in Chinese.

```
cargo build && node tests/console/walk.js
```

`tests/e2e/run.sh` tests the generated PHP code against real databases. It builds a Laravel app, generates the example into it, and for each of SQLite, PostgreSQL, MySQL and MariaDB runs:

- Pint over every PHP file, after the first apply and again after the renames and changes;
- the migrations, the feature test of the API (sign-in, search, and actions that write, fail and roll back, loop and notify), and the tests Highlevel generates;
- the same searches answered by a real Meilisearch, and a call to every endpoint held to the generated OpenAPI document;
- a round of renames and column changes that must keep the data, a full rollback, and a job run by hand;
- a `highlevel dev` session in which a field added while the app is served reaches the API, the same through the console, and a dropped column that waits for consent given in the console.

The databases and Meilisearch run in Docker (`tests/e2e/docker-compose.yml`); PHP, Composer and the binary run on the host.

```
tests/e2e/run.sh              # every database
tests/e2e/run.sh pgsql        # one
```

To do the same by hand, apply the example inside a Laravel app, as `run.sh` does:

```
composer create-project laravel/laravel shop && cd shop
php artisan install:api          # Sanctum; then add HasApiTokens to App\Models\User
cp -r <this repository>/examples/shop/highlevel .
cp <this repository>/examples/shop/tests/Highlevel*Test.php tests/Feature/
highlevel apply
highlevel doctor                 # lists the steps above and below, and checks them
touch database/analytics.sqlite  # the second connection's database
php artisan migrate
```

Then run `php artisan test --filter=HighlevelTest`. While `phpunit.xml` keeps the default database in memory, as a new app's does, the `analytics` connection is in memory too.

## The console's languages

The console's words are in `src/console/i18n/`, one catalogue for each language, keyed by the English sentence. In the scripts, a sentence is written with `t('…')`, with `{name}` for what is put in it, and a counted one with `t.n(n, 'one …', '{n} …')`; a sentence the server sends to the page is marked in Rust with `said!("…")`, and the page shows it with `t.sent()`. `tests/console_words.rs` finds every sentence written these ways and fails until each catalogue says it, with the same placeholders and the same code in backticks, and every counted one in each of the language's plural forms. It also fails on a catalogue entry no sentence uses any more.

```
cargo test --test console_words
```

So a change to the console's English means a change to its ten catalogues: write the English, then each language's sentence. English needs no catalogue of its own.

## Conformance

`highlevel conform --lang php|go|rust` plays every dry run of an app against that app running, over HTTP, and holds each answer, write, mail, job and event to it. Run it in an app generated from `examples/shop/highlevel/` (with its native functions copied in for Rust): every case must pass in all three languages. `tests/modules/run.sh php|go|rust` makes one, with every module added too, from a checkout of the starter kits named by `HIGHLEVEL_KITS`, and runs it. See [conformance](docs/conformance.md) and [the conformance hosts](docs/conformance-hosts.md).

## Continuous integration

`.github/workflows/ci.yml` runs on every push and pull request:

- **Build and test**: `cargo build --all-targets` with warnings as errors, then `cargo test`;
- **The console in a browser**: `tests/console/walk.js`, with Playwright's Chromium;
- **A PHP app from `highlevel new`**: `new` run from nothing, with Composer, npm and the kit's own source from the network; `doctor` with nothing left to do; the app's tests; then the example's entries applied to it, its tests, and `conform --lang php`;
- **Every module, in each language**: `tests/modules/run.sh` once for each of PHP, Go and Rust, side by side: the example with every module added, made from the language's starter kit, held to the language's formatter (Pint, gofmt or rustfmt), then `conform`, which plays each module's action tests too;
- **End to end on each database**: `tests/e2e/run.sh` once for each of SQLite, PostgreSQL, MySQL and MariaDB, side by side, each with its database and Meilisearch in Docker.

## Releases

`.github/workflows/release.yml` builds the binaries and publishes them on a tag that names the version in `Cargo.toml`: for version 0.2.0, push the tag `v0.2.0`. A tag that names another version is refused before anything is built. The release's notes are that version's section of the changelog, so write it first.
