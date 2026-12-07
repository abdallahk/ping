> Research notes for docs/v0.6.md, read from the three ports' documentation and source (Laravel PHP 13 with Sanctum 4, go.laravel.com 0.2.0, laravel-rust 0.2.0). Nothing here was run; the conformance suite is what settles each point.

# Data layer: what Laravel PHP, Laravel for Go and Laravel for Rust have in common

The goal: Highlevel generates one app in PHP, Go and Rust, and all three give the same HTTP answers and the same tables and rows. This report covers the data layer: connections, migrations, column types and JSON, models, queries, pagination, factories and seeders, search, and model events.

## Sources

Paths are shortened as follows:

| Short | Path |
| --- | --- |
| `GO` | `/root/go/pkg/mod/go.laravel.com@v0.2.0`. Docs are under `GO/docs/`. |
| `RS` | `/root/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/laravel-rust-0.2.0`. Docs are under `RS/docs/`. |
| `RSDB` | `.../laravel-rust-database-0.2.0/src` |
| `RSSE` | `.../laravel-rust-search-0.2.0/src` |
| `RSCORE` | `.../laravel-rust-core-0.2.0/src` |
| `HL` | `/home/user/ping/highlevel`: the generator, `src/gen/php*.rs` and `src/gen/kit/*.php`. |
| `APP` | `/tmp/claude-0/s/051810120375/scratchpad/e2e3`, the generated PHP app. The brief said `.../e2e3/app`, but the Laravel root is `e2e3` itself, with `app/`, `config/`, `database/` and `vendor/` (Laravel v13.45.0) inside it. |
| `Scout` | `APP/vendor/laravel/scout/src` |

## Verdicts

| Verdict | Meaning |
| --- | --- |
| **COMMON** | All three already behave the same, given that Highlevel writes the code shown. |
| **BRIDGE-IN-GO / BRIDGE-IN-RUST** | That port lacks something. Highlevel writes a small library into the generated app (like its PHP kit in `app/Highlevel/*.php`) that gives the port PHP's observable behaviour. Each one below names the library, the port APIs it uses, and the test that proves it. |
| **BRIDGE-IN-PHP** | PHP's own behaviour depends on the driver or the queue, or it is a bug, so there is no single PHP behaviour to copy. Highlevel changes its PHP output or kit to the behaviour the ports already share, and that becomes the reference. This is still a bridge: a small generated change, not a cut in features. |
| **NARROW** | A bridge is genuinely impossible. The reason is given. |

## How the bridges are proven

Each bridge has its own test, listed with the bridge. On top of those, I recommend one shared conformance suite:

1. Highlevel already writes PHP feature tests. It also exports **golden fixtures** from the PHP app: each request and its response, and per table a dump of `SELECT * ... ORDER BY id`. On SQLite the dump also records `typeof(col)` for every column.
2. The Go and Rust apps replay the same requests against the same frozen clock (2026-01-15 09:00, spec.md:705).
3. They byte-compare the responses and the table dumps.

The bridge libraries are referred to below as **`hl`**:
- Go: package `app/internal/highlevel`.
- Rust: module `crate::highlevel`.

---

## 1. Drivers and named connections

| # | What Highlevel needs | Laravel PHP | Go | Rust | Observable differences | Verdict |
|---|---|---|---|---|---|---|
| 1.1 | Drivers: sqlite, pgsql, mysql, mariadb (and sqlsrv, which Highlevel lists) | All five through PDO (`APP/config/database.php`) | The `DATABASE_URL` scheme picks the driver. Register drivers with `Drivers: []db.Driver{postgres.Driver}` from packages `db/postgres`, `db/mysql`, `db/sqlite` (GO/docs/database.md:45-93). No sqlsrv. | Cargo features `database-postgres`, `database-mysql` (MySQL and MariaDB), `database-sqlite`. URL schemes `postgres://`, `mysql://`, `mariadb://`, `sqlite:` (RS/docs/database.md:45-88). No sqlsrv. | sqlsrv exists only in PHP. | **COMMON** for 4 drivers. **NARROW** for sqlsrv: a bridge would be a whole new driver and SQL grammar in each port, not a kit file. Highlevel should refuse `sqlsrv` in `app.json` when it targets Go or Rust. |
| 1.2 | The default connection, from the environment | `DB_CONNECTION` plus `DB_*` (`config/database.php:20`) | `DATABASE_URL`, with an optional `DB_CONNECTION` naming an entry of `cfg.Database.Connections` (database.md:45-140) | `DB_CONNECTION` (the name) and `DATABASE_URL` (RS database.md:45-52, 93-111) | Only the variable names differ. Nothing shows over HTTP. | **COMMON**. Highlevel writes each port's `.env.example`. |
| 1.3 | A named connection `analytics`, set from `DB_ANALYTICS_*` | Merged from `APP/config/highlevel.php:13-21`: `'driver'=>'sqlite','url'=>env('DB_ANALYTICS_URL'),'database'=>env('DB_ANALYTICS_DATABASE', database_path('analytics.sqlite')),'foreign_key_constraints'=>true` | `cfg.Database.Connections["analytics"] = config.Connection{URL: env.String("DB_ANALYTICS_URL", "sqlite:database/analytics.sqlite")}` (database.md:98-140) | `database.add_connection("analytics", ConnectionConfig::new(env.get("DB_ANALYTICS_URL").unwrap_or(..)))` inside `#[config::section] fn database(env)` (RS database.md:93-111) | PHP's fallback is a file path. The ports need a URL, so Highlevel writes the same file as the default URL. | **COMMON** |
| 1.4 | A model pinned to a connection (`PageView` on `analytics`) | `protected $connection = 'analytics'` | **None per model.** The connection travels in the context: `db.Connection(ctx, "analytics")` returns a ctx whose queries, models and transactions run there (database.md:842-870; source `GO/db/context.go:99-101`). | `#[model(connection = "analytics")]` (RS models.md:113-135) | In Go, any generated call that forgets to switch the ctx queries the default database and fails with a 500 (no such table). | Go: **BRIDGE-IN-GO**. Rust: **COMMON**. |
| 1.5 | Transactions on a named connection | `DB::connection('analytics')->transaction(fn)` (php.rs `handle_body`) | `db.Transaction(db.Connection(ctx,"analytics"), func(ctx) error{...})` (database.md:668-767) | `db::connection("analytics")?.transaction(async \|tx\| ..)` (RS database.md:723-857) | none | **COMMON** |
| 1.6 | A relation across connections: `PageView.customer` (analytics) to `Customer` (default) | Highlevel overrides `newRelatedInstance` so the related query runs on the related model's own connection (`APP/.../Analytics/Models/PageView.php`). Without the override, Laravel would query `customers` on analytics. | `With("customer")` and `model.Related` run on the ctx's connection (model-relationships.md:427-470, 570-631), so they look for `customers` on analytics. | An eager load moves the related query onto the parent's connection unless the related model names its own: `on_parents` (RSDB/model/relation.rs:2335-2342) and `__Connection::relate` (RSDB/model/query.rs:58-67). `Customer` names none (`On::Default`), so it is queried on analytics. | Without a bridge, Go and Rust answer 500 "no such table: customers" for any list that loads the relation. | **BRIDGE-IN-GO, BRIDGE-IN-RUST** |

**Bridge 1.4 (Go): `hl.On`**
- A generated registry `var connections = map[reflect.Type]string{reflect.TypeFor[models.PageView](): "analytics"}`.
- `func On[M any](ctx context.Context) context.Context`, which returns `db.Connection(ctx, name)` for a pinned model and ctx unchanged otherwise.
- Every generated controller, action step, factory call and test wraps a model operation as `model.Create(hl.On[models.PageView](r), &pv)`. Requests stay on `r` for default-connection models.
- **Test:** a feature test creates a PageView through the API and asserts `client.OnConnection("analytics").AssertDatabaseCount("page_views", 1)` (GO/docs/testing.md:892-895), and that the default connection has no `page_views` table (`schema.HasTable`).

**Bridge 1.6 (Go and Rust): `hl.LoadBelongsTo`**
- Do not declare a cross-connection relation as a framework relation. Generate the foreign key as a plain field: `CustomerID *int64` in Go, `customer_id: Option<i64>` in Rust.
- The helper collects the ids, queries the target model on its own connection, and returns a map from id to record.
  - Go: `model.Query[models.Customer]().WhereIn("id", ids).Get(rootCtx)`, where `rootCtx` is the request ctx kept on the default connection.
  - Rust: `Customer::query().filter(Customer::id.is_in(ids)).get()`, which runs on `On::Default` (RSDB/model/query.rs:28-34).
- Resources read `customer.name` from the map.
- Filters on the foreign key (`?customer=5`) stay a plain `eq` on the column, which is COMMON.
- Highlevel must never generate `whereHas` across connections. PHP cannot do it either, because they are separate databases.
- **Test:**
  - Create a Customer on default and a PageView on analytics with its `customer_id`.
  - List and show page views, with and without the filter, and compare the JSON with the PHP golden response.
  - Add a negative test that uses a framework eager load on purpose and expects the error, so a future port change becomes visible.

---

## 2. Migrations

| # | What Highlevel needs | Laravel PHP | Go | Rust | Observable differences | Verdict |
|---|---|---|---|---|---|---|
| 2.1 | Registration and order | Files in `database/migrations`, run in filename order. Highlevel names them `2026_01_01_{batch:06}_highlevel_batch_{n}[_analytics].php` (php.rs `migrations()`). | `var All = []db.Migration{{Name: "...", Run: fn}}` registered with `Migrations: migrations.All` and run in ascending `Name` order (migrations.md:265-292; `GO/db/migrate.go:28-44`) | `laravel::db::migrations!(fn migrations = "database/migrations")` with `.with_migrations(migrations())`. One `.rs` file per migration with `pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()>`. Tracked by filename without `.rs`. Subdirectories are not scanned (RS migrations.md:45-70, 95-110, 245-260). | none, if the names match | **COMMON**. Generate identical names. |
| 2.2 | Recording and batches, with analytics tables in the analytics database | One `migrations(id, migration, batch)` table on the **default** connection, even for `..._analytics.php`. That file's `protected $connection='analytics'` only routes its DDL, and `Schema::connection('analytics')` is used inside it. | The same table shape (`Increments("id")`, `String("migration")`, `Integer("batch")`), and one batch per `migrate` run (migrations.md:208-219). `migrate --database x` runs **the same list** on x, and "Each connection keeps its own `migrations` table" (migrations.md:240-249). Migrate holds a lock (:260). | The same. `--database` makes that connection the default while the command runs (RS migrations.md:187-198, 222-226). No distributed lock (:237). | With `--database analytics`, the analytics database gets its own `migrations` table and the default table lacks those rows: different tables and rows. Running the whole list on each connection would also create every table in both databases. | **BRIDGE-IN-GO, BRIDGE-IN-RUST** |
| 2.3 | Rollback and `down()` | `down()` in every batch, wrapped in `disableForeignKeyConstraints`. Available through `migrate:rollback`. Highlevel's own workflow never rolls back: batches only move forward (spec.md:696, and no rollback in `src/gen`). | Forward-only: "there's no `down` function or rollback command" (migrations.md:113-126) | Forward-only (RS migrations.md:95-110) | `migrate:rollback` exists only in PHP. It never changes HTTP answers. | **BRIDGE-IN-GO, BRIDGE-IN-RUST** (optional, low priority). See the design below. |
| 2.4 | Create a table, add a column, drop a column | `Schema::create/table`, `dropColumn` | `schema.Create(ctx, "t", func(table *schema.Blueprint){...})`, `schema.Alter(...)`, `table.DropColumn` (schema.md:44, 88-98, 285-294) | `tx.schema().create("t", \|table\| ..)`, `.alter(..)`, `table.drop_column(..)` (RS schema.md:67-97, 291-306) | none | **COMMON** |
| 2.5 | Change a column in place. When the column becomes required, existing NULLs are filled first. | `DB::table()->whereNull(col)->update([col=>default])`, then `dropUnique([col])` / `dropIndex`, then `column(...)->change()`, then the new index (php.rs `change_column`) | `.Change()`, plus `.Using("x::date")` on PG (schema.md:263-280). Fill with `db.Table(t).WhereNull(col).Update(ctx, db.Values{...})`. | `.change()`, plus `.using(db::raw!(..))`. ".change() replaces the column's full definition" (RS schema.md:268-288). Fill with `db::table(t).filter(col(c).is_null()).update(..)`. | none, if every modifier is written out again (all three replace the whole definition) | **COMMON** |
| 2.6 | SQLite table rebuilds | Laravel rebuilds the table for `change()` and foreign keys | "SQLite rebuilds the table for changes, keeping rows and indexes" (schema.md:98) | "Laravel rebuilds the table automatically while preserving its rows and indexes" (RS schema.md:97) | Rows are the same. The DDL text in `sqlite_master` may be spelled differently: check it against the golden dumps. | **COMMON**. Verify the DDL by fixture. |
| 2.7 | Rename a column or table, carrying indexes and foreign keys along | `dropForeign`, then `renameColumn`, then `renameIndex` for `{t}_{c}_unique/_index`, then the foreign key again. Tables: drop the foreign keys, `Schema::rename`, rename the indexes, add the foreign keys again. | `RenameColumn`, `RenameIndex(from,to)`, `DropForeign("posts_user_id_foreign")`, `Foreign(col).References(t,"id")`. "Renaming a table does not rename indexes or foreign keys" (schema.md:113, 285-294, 324-387) | `rename_column`, `rename_index(from,to)`, `drop_foreign(name or [cols])`, `schema().rename(a,b)` with the same caveat (RS schema.md:100-110, 291-306, 353-366, 370-406) | none, given the same explicit sequence | **COMMON** |
| 2.8 | Indexes and unique | `->unique()`, `->index()`, `dropUnique([col])` (the array gives the conventional name) | `.Unique()`, `.Index()`. `DropUnique(name)` and `DropIndex(name)` take the **name** (schema.md:196-245, 324-351). | `.unique()`, `.index()`, `drop_unique(["c"])` or a name (RS schema.md:312-366) | Names are `{table}_{columns}_{kind}` in all three | **COMMON**. In Go, pass the conventional name as a string. |
| 2.9 | Foreign keys with no `onDelete` | `foreignId(col)`, and after all tables exist, `$table->foreign(col)->references('id')->on(t)` | `ForeignID(col)`, then `Foreign(col).References(t,"id")` (schema.md:356-387). SQLite foreign keys are turned on (database.md:93). | `foreign_id(col)`, then `foreign([col]).references(t,["id"])` (RS schema.md:370-406). SQLite foreign keys are on by the sqlx default (not stated in the docs; deferral is in `RSDB/db/schema.rs:280`). | none: the database's default action everywhere | **COMMON** |
| 2.10 | Turn foreign-key checks off for drops | `Schema::disableForeignKeyConstraints()` | `schema.WithoutForeignKeyConstraints` (schema.md:395-412) | `.schema().without_foreign_key_constraints(async \|_\| ..)` (RS schema.md:408-425) | none | **COMMON** |

**Bridge 2.2 (Go and Rust): one migration list, with each table's DDL routed to its connection**

This is exactly how PHP does it. All migrations stay in **one list run on the default connection**, so they are recorded in one `migrations` table with PHP's names and batches. The analytics entry routes its own DDL:
- Go: `Run: func(ctx context.Context) error { a := db.Connection(ctx, "analytics"); return db.Transaction(a, func(a context.Context) error { return schema.Create(a, "page_views", ...) }) }`.
- Rust: `pub async fn migrate(_tx: &mut AnyTransaction<'_>) -> laravel::Result<()> { db::connection("analytics")?.transaction(async |tx| tx.schema().create("page_views", |t| ..).await).await }`.

PHP likewise runs the analytics DDL in its own transaction on the analytics connection.

Tests:
1. Migrate two empty SQLite files.
2. Compare `sqlite_master` of both, and `select migration, batch from migrations` on default, with PHP's golden dump.

Test isolation needs the same idea. Go's `laraveltest.RefreshDatabase` handles only the default connection (`GO/laraveltest/database.go:25-58, 245-262`), and Rust's `refresh_database` reads only `DATABASE_URL` (RS testing.md:745-775). PHP's `HighlevelTestCase` points named connections at `:memory:` or wipes them (`HL/src/gen/php_tests.rs:144`).
- The bridge adds `hl.FreshConnections(ctx)` to the test bootstrap: a per-test analytics SQLite file or `:memory:` URL, plus the analytics DDL replayed through the same functions, ignoring the records.
- Each test then truncates the analytics tables, because no transaction spans two databases.
- **Built in Go, more simply:** `RefreshDatabase` migrates with a context that carries the configuration and the test database but not the application, so `db.Connection` panics there. The kit's `highlevel.Connect` leaves a named connection out of the configuration while `APP_ENV` is `testing` and its `DB_<NAME>_URL` is not set, and `highlevel.On`, which the migration and every query on that connection go through, gives the test database in its place. The tables are made in the test database and rolled back with each test, with no truncation and no second database. A test that sets `DB_<NAME>_URL` (the conformance host does) has the connection as the app has it.

**Bridge 2.3 (optional): rollback**
- Highlevel writes `Down` functions for each batch into its own list, next to the forward list.
- It adds a console command `highlevel:rollback`:
  1. Read `select max(batch)` and its rows: Go `db.Select`, Rust `db::table("migrations")`.
  2. Run the `Down` functions in reverse name order inside `schema.WithoutForeignKeyConstraints` (Go) or `without_foreign_key_constraints` (Rust).
  3. Delete those rows.
- **Test:** migrate, roll back, and compare the schema dump with the golden dump taken before that batch.
- Alternatively, declare rollback PHP-only. It never changes HTTP answers or the forward schema.

---

## 3. Column types and JSON formats

### 3a. DDL per Highlevel type

Sources: php.rs `column()`, the Go grammar in `GO/db/schema_grammar.go:555-760`, and the Rust grammar in `RSDB/db/schema/compile.rs:770-905`.

| Highlevel type | PHP column | Go | Rust | Differences | Verdict |
|---|---|---|---|---|---|
| text | `string` gives `varchar(255)`, or `varchar` on SQLite | `String` gives the same | `string` gives `varchar(255)` (compile.rs:780, 829), or `varchar` on SQLite (:888) | none | **COMMON** |
| longtext, richtext | `text` | `Text` | `text` | none | **COMMON** |
| integer | `integer` | `Integer` | `integer` | none | **COMMON** |
| decimal, money | `decimal(n,12,4)` or `decimal(n,12,2)`. SQLite has `numeric` affinity. | `Decimal(n,12,4)`. SQLite `numeric` (schema.md:136-183) | `decimal(n,12,4)` gives `decimal(12, 4)`, or `numeric` on SQLite (compile.rs:795, 853, 895) | none | **COMMON** |
| boolean | `boolean`: `tinyint(1)` on MySQL and SQLite, `boolean` on PG | the same | the same (compile.rs:796, 854, 896) | none | **COMMON** |
| enum | `string`: no enum type and no check constraint | use `String`, **not** `Enumeration` | use `string`, **not** `enumeration` (that adds a `check (... in ...)`, compile.rs:798, 898) | none, if the generator uses string | **COMMON** |
| tags, keyvalue | `json`, nullable. SQLite stores it as `text`. | `JSON`, which is `text` on SQLite | `json`, which is `text` on SQLite (compile.rs:803, 857, 891) | none in DDL. The stored *text* differs: see 3b. | **COMMON** (DDL) |
| date | `date` | `Date` | `date` | none | **COMMON** |
| datetime | `dateTime`: `datetime` on MySQL, `timestamp(0) without time zone` on PG, `datetime` on SQLite | `Timestamp`/`DateTime` with precision p: `datetime(p)` on MySQL, `timestamp(p) without time zone` on PG. **p defaults to 6** (database.md:145-170). | `timestamp`/`date_time`: the same, p from `DB_TIME_PRECISION` (RS database.md:126-148; compile.rs:806-807, 859, 904) | `(6)` instead of `(0)`, and microseconds in the rows | **BRIDGE-IN-GO, BRIDGE-IN-RUST** (3c) |
| `created_at`, `updated_at` | `timestamps()` gives nullable `timestamp(0)`: the **TIMESTAMP** type on MySQL, `timestamp(0)` on PG, `datetime` on SQLite | `Timestamps()` is nullable `datetime(p)` on MySQL (schema.md:151) | `timestamps()` is nullable `datetime(p)` on MySQL (RS schema.md:157) | On MySQL, TIMESTAMP and DATETIME differ: TIMESTAMP only covers 1970 to 2038 and converts with the session time zone. Not visible in HTTP answers. | **BRIDGE-IN-PHP**, recommended: generate `$table->dateTime('created_at')->nullable(); $table->dateTime('updated_at')->nullable();` (Eloquent does not care). The alternative bridge in the ports, raw `ALTER ... MODIFY created_at TIMESTAMP NULL` through `db.Exec` or `db::raw!` on MySQL only, is uglier. |
| belongs_to (`fk:`) | `foreignId`: unsigned bigint on MySQL, bigint elsewhere | `ForeignID` | `foreign_id` | none | **COMMON** |
| a cross-connection reference (`ref:`) | `unsignedBigInteger()->index()` | `BigInteger(c).Unsigned().Index()` (schema.md:140, 203) | `big_integer(c).unsigned().index()` (RS schema.md:139, 196) | none | **COMMON** |
| file, image | `string` holding the path | `String` | `string` | none in the database | **COMMON** for the column. The JSON link is `Files::link`, a signed URL: that is the storage and URL area, not this one. |

### 3b. Values in rows and in JSON

| # | What Highlevel needs | Laravel PHP | Go | Rust | Observable differences | Verdict |
|---|---|---|---|---|---|---|
| 3.1 | Decimal and money in a response: **text with the model's scale**, `"19.90"` and `"19.9000"` (spec.md:597) | Cast `decimal:2` or `decimal:4` on **read** gives `BigDecimal::of($v)->toScale(n, RoundingMode::HalfUp)` (HasAttributes.php:1558). The value is **not** cast on write, which handles only dates, JSON, enums, class casts and encryption (HasAttributes.php:1092-1135). | `numeric.Decimal`: JSON is a string that keeps its scale (database.md:526-588). Scanning SQLite's REAL or INTEGER uses `FormatFloat(-1)`, so the value is `"19.9"` or `"20"`. `Round(places)` rounds half away from zero and pads (`GO/numeric/numeric.go:227-238`). | `laravel::numeric::Decimal`: JSON is a string (`RSCORE/numeric.rs:284`). SQLite REAL is decoded as `"19.9"` (RSDB/db/neutral/row.rs:655-695). **`round()` is half-even** and `with_scale()` truncates (`RSCORE/numeric.rs:161-172`). | From SQLite, Go and Rust answer `"19.9"` or `"20"` where PHP answers `"19.90"`. Rust's rounding also differs from PHP's: 1.005 becomes `"1.00"` in Rust and `"1.01"` in PHP. On PG and MySQL the column scale already matches. | **BRIDGE-IN-GO, BRIDGE-IN-RUST** |
| 3.2 | Decimal values stored in rows | The raw input is stored. On SQLite, 19.999 stays as REAL 19.999. PG and MySQL round it to the column scale on insert. | The raw input is stored the same way | The same | The same in all three, but it differs **per driver** | **COMMON**. Recommendation: Highlevel adds the validation rule `decimal:0,2` or `decimal:0,4` in all three, so no row can carry extra digits on SQLite. That belongs to the validation area. |
| 3.3 | Datetime in a response | Carbon `jsonSerialize` → `toJSON()` → `toISOString()` gives **`2026-01-15T09:00:00.000000Z`**: UTC, always 6 fraction digits (vendor nesbot `Serialization.php:207-219`, `Converter.php:451-466`) | `time.Time` JSON is RFC 3339 nano, which gives `2026-01-15T09:00:00Z`, with the trailing zeros dropped (time.md:317) | `Timestamp` serialises as RFC 3339 `"2026-10-05T19:30:00Z"` (RS time.md:270) | `.000000Z` against `Z`, and microseconds when the time precision is 6 | **BRIDGE-IN-GO, BRIDGE-IN-RUST** (3c) |
| 3.4 | Datetime in a row on SQLite | `Y-m-d H:i:s`, so `2026-01-15 09:00:00` | `bindTime` writes `t.UTC().Format("2006-01-02 15:04:05.999999999")` after truncating to the precision, so `2026-01-15 09:00:00` at precision 0 (`GO/db/values.go:95-108`) | A `Timestamp` is written as **`2026-01-15T09:00:00+00:00`** (RSDB/db/neutral/temporal.rs:190-198). A `civil::DateTime` is written as `2026-01-15 09:00:00` (:182-188). | Rust rows differ on SQLite. They also sort and compare differently as text against hand-written SQL. | **BRIDGE-IN-RUST** (3c) |
| 3.5 | Datetime input with an offset, `2026-01-15T10:00:00+02:00` | `fromDateTime` formats **without converting to UTC**, so it stores `2026-01-15 10:00:00` and reads it back as 10:00Z. That is two hours off: a Laravel quirk (HasAttributes.php:1581-1625, 1644-1648). | Parsed into `time.Time` and stored in UTC: `08:00:00` | Stored in UTC: `08:00:00` | Different rows **and** responses for any input with a non-UTC offset | **BRIDGE-IN-PHP**, recommended: an `hl` cast `UtcDateTime` in the PHP kit, `set: Date::parse($v)->utc()`. The alternative bridge in the ports, which would reproduce PHP by keeping the wall time and dropping the offset, is possible but copies a bug. |
| 3.6 | Date field (a day) in a response | `date:Y-m-d` affects only `toArray()`. Highlevel's JsonResource returns the Carbon itself, so the field is **probably `2026-01-15T00:00:00.000000Z`**. This is inferred from the source; the example app has no date field to try it on. | `date.Date` gives `"2026-01-15"` (`GO/date/civil.go`) | `civil::Date` gives `"2026-01-15"` | The format differs. In PHP, an app time zone other than UTC would also move the day. | **BRIDGE-IN-PHP**, recommended: generate `'due' => $this->due?->toDateString()`. Otherwise the Go and Rust bridges write `YYYY-MM-DDT00:00:00.000000Z`. |
| 3.7 | Text written to JSON columns (tags, keyvalue) | `Json::encode($v, 0)`, which is `json_encode` with no flags: `/` becomes `\/` and non-ASCII becomes `é` (HasAttributes.php:1432; `Casts/Json.php:24-28`; checked: `json_encode(["a/b é <"])` gives `["a\/b é <"]`) | `encoding/json` escapes `<>&` as `<` and keeps UTF-8 and `/` as they are | `serde_json` keeps UTF-8, `/`, `<` | The stored text differs on SQLite and PG (`json`, unlike `jsonb`, keeps the text), and so would any raw export. MySQL's JSON type normalises it. | **BRIDGE-IN-GO, BRIDGE-IN-RUST**: `hl.PhpJSON` |
| 3.8 | Key order of keyvalue objects | A PHP array keeps insertion order, both stored and in responses | `map[string]any` is marshalled with **sorted** keys | `HashMap` order is random. `serde_json::Map` is sorted unless the `preserve_order` feature is on. | Key order differs in rows and responses | **BRIDGE-IN-GO, BRIDGE-IN-RUST**: an ordered key-value type |
| 3.9 | Empty tags and keyvalue | Model `$attributes` `'labels' => '[]'`, `'specs' => '{}'`. The resource uses `$this->labels ?? []` and `(object) ($this->specs ?? [])`. | A nil slice or map is marshalled as `null` | `Json<Vec<_>>` → `[]`. A `None` must be defaulted. | `null` against `[]`/`{}`, in rows and responses | **BRIDGE-IN-GO** (small). Rust: **COMMON** once the field type is right. |
| 3.10 | Booleans, enums, files, ids | `boolean` cast on read gives true/false; the others are strings and ints | `bool`, `string`, `int64` | `bool`, `String`, `i64` | none | **COMMON** |

### 3c. Bridges for section 3

**`hl.Money` and `hl.Dec` (Go and Rust)**
- Every generated resource renders a decimal field through `hl.Dec(value, scale)`. Its domain type is applied when the response is built.
  - Go: `v.Round(scale).String()`, built on `numeric.Decimal.Round`, which rounds half away from zero like Brick's `HalfUp`.
  - Rust: `numeric::Decimal` has no half-up mode, so the bridge implements it: `let s = sign(v) * Decimal::from_str("0.5e-{scale}")`, then `(v + s).with_scale(scale)` (`with_scale` truncates). It is built on `Decimal`'s `Add` and `with_scale` (`RSCORE/numeric.rs:5, 170`).
- **Test:** a table of inputs (`19.9`, `20`, `1.005`, `-1.005`, `0`, `12345678.12345`), written to SQLite and PG, compared with PHP's `BigDecimal::toScale` output.

**`hl.Time` (Go and Rust)**
- Pin the precision to 0 in the generated config: Go `TimePrecision: time.Second` or `DB_TIME_PRECISION=0` (database.md:145-170), Rust `.time_precision(0)` (RS database.md:126-148). The DDL then becomes `datetime` or `timestamp(0)`, and rows hold whole seconds, as in PHP.
- Go: `type Time struct{ time.Time }` with `MarshalJSON` giving `t.UTC().Format("2006-01-02T15:04:05.000000Z")`, and `Value`/`Scan` delegating to `time.Time` (custom types, database.md:452). Model fields use `hl.Time`. Check that Go's automatic timestamps accept a named type; if not, keep `time.Time` in the struct and format in the resource.
- Rust:
  - `#[derive(Newtype)] pub struct Time(civil::DateTime)` (RS database.md:378-390).
  - It implements `From<Timestamp>`, which is what automatic timestamps need (`__stamp<T: From<Timestamp>>`, RSDB/model/mod.rs:255), converting to UTC wall time.
  - It implements `Serialize` with `%Y-%m-%dT%H:%M:%S%.6fZ`.
  - Because it wraps a civil `DateTime`, SQLite stores `2026-01-15 09:00:00`, which fixes 3.4.
- **Test:** create with a frozen clock and assert the JSON `created_at` and the raw `select created_at` text on SQLite, PG and MySQL against the PHP golden output.

**`hl.PhpJSON` (Go and Rust)**
- An encoder that matches PHP's `json_encode($v, 0)`:
  - Escape `/` as `\/`.
  - Escape every non-ASCII rune as `\uXXXX`, using UTF-16 surrogate pairs above U+FFFF.
  - Do not escape `<>&`.
  - Write integral floats without `.0`; PHP prints `40`.
- Go: `json.Encoder` with `SetEscapeHTML(false)`, then a post-pass over string tokens.
- Rust: a `serde_json::ser::Formatter` whose `write_string_fragment` and `write_f64` are overridden.
- JSON columns become `hl.Tags` (a list) and `hl.Pairs` (ordered pairs), whose `Value`/`Scan` (Go) or `Newtype` encoding (Rust) uses this encoder.
  - `hl.Pairs` keeps insertion order. In Go it is a slice of key-value pairs with its own `MarshalJSON` and `UnmarshalJSON`. In Rust it is `indexmap::IndexMap`, or `serde_json::Map` with `preserve_order`.
  - Empty values encode as `[]` and `{}`, never `null`.
- **Test:** values with `/`, `é`, emoji, `<`, key order `{"b":1,"a":2}` and empty values. Assert the raw column text and the response against the PHP golden output.

---

## 4. Models

| # | What Highlevel needs | Laravel PHP | Go | Rust | Observable differences | Verdict |
|---|---|---|---|---|---|---|
| 4.1 | Mass assignment of validated input | `$fillable` plus `Model::create($request->validated())` | No `fillable`. The struct is filled by the generated code: `model.Create(r, &post)`. "Never validate request input directly into a model struct" (models.md:765-822). | No `fillable`. Fill structs `#[laravel::input(fills = Post)]` and `create!(Post { ..input })`. Required columns are checked at compile time (RS models.md:889-1023). | none: Highlevel writes the field list anyway | **COMMON**, in generated code |
| 4.2 | Defaults in memory (`$attributes`: `status => 'draft'`, `total => 0`) | Seen in the `store` response even before a re-read | A struct field set by the generated constructor, or `db:",default"` to read the database default back (models.md:55-75, 204-221) | `#[default]` reads the database default (RS models.md:55-81). Or set the value explicitly in `create!`. | none, if the generator writes the same defaults both into the migration and into the code that creates the record | **COMMON** |
| 4.3 | Casts (decimal, date, datetime, array, RichText) | The `casts()` array | Field types plus `hl` types | Field types plus `hl` types | See 3b. **RichText**: the PHP cast cleans HTML on write with `DOMDocument` and libxml (`APP/app/Highlevel/RichText.php:23-120`), so the stored HTML is libxml's serialisation. | **BRIDGE-IN-GO, BRIDGE-IN-RUST** for RichText. See below. |
| 4.4 | Automatic `created_at`/`updated_at` | Set on save | Set automatically (models.md:224-228) | Set automatically and truncated to the precision. The field type is generic over `From<Timestamp>` (RS models.md:203-207) | Precision and format only (3c) | **COMMON** with `hl.Time` |
| 4.5 | An update with no changes skips the write | `save()` with nothing dirty: no query and no `updated` event | `model.Update(r,&m, db.Values{..})` skips when nothing changed (models.md:935-967) | `update!(post { ..input })` skips when nothing changed (RS models.md:1234-1261) | none | **COMMON** |
| 4.6 | Relations: belongs_to, has_many | Eloquent relations | Tags `model:"belongs_to"`, `has_many`, `foreign_key=`; `model.Related[T]` (model-relationships.md:111-135, 427-470) | `#[belongs_to(foreign_key=..)] BelongsTo<T>`, `#[has_many] HasMany<T>`. Relations are never lazy (RS model-relationships.md:39-140). | Unloaded relations: the PHP resource reads `customer?->name` lazily, but Rust never loads lazily | **COMMON**, provided the generated resource eagerly loads exactly what it prints. Highlevel already computes `with`. |
| 4.7 | Eager loading | `->with([...])` | `.With("customer")`, `.WithQuery` (model-relationships.md:570-631) | `.with((Post::user, Post::comments))` (RS model-relationships.md:598-640) | Same queries | **COMMON**, except across connections (1.6) |
| 4.8 | Counts and aggregates over relations | Not used by Highlevel (`withCount` does not appear in `src/gen` or the kit) | `WithCount` with `model:"count"`, `WithSum/Avg/Min/Max/Exists` (model-relationships.md:634-700) | `with_count`, `with_sum/max/min/avg` (RS model-relationships.md:679-735) | none for now | **COMMON** (not needed) |
| 4.9 | Delete | `$record->delete()` fires `deleted`; 204 | `model.Delete` (models.md:1108-1135) | `delete`, `destroy` (RS models.md:1420-1460) | none | **COMMON** |

**Bridge 4.3, RichText (Go and Rust): `hl.CleanHTML`**
- A port of `RichText::clean` with the same KEPT, DROPPED and RENAMED tables, the attribute rules, and the rule that drops empty `p` elements.
- Go: `golang.org/x/net/html`. Rust: `html5ever` or `scraper`.
- It must reproduce libxml's `saveHTML` serialisation: void elements (`<br>`), entity output, attribute quoting.
- It runs in a model hook, which is the closest to a cast on write:
  - Go: `Creating(ctx) error` and `Updating(ctx, values db.Values) error` (models.md:1208-1274).
  - Rust: `#[model(hooks)]` with `creating(&mut Draft<Self>)` and `updating(&mut self, &Changes<Self>)` (RS models.md:1529-1576).
- **Test:** a corpus of about 100 HTML snippets (nesting, scripts, `javascript:` hrefs, entities, emoji, broken markup) cleaned by PHP into golden output and compared byte for byte. This is the riskiest bridge in the data layer, because of libxml's quirks with broken markup.

---

## 5. Queries

| # | What Highlevel needs | Laravel PHP | Go | Rust | Observable differences | Verdict |
|---|---|---|---|---|---|---|
| 5.1 | where `is`, `not`, `gt`, ... , `in`, null | `where`, `whereIn`, `whereNull` (php_steps.rs `query()`) | `WhereEq`, `WhereIn`, `WhereNull`, `WhereGroup` (models.md:414-475). An unknown column panics. | `eq/ne/lt/le/gt/ge/is_in/between/is_null` (RS models.md:496-552) | none | **COMMON** |
| 5.2 | contains, starts_with, ends_with (steps and the Blocks table search) | `whereLike($col, "%$v%")`, **unescaped**. `like` on SQLite (ASCII case-insensitive) and MySQL (by collation), `ilike` on PG (grammar: PostgresGrammar.php:97). | `WhereLike(col, pattern, caseSensitive)` with a pattern the caller supplies, unescaped; case-insensitive on all databases (models.md:414-475; queries.md:270) | `.like(p)` maps to `ilike` on PG (RS queries.md:226-244). `contains`/`starts_with`/`ends_with` **escape** `% _ \`. | A term containing `%` or `_` matches more rows in PHP | **COMMON**, if Go uses `WhereLike(c, "%"+v+"%", false)` and Rust uses `.like(format!("%{v}%"))`. The Rust `contains` family must not be used. |
| 5.3 | JSON: tags contain a value, JSON length | `whereJsonContains`. On SQLite: `exists (select 1 from json_each(..) where value is ?)` (SQLiteGrammar.php:219-224). `whereJsonLength`. | `WhereJSONContains`, `WhereJSONLength` (queries.md:391-410) | `json_contains` (scalar values work on SQLite; objects are rejected there), plus `path()` (RS models.md:238-328; queries.md:412-435) | Equal for the scalar tags Highlevel filters on | **COMMON**. Highlevel must not filter keyvalue by object containment on SQLite. |
| 5.4 | Sort with an allow-list, then `id` | `orderBy($c, dir)`, then `orderBy('id')` | `OrderBy`, `OrderByDesc` (models.md:600-615) | `.order_by(Post::x.desc())` | none. NULLs sort the same within one driver (SQL decides). | **COMMON** |
| 5.5 | Aggregates in actions (`Revenue` returns `string`) | `->sum('total')` returns `$result ?: 0`, whatever PDO gives: **float or int on SQLite** (`"1234.5"`, `"0"` once coerced to the `string` return type, checked with php: `(string)1234.50` is `1234.5`), **`"1234.50"` on PG and MySQL**. `avg` gives a driver-dependent number of digits. | `Sum[numeric.Decimal]` (queries.md:136-158) gives `"1234.5"` on SQLite and `"1234.50"` on PG. Empty gives 0. | `sum` returns `Option<Decimal>`; **`None` when no rows match** (RS queries.md:131-150). `count` returns u64. `avg` returns `Option<f64>`. | PHP itself differs by driver, and Rust differs on empty sets | **BRIDGE-IN-PHP** (pin the format) plus the same `hl.Dec` in Go and Rust. See below. |
| 5.6 | Page blocks' numbers (`Blocks::measure`) | `$value + 0`, then a JSON number. A PG string `"40.00"` becomes float 40, and `json_encode` prints `40` (checked). | `float64` marshals `40` and `1234.5` (shortest round-trip, like PHP) | `serde_json` prints an `f64` 40.0 as **`40.0`** | Rust prints `40.0` where PHP prints `40` | **BRIDGE-IN-RUST**: a number type serialised through `hl.PhpJSON`, which writes an integral float as an integer. Go: **COMMON**. |
| 5.7 | Group by a field (Blocks `byField`) | `select(col)->selectRaw("sum(col) as aggregate")->groupBy(col)`, then `arsort` (stable) in PHP | `Select`, `SelectRaw`, `GroupBy` (queries.md:599-612) | `select`, `group_by` (RS queries.md:591-598) | Group order is the database's. The sort must be stable on ties. | **COMMON**, in the ported Blocks code (Go `slices.SortStableFunc`, Rust `sort_by`, which is stable) |
| 5.8 | Charts over time: bucketing by hour, day, week or month | **In PHP code**: rows are streamed with `cursor()` and bucketed with Carbon `startOf($unit)` (Blocks.php:217-224). No SQL date truncation is needed. | `Cursor` (queries.md:204) | `cursor` (RS models.md:692) | Week start (Carbon starts the week on Monday) and the app time zone must match | **COMMON** for the queries. The bucketing logic is part of the Blocks port (5.11). |
| 5.9 | Date windows (`within`: `>= from` and `< to`) | `where(date,'>=',from)->where(date,'<',to)` | `WhereGte`-style comparisons bound with `bindTime` | `ge`/`lt` on a `Timestamp` column | Comparisons on SQLite are textual. That is safe only if the stored format matches the bound format, which needs `hl.Time` in Rust (3.4). | **COMMON**, with the 3c bridge |
| 5.10 | Transactions, after-commit work, raw SQL | `DB::transaction`, `DB::afterCommit`, `->afterCommit()` on a dispatch | `db.Transaction`, `db.AfterCommit`, `db.Outside`, `db.Raw`, `SelectRaw/WhereRaw/OrderByRaw` (database.md:668-767; queries.md:751-786) | `db::transaction`, `db::after_commit`, `db::raw!`, `AssertSqlSafe` (RS database.md:723-857; queries.md:696-733) | none | **COMMON** |
| 5.11 | The Blocks kit (`window`, `within`, `measure`, `overTime`, `byField`, `table`, `groups`, `plain`) | `HL/src/gen/kit/Blocks.php`. `plain()` writes dates as DATE_ATOM (`+00:00`), which differs from the API's `.000000Z`. | Nothing built in | Nothing built in | Everything the page JSON shows | **BRIDGE-IN-GO, BRIDGE-IN-RUST**: port `Blocks` to `hl/blocks.go` and `hl/blocks.rs` on the APIs above. Copy `plain()`'s DATE_ATOM on purpose. **Test:** the page tests already compare each block with `highlevel page data`, so reuse that dry-run output as the golden data. |

**Bridge 5.5: pinning aggregate formats**
- Highlevel declares the format of each aggregate. A sum, min or max of money or decimal returns a string at the column's scale: `"1234.50"`, and `"0.00"` on an empty set. An avg returns a string at the column's scale.
- PHP kit: `Number::dec($v, $scale)`, which is `BigDecimal::of($v ?? 0)->toScale($scale, RoundingMode::HalfUp)`, used by the generated actions.
- Go and Rust: `hl.Dec(...)`. Rust adds `unwrap_or_default()` for an empty sum.
- **Test:** the action test runs on SQLite and PG, with an empty table and with values, and all three must match.

**Asides found while reading (PHP bugs, not port gaps)**
1. `Blocks.php:915` calls `self::betweenDates(...)`, which is defined neither in the kit nor in the generated `Blocks.php`. A table filtered by date crashes.
2. With search, `php.rs` `list_query` applies tag filters as `$query->whereJsonContains(...)` on a **Scout** builder, which has no such method, so `?search=x&label=y` would throw. Neither port's search allows JSON conditions either: "Compound conditions ... and SQL-only conditions ... aren't supported" (RS search.md:442-446).

---

## 6. Pagination

| # | What Highlevel needs | Laravel PHP | Go | Rust | Observable differences | Verdict |
|---|---|---|---|---|---|---|
| 6.1 | The list API | `XResource::collection($query->paginate($perPage))` with `$perPage = min(max((int) per_page, 1), 100)` | `model.Paginate[T](r, r.Page(n))` or `Paginate(r, r.Page(15))` (pagination.md:30-112) | `.paginate::<T>(n)` reads `?page` (RS pagination.md:30-121) | API names only | **COMMON** |
| 6.2 | **The exact JSON shape** | ResourceCollection over a LengthAwarePaginator: `{"data":[..],"links":{"first","last","prev","next"},"meta":{"current_page","from","last_page","links":[{"url","label","page","active"}],"path","per_page","to","total"}}`. `meta` is `Arr::except($paginator->toArray(), ['data','first_page_url','last_page_url','prev_page_url','next_page_url'])` in that key order (PaginatedResourceResponse). Labels are `&laquo; Previous` and `Next &raquo;`. | A **flat** `{current_page,data,first_page_url,from,last_page,last_page_url,links[{url,label,page,active}],next_page_url,path,per_page,prev_page_url,to,total}` (pagination.md:325-375; source `GO/pagination/pagination.go:485-520`). The same labels and `links` items. | The same flat shape (RS pagination.md:314-368; RSDB/pagination/mod.rs:551-588) | The envelope differs completely. It is the biggest HTTP difference in this area. | **BRIDGE-IN-GO, BRIDGE-IN-RUST**: `hl.ResourcePage` |
| 6.3 | Page links' query strings | Plain lists carry only `?page=N`: the path is `request()->url()`. **Scout searches** carry `->appends('query', $term)`, so `?query=rust&page=2` (Scout Builder.php:544-573). That is not the request's `search=` parameter, so following the link drops the search. | `r.Page` keeps only `?page` by default (pagination.md:187-198). `WithQueryString`, `Appends` and `WithPath` are available. **Search** pagination keeps the whole query string (search.md:415-426). | Only `?page` by default. `with_query_string` and `appends` are available (RS pagination.md:196-234). **Search** keeps the whole query string (RS search.md:462-490). | Search links: `query=` against the full request query. Encoding and parameter order: PHP uses `http_build_query` (RFC 1738, insertion order), Go's `url.Values.Encode` sorts keys. | **BRIDGE-IN-PHP**, recommended: `->appends('query', null)->withQueryString()` on every list, so that filters, sort, `per_page` and `search` survive paging. Then **BRIDGE-IN-GO, BRIDGE-IN-RUST** in `hl.PageURL` (below). |
| 6.4 | Parsing `page` and `per_page` | `page`: `FILTER_VALIDATE_INT` and at least 1, otherwise 1. `per_page`: `(int)` cast, so `"12abc"` gives 12 and `"abc"` gives 0, then clamped to 1..100. | `strconv.Atoi`, else 0, then `max(n,1)` (`GO/web/page.go:30-39`) | `parse::<u64>()` (RSDB/pagination/mod.rs:77-90) | Edge cases: `" 2"` and `"12abc"` for `per_page` | **BRIDGE-IN-GO, BRIDGE-IN-RUST**: `hl.PhpInt` |
| 6.5 | A page beyond the last | An empty `data`, `from` and `to` null, `current_page` as requested | `pagination.New(items,total,page)` (pagination.md:279-317) gives the same | `Paginator::new(items,total,per_page,page)` (RS pagination.md:260-305) | Verify with a golden fixture | **COMMON**, to be confirmed by fixture |
| 6.6 | Can the shape be customised? | Yes: `paginationInformation()` on the collection | Yes: `.Map` plus your own struct, or `pagination.New` (pagination.md:279-317) | Yes: `.map`, `Paginator::new`, and the accessors `current_page/last_page/total/url(n)/previous_page_url/next_page_url/on_each_side` (RS pagination.md:158-191) | none | **COMMON**, which is what makes 6.2 easy |

**Bridge 6.2 to 6.4 (Go and Rust): `hl.ResourcePage[T, R](p, mapItem)`**
- It returns a struct whose fields come in PHP's key order:
  - `data`: the items mapped through the generated resource.
  - `links`: `first: url(1)`, `last: url(last_page)`, and `prev`/`next` as null at the ends. Go's `PreviousPageURL()` returns `""` there and must be mapped to null; Rust's returns an `Option`.
  - `meta`: `current_page`, `from`, `last_page`, `links` (the paginator's own `Links()` or `links`, kept as they are), `path`, `per_page`, `to`, `total`.
- It is built on the paginators' accessors: Go pagination.md:147-182, Rust pagination.md:158-191.
- `hl.PageURL(path, rawQuery, n)` rebuilds the link the way PHP does:
  1. Keep the request's raw query pairs in their original order, minus `page`.
  2. Append `page=n`.
  3. Encode like PHP's `http_build_query`: space becomes `+`, `~` becomes `%7E`, and `a[]=1` becomes `a%5B%5D=1`.
- **Tests:**
  1. Golden comparison of page 1, a middle page, the last page, a page past the end, and `per_page` 1, 100 and 101.
  2. A search with filters whose values contain spaces, `~` and non-ASCII characters.
  3. A key-order check: compare the raw bytes, not the parsed JSON.

---

## 7. Factories and seeders

| # | What Highlevel needs | Laravel PHP | Go | Rust | Observable differences | Verdict |
|---|---|---|---|---|---|---|
| 7.1 | A factory per model whose values pass the model's rules (php_tests.rs:113) | `fake()->randomElement/numberBetween/randomFloat(4\|2)/boolean/date/dateTimeBetween('-1 year')->format('Y-m-d H:i:s')/safeEmail/paragraph/bothify/randomElements/safeColorName`. A belongs_to field gets `Target::factory()`. | `factory.New(func(fake *factory.Faker) models.X{..})`, `.For("user", User)`, `.State`, `.Sequence`, `Create(ctx)`, `InsertMany`, `fake.Unique()`. The faker has Name, Email, Word(s), Sentence, Paragraph, Number, Decimal, Float, Boolean, Pick, Between, PastDate, DateBetween, UUID, Alphanumeric, and is seeded by the test's name (factories.md). | `#[factory(X)] struct XFactory; fn definition(fake: &mut Faker) -> impl IntoCreate<X>`, `.count`, `.for_(X::rel, &m)`, `.sequence(\|b, fake, i\| ..)`, `fake.unique()`. The faker has `name, email, word(s), sentence, paragraph, number(r), decimal(r,2), float, boolean(pct), pick, past, between, past_date, date_between, uuid, alphanumeric`, and is seeded by the test's name (RS factories.md:30-135, 250-348, 482-532) | **The values differ**: three different random generators. So rows written by factories never match across ports. Only the shape and the rules match. | **BRIDGE-IN-GO, BRIDGE-IN-RUST, BRIDGE-IN-PHP**, but only if identical fixture rows are wanted (see below). Otherwise **COMMON** at the level of the rules. |
| 7.2 | Page tests: 8 records per model over the past year, frozen at 2026-01-15 09:00 (spec.md:705) | `PageTestCase` | Factories plus the clock | Factories plus the clock | The values come out of 7.1, so block numbers differ unless the values are deterministic | Same as 7.1 |
| 7.3 | A belongs_to factory across connections (PageView to Customer) | `customer_id => Customer::factory()` creates the Customer on its own connection | `.For` creates the parent on the ctx's connection, which would be analytics | With a plain foreign key field (1.6) there is no relation to `for_` | — | **BRIDGE-IN-GO, BRIDGE-IN-RUST**: the generated factory or test creates the parent first on the default connection and assigns its id, as 1.6 does |
| 7.4 | Seeders | Highlevel generates none. Only the kit's `DatabaseSeeder` and `UserFactory` exist. | `var All = []laravel.Seeder{{Name, Run}}`, `db:seed`, `migrate:fresh --seed` (seeding.md) | `#[seeder]`, `db:seed [name]` runs in one transaction, `--database` (RS seeding.md:52-255) | none | **COMMON** (not needed) |

**Bridge 7.1 and 7.2 (all three): `hl.Fixture`**

This applies only if the page tests' golden numbers must be identical across ports. In my view they should, because the page tests compare blocks with the dry run.
- Highlevel generates **deterministic** factory values from the row index, instead of each language's faker. For example: `number = sprintf("ORD-%05d", i)`; `total = ((i*7919) % 100000)/100`; enum = `values[i % len]`; `created_at = now - (i*45 days % 365)`.
- It uses each port's sequence API:
  - PHP: `$this->sequence(fn (Sequence $s) => [...])`, or a `definition()` driven by a static counter.
  - Go: `.Sequence(func(_ *factory.Faker, m *models.X, i int){...})` (GO/docs/factories.md:224-235).
  - Rust: `.sequence(|b, _, i| ...)` (RS factories.md:250-263).
- Fakers stay available for fields no test reads.
- **Test:** the page tests of all three ports read the same block JSON.

---

## 8. Search (Scout)

| # | What Highlevel needs | Laravel PHP | Go | Rust | Observable differences | Verdict |
|---|---|---|---|---|---|---|
| 8.1 | Engines `database`, `collection` (in tests, spec.md:698-711) and `meilisearch` | Scout drivers: database, collection, meilisearch | `SEARCH_ENGINE` is `database`, `meilisearch`, `typesense`, `turbopuffer` or `discard` (search.md:66-84). **No collection engine.** A custom engine implements the `search.Engine` interface (`Upsert`, `Delete`, `Search`, `Flush`, `SyncIndex`, `DeleteIndex`) and is registered with `app.SearchEngine("name", e)` (search.md:799-838). | `SEARCH_ENGINE` is `database`, `meilisearch`, `typesense`, `turbopuffer` or `discard` (RS search.md:72-95). **No collection engine.** A custom engine implements `impl Engine` (`upsert`, `delete`, `search`, `flush`, `sync_index`, `delete_index`), registered with `app.search().extend("name", ..)` (RS search.md:885-976). | Tests: PHP uses collection; the ports' docs recommend the database engine (search.md:840-870; RS search.md:978-1010) | **BRIDGE-IN-GO, BRIDGE-IN-RUST** (collection) |
| 8.2 | Which fields are searched | `toSearchableArray()`. On database and collection it returns only the searched text fields (`Order`: `number`, `note`); on Meilisearch it adds the filterable and sortable fields (`APP/.../Sales/Models/Order.php:54-70`). | Struct tags `search:"text\|prefix\|fulltext\|filterable\|sortable\|weight=N"` (search.md:40-63) | `#[search]`, `#[search(text, filterable, sortable, prefix, full_text, weight=N)]` (RS search.md:193-237) | none, if the generator marks the same fields | **COMMON** |
| 8.3 | Database engine matching | `like` (`ilike` on PG) `%term%` over the searchable columns, **unescaped**. An id is matched only when the term is digits and `id` is searchable, which it never is in Highlevel (`Scout/Engines/DatabaseEngine.php`). | Case-insensitive `%terms%`, **escaping** `% _ \` (search.md:217-245; `GO/search/query.go:419-520`) | Case-insensitive `%terms%`, escaping `% _ \` (`RSSE/search/engine.rs:487-503`; `RSDB/db/builder/expr.rs:875-891`). On SQLite, a `full_text` field falls back to LIKE. | Only terms containing `%` or `_` | **BRIDGE-IN-GO, BRIDGE-IN-RUST** (edge case, low priority). See below. |
| 8.4 | Search ordering | Database engine: the explicit orders, then **always** `table.id desc`. Collection engine: the explicit orders if any, **else** `id desc`, with no tie-break after explicit orders (Scout CollectionEngine.php:106-113). Meilisearch: `sort` is the explicit orders only, ranked by `rankingRules ['sort','words',...]` from `config/highlevel.php`. | Database: explicit orders, then `OrderByDesc(key)` (query.go:419-520). Meilisearch: `sort` first in the ranking rules, **plus `id:desc` appended** as a tie-break (`GO/search/meilisearch/meilisearch.go:108-123, 208-210`). | Database: explicit orders, relevance on full-text fields, then `key desc` (`RSSE/search/engine.rs:508-516`). Meilisearch: `sort` first, plus `{key}:desc` (`RSSE/search/engines/meilisearch.rs:86-97, 155-162`). | Ties after an explicit sort on Meilisearch and collection: the ports break them by `id desc`, PHP does not | **BRIDGE-IN-PHP**: in `list_query`, when searching with a sort, add `->orderBy('id','desc')` after it, and add `id` to `sortableAttributes`. Then all engines agree with the ports. |
| 8.5 | Filters with search (`where col = v`) | Scout `where`/`whereIn`, equality only | `search.Query[T](terms).WhereEq/WhereIn/OrderBy/Paginate` (search.md:282-400) | `.filter(X::f.eq(v))`, `is_in`. Only fields marked `filterable` or the key (RS search.md:382-446). | none for equality (tags: see 5.x aside 2) | **COMMON** |
| 8.6 | The document sent to Meilisearch | `toSearchableArray()`: decimals as `(float)`, dates as `toDateString()`, datetimes as `toJSON()` ISO strings (php.rs `search_value()`) | Marked fields; **time values become Unix seconds** and decimals become text (search.md:282-400). A `SearchDocument` method lets the app send its own document (`GO/search/query.go`). | Marked fields; the encoding of times and decimals is not stated in the docs. A document struct is possible: "A document struct's fields that aren't model columns..." (RSSE/search/engine.rs:445-447). | Different documents mean different filter semantics and possibly different relevance | **BRIDGE-IN-GO, BRIDGE-IN-RUST**: generate the document explicitly (Go `SearchDocument()`, Rust a document struct) with exactly PHP's keys and value types: float64 for decimals, ISO strings for times. **Test:** fetch `GET /indexes/{i}/documents` from a Meilisearch test instance and compare with PHP's. |
| 8.7 | Index settings | `config/highlevel.php` `search` array, sent with `scout:sync-index-settings` | Filterable, sortable and the key from the tags; sort moved first (meilisearch.go:208-210); `search:index` (search.md:132-160) | The same (meilisearch.rs:138-162, 268-289) | The order of searchable attributes affects the "attribute" ranking rule; it must match | **COMMON**, if the field order matches |
| 8.8 | Keeping the index in sync | Scout's `after_commit` defaults to false: the sync runs in the `saved` event, inside the transaction | Synced after commit; `search.Sync`, `search:import` (search.md:671-797) | Synced after commit; `search::sync`, `search:import` (RS search.md:754-883) | On rollback, PHP may have indexed a record that was never saved | **BRIDGE-IN-PHP**: set `scout.after_commit => true` in the generated config |

**Bridge 8.1 (Go and Rust): an `hl` collection engine**
- A custom engine registered as `collection` that mirrors Scout's CollectionEngine.
- `Search` loads the model's rows from the database with the filters and orders, then keeps a row when any searchable value contains the term in lower case.
  - PHP uses `Str::contains(Str::lower(..))`, which is mb-aware.
  - Go: `strings.Contains(strings.ToLower(..))`. Rust: `to_lowercase().contains(..)`.
- Order: the explicit orders, else id desc.
- `Upsert`, `Delete`, `Flush` and the index calls do nothing.
- In Go, the engine needs model access by name: `search.Index` carries the table and key, and a `db.Table(index.Table)` query works.
- In Rust it implements `Engine::search`, returning `Hits` keys, and the framework loads the models.
- **Test:** the generated list tests with `?search=`, including non-ASCII case (`É`), run against both the PHP collection engine and the bridge.
- Simpler alternative: run Highlevel's tests on the database engine in all three. That means changing PHP's tests too. It is cheaper and avoids this bridge, but needs `SCOUT_DRIVER=database` in PHP's `phpunit.xml`, so it becomes a BRIDGE-IN-PHP choice.

**Bridge 8.3 (Go and Rust): unescaped LIKE matching on the database engine** (optional)
- When `SEARCH_ENGINE=database`, the generated list handler skips the framework search and builds the query itself:
  - `WhereGroup` with OR-ed `WhereLike(col, "%"+term+"%", false)` in Go.
  - `db::any([...like(format!("%{t}%"))])` in Rust.
  - Then the explicit sort, then `id desc`.
- **Test:** a search for `5%` and `a_b` compared with PHP.
- Alternatively, accept this edge case as a documented difference.

---

## 9. Model events and observers

| # | What Highlevel needs | Laravel PHP | Go | Rust | Observable differences | Verdict |
|---|---|---|---|---|---|---|
| 9.1 | created, updated and deleted events, each starting a job through a listener (spec.md:236-250) | `#[ObservedBy(OrderObserver)]`. `created()` calls `OrderCreated::dispatch($record)`, and `SendReceiptOnOrderCreated::handle` calls `SendReceipt::dispatch(...)` (`APP/app/Domains/Sales/{Observers,Listeners}`). Everything runs **synchronously inside the transaction**. Queue `after_commit => false` (`APP/config/queue.php:44-73`). | `model.Created[M]`, `Updated[M]`, `Deleted[M]` with `laravel.Listen(fn)`. Listeners run **after commit** and are dropped on rollback (models.md:1277-1366, line 1309; events.md:387-470). Jobs dispatched inside a transaction are pushed after commit (queues.md:470-487). `laravel.ListenAtDispatch` runs a listener inside the transaction (events.md:439-461). | `Created<M>`, `Updated<M>`, `Deleted<M>` with `#[listener] async fn(e: Event<Created<Order>>)`. After commit, unless `#[listener(at_dispatch)]` (RS models.md:1579-1660, line 1600; events.md:160-212). Jobs wait for the commit (RS queues.md:494-512). | On **rollback**, PHP has already run the listener and dispatched the job. Whether that job survives depends on the queue driver: with `sync` it ran; with `database` on the same connection its row rolls back; with `redis` it escapes. The ports never run it. On success all three behave the same. | **BRIDGE-IN-PHP**, recommended: generate observers with `implements ShouldHandleEventsAfterCommit` and set the queue's `after_commit => true`. That gives deterministic after-commit behaviour, matching the ports' default. The bridge in the other direction (`ListenAtDispatch` or `at_dispatch` plus `DispatchSync`/`dispatch_sync`) cannot reproduce PHP exactly, because PHP's result depends on its queue driver. |
| 9.2 | Bulk writes skip events | `Model::query()->update()` and `->delete()` fire no observers | Bulk writes skip events (models.md:1277-1366) | Bulk `update!` on a query and query `delete` skip hooks and events (RS models.md:1372, 1434) | none | **COMMON** |
| 9.3 | No `updated` event when nothing changed | Nothing dirty: no `updated` | The write is skipped (models.md:935-967); the event is presumably skipped too, which needs checking with a test | The write is skipped (RS models.md:1234-1261) | Verify by test | **COMMON**, to be confirmed |
| 9.4 | Hooks before writes (for RichText and `hl.Time`) | Casts and mutators | `Creating(ctx) error`, `Updating(ctx, db.Values) error`, `Deleting(ctx) error` (models.md:1208-1274) | `#[model(hooks)]`: `creating(&mut Draft<Self>)`, `updating(&mut self, &Changes<Self>)`, `deleting(&self)` (RS models.md:1529-1576) | none | **COMMON** (bridges build on these) |
| 9.5 | Muting events in seeders and tests | `withoutEvents`, `saveQuietly` | not checked | `quietly()`, `model::without_events`, `#[seeder(without_events)]` (RS models.md:1635-1660; seeding.md:173-192) | none | **COMMON** (not needed by Highlevel) |

---

## Summary of verdicts other than COMMON

| Area | Verdict | Bridge |
|---|---|---|
| 1.1 sqlsrv | NARROW | No driver in either port. A bridge would be a whole driver. |
| 1.4 per-model connection | BRIDGE-IN-GO | `hl.On[M](ctx)`, built on `db.Connection` |
| 1.6 relations across connections | BRIDGE-IN-GO, BRIDGE-IN-RUST | `hl.LoadBelongsTo` plus a plain foreign key field |
| 2.2 migration records and routing per connection | BRIDGE-IN-GO, BRIDGE-IN-RUST | One list on default; DDL through `db.Connection` / `db::connection`. Plus `hl.FreshConnections` for tests. |
| 2.3 rollback | BRIDGE-IN-GO, BRIDGE-IN-RUST (optional) | `Down` list plus a `highlevel:rollback` command |
| 3 `timestamps()` on MySQL | BRIDGE-IN-PHP | `dateTime(...)->nullable()` |
| 3.1 decimal text and rounding | BRIDGE-IN-GO, BRIDGE-IN-RUST | `hl.Dec`: Go `Round`, Rust half-up written by hand |
| 3.3 and 3.4 datetime JSON, precision, Rust's SQLite text | BRIDGE-IN-GO, BRIDGE-IN-RUST | precision 0 plus `hl.Time`: Go a wrapped `time.Time`, Rust a `Newtype` over `civil::DateTime` |
| 3.5 datetime input with an offset | BRIDGE-IN-PHP | `UtcDateTime` cast |
| 3.6 date field in a response | BRIDGE-IN-PHP | `toDateString()` in the resource |
| 3.7 to 3.9 JSON column text, key order, empty values | BRIDGE-IN-GO, BRIDGE-IN-RUST | `hl.PhpJSON`, `hl.Tags`, `hl.Pairs` |
| 4.3 RichText cleaning | BRIDGE-IN-GO, BRIDGE-IN-RUST | `hl.CleanHTML` in hooks, with a golden corpus |
| 5.5 aggregate formats | BRIDGE-IN-PHP, plus `hl.Dec` in Go and Rust | pinned scale; empty sum is `"0.00"` |
| 5.6 integral floats as `40.0` | BRIDGE-IN-RUST | number serialised through `hl.PhpJSON` |
| 5.11 the Blocks kit | BRIDGE-IN-GO, BRIDGE-IN-RUST | port of `Blocks.php` |
| 6.2 the pagination envelope | BRIDGE-IN-GO, BRIDGE-IN-RUST | `hl.ResourcePage` |
| 6.3 search link query string | BRIDGE-IN-PHP, then BRIDGE-IN-GO and BRIDGE-IN-RUST | `withQueryString` plus `hl.PageURL` |
| 6.4 parsing `page` and `per_page` | BRIDGE-IN-GO, BRIDGE-IN-RUST | `hl.PhpInt` |
| 7.1 and 7.2 factory values | BRIDGE in all three (if identical fixtures are wanted) | deterministic sequences |
| 7.3 factory across connections | BRIDGE-IN-GO, BRIDGE-IN-RUST | create the parent first |
| 8.1 collection engine | BRIDGE-IN-GO, BRIDGE-IN-RUST | `hl` collection engine, or switch PHP's tests to the database engine |
| 8.3 unescaped LIKE in search | BRIDGE-IN-GO, BRIDGE-IN-RUST (optional) | own LIKE query on the database engine |
| 8.4 tie-break after a sort in search | BRIDGE-IN-PHP | `orderBy('id','desc')` and `id` sortable |
| 8.6 the Meilisearch document | BRIDGE-IN-GO, BRIDGE-IN-RUST | `SearchDocument()` or a document struct |
| 8.8 index sync timing | BRIDGE-IN-PHP | `scout.after_commit = true` |
| 9.1 event and job timing | BRIDGE-IN-PHP | `ShouldHandleEventsAfterCommit` plus queue `after_commit` |

**PHP bugs found along the way:**
- `Blocks::betweenDates` is undefined (Blocks.php:915).
- A tag filter combined with search calls `whereJsonContains` on a Scout builder.
- Scout's search links use `?query=` where the request uses `search`.
- A datetime with an offset is stored as its wall time (3.5).
- A date field is probably serialised as a full timestamp (3.6, inferred, not exercised).
