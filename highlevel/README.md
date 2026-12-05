# Highlevel

Describe an app in a small spec. Get ordinary Laravel code.

This is the v0.1 prototype: a single Rust binary that reads the spec in a project's `highlevel/` folder, checks it, and generates the back end of a Laravel PHP app.

```
domain Sales

entity Order
  number text unique
  status enum(draft, paid, shipped) = draft
  total money min(0) = 0
  customer -> Customer
  owner -> User

  policy
    list, create: authenticated
    show, update: owner(owner) or role(admin)
    delete: role(admin)

  on created -> job SendReceipt
```

```
schedule
  daily at 02:00 -> job PruneDrafts
```

## Try it

```
cargo build --release
./target/release/highlevel new shop          # a Laravel app with a highlevel/ folder
cd shop
highlevel add entity Order number:text:unique total:money
highlevel add policy Order "list, show, create, update: authenticated" "delete: role(admin)"
highlevel add resource Order
highlevel plan
highlevel apply
php artisan migrate
```

`examples/shop/highlevel/` is a complete spec: two domains, four entities, a second database connection, an API, two jobs, two schedules and two native functions with their PHP bodies. `examples/shop/tests/HighlevelTest.php` is a Laravel feature test for the app it generates.

## What v0.1 does

- **Spec**: domains, entities, relations, policies, hooks, named database connections, API resources, native functions, jobs, schedules.
- **Domains**: `domain Sales` groups a domain's models, policies, jobs and HTTP classes under `app/Domains/Sales/`.
- **Check**: every problem in one run, with file, line and a suggested fix.
- **Plan and apply**: shows the changes first; writes Eloquent models, observers, policies, events, listeners, queued jobs, console commands, middleware, form requests, API resources, controllers, routes, scheduler entries and migrations.
- **State as data**: `highlevel/state/` holds the whole app as JSON: the app manifest, the schema, every batch of schema changes, and the hash of every generated file. The state is checked before each plan and can be rebuilt from the batch records.
- **Registries**: the app manifest, `app.json`, is a set of registries named in Laravel's words (models, policies, events, listeners, jobs, commands, services, middleware, requests, resources, controllers, routes, schedules and more). The spec is only the front end: the code generators read nothing but the manifest, one class per registry entry. `highlevel registry` lists them.
- **Breaking API changes**: a removed route or field is caught by comparing with the app as last applied, and `apply` stops without `--allow-breaking`.
- **Migrations**: Highlevel writes them from the batch records; Laravel's migrator runs them.
- **Escaped files**: a generated file edited by hand is flagged, and `apply` stops until it is resolved or forced.
- **Native functions**: declaring one reserves its name in PHP, Go and Rust with a stub. A language can be generated only when every function is written in it.

Not yet: the logic language, UI generation, the console, `dev`, the agent interface over MCP, deploy, and the Go and Rust emitters. See the roadmap in `docs/cli.md`.

## Documents

- `docs/cli.md`: the command line, with what works now and what is planned.
- `docs/spec.md`: the spec language. Also copied into each project as `highlevel/skills/spec.md` for agents.

## Tests

```
cargo test
```

Unit tests cover the parser, the checker, the app manifest and the operations. `tests/cli.rs` drives the binary through a whole project: check, plan, apply, a second apply that changes nothing, a new field that produces a second migration, an escaped file, and a destructive change.

To test the generated code itself, apply the example inside a Laravel app:

```
composer create-project laravel/laravel shop && cd shop
php artisan install:api          # Sanctum; then add HasApiTokens to App\Models\User
cp -r <this repo>/examples/shop/highlevel .
cp <this repo>/examples/shop/tests/HighlevelTest.php tests/Feature/
highlevel apply
touch database/analytics.sqlite  # the second connection's database
php artisan migrate
```

Add `<env name="DB_ANALYTICS_DATABASE" value=":memory:"/>` to `phpunit.xml`, then run `php artisan test --filter=HighlevelTest`.
