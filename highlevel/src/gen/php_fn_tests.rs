//! The tests written on actions, as PHPUnit tests of the generated app.
//!
//! Each test starts where its dry run starts: the same records, at the same
//! moment, signed in as the same user, with the same values stood in for the
//! functions a test cannot run. It then calls the action's class and holds
//! what comes of it to what the test expects, in the same terms as
//! `highlevel fn test`: what it gives back, the message and status it refuses
//! with, the records afterwards, the notifications it sends and the jobs it
//! starts. So a test that passes as a dry run is shown to pass in the code.

use super::php::{action_class_name, job_class_name, model_class, notification_class_name, q, HEADER};
use super::php_steps::literal;
use super::GenFile;
use crate::app::{ActionInfo, AppManifest, EntityInfo, TestCase, TypeInfo};
use serde_json::{Map, Value};
use std::collections::BTreeSet;

const USER: &str = "User";

pub fn generate(app: &AppManifest) -> Vec<GenFile> {
    let tested: Vec<&ActionInfo> = app.actions.iter().filter(|a| !a.tests.is_empty()).collect();
    let mut files = Vec::new();
    // The tests of pages are held to a dry run too.
    if !tested.is_empty() || !app.pages.is_empty() {
        files.push(dry_run_base(app));
    }
    if !tested.is_empty() {
        files.push(action_base(app));
    }
    for action in tested {
        files.push(action_file(app, action).of("actions", &action.name));
    }
    files
}

/// The last part of a class name.
pub(super) fn short(class: &str) -> &str {
    class.rsplit('\\').next().unwrap_or(class)
}

// ------------------------------------------------------------ the bases

/// What every test held to a dry run starts from, and how what the code does
/// is held to what the dry run did.
pub(super) fn dry_run_base(app: &AppManifest) -> GenFile {
    let mut uses: BTreeSet<String> = ["Illuminate\\Database\\Eloquent\\Model", "Illuminate\\Support\\Carbon", "Illuminate\\Support\\Collection"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    // The records every test starts from, but for the ones it gives.
    let sample = crate::dry::sample_records(app);
    let sample = sample.as_object().cloned().unwrap_or_default();
    let mut tables = String::new();
    for model in models_of(app) {
        let class = model_class(app, &model);
        uses.insert(class.clone());
        tables.push_str(&table_php(app, &model, &class, &rows_of(&sample, &model), "        "));
    }
    let moment = crate::dry::TEST_MOMENT;
    let uses: String = uses.iter().map(|u| format!("use {u};\n")).collect();
    let content = format!(
        r#"{HEADER}namespace Tests\Feature\Highlevel;

{uses}
/**
 * What the tests held to a dry run start from: the records the dry run
 * starts from, at the moment it is played. What the code gives back is held
 * to what the dry run gave back, in the same terms: of a record, the fields
 * named; a number however it is written; a moment either way.
 */
abstract class DryRunTestCase extends HighlevelTestCase
{{
    /** The records a test starts from, but for the ones it gives: the dry run's, at {moment}. */
    private const SAMPLE = [
{tables}    ];

    /**
     * Start from the sample records, with these in place of theirs, at this moment.
     *
     * @param  array<class-string<Model>, list<array<string, mixed>>>  $records
     */
    protected function startFrom(string $now, array $records = []): void
    {{
        $this->travelTo(Carbon::parse($now));
        Model::withoutEvents(function () use ($records): void {{
            foreach (array_replace(self::SAMPLE, $records) as $model => $rows) {{
                $this->putRecords($model::query()->getModel(), $rows);
            }}
        }});
    }}

    /**
     * Records with the ids they are given. The next one made takes the id after them.
     *
     * @param  list<array<string, mixed>>  $rows
     */
    private function putRecords(Model $model, array $rows): void
    {{
        $connection = $model->getConnection();
        $table = $connection->getTablePrefix().$model->getTable();
        $driver = $connection->getDriverName();
        if ($driver === 'sqlsrv') {{
            $connection->unprepared("SET IDENTITY_INSERT [{{$table}}] ON");
        }}
        foreach ($rows as $row) {{
            $model->newQuery()->forceCreate($row);
        }}
        if ($driver === 'sqlsrv') {{
            $connection->unprepared("SET IDENTITY_INSERT [{{$table}}] OFF");
        }}
        if ($driver === 'pgsql') {{
            $connection->statement("SELECT setval(pg_get_serial_sequence('{{$table}}', 'id'), (SELECT COALESCE(MAX(id), 0) + 1 FROM {{$table}}), false)");
        }}
    }}

    /** That what was given back is what was expected: of a record, the fields named. */
    protected function assertFits(mixed $want, mixed $got): void
    {{
        $got = $this->plain($got);
        $this->check($this->fits($want, $got), 'It gave back '.$this->shown($got).', where '.$this->shown($want).' was expected.');
    }}

    /** An assertion that fails in its own words alone. */
    protected function check(bool $holds, string $message): void
    {{
        if (! $holds) {{
            $this->fail($message);
        }}
        $this->addToAssertionCount(1);
    }}

    /** A value as plain data: a record as its fields, a moment as text. */
    protected function plain(mixed $value): mixed
    {{
        if ($value instanceof Model) {{
            $fields = [];
            foreach (array_keys($value->getAttributes()) as $key) {{
                $fields[$key] = $this->plain($value->getAttribute($key));
            }}

            return $fields;
        }}
        if ($value instanceof Collection) {{
            return $value->map(fn ($item) => $this->plain($item))->values()->all();
        }}
        if ($value instanceof \DateTimeInterface) {{
            return Carbon::instance($value)->toIso8601String();
        }}
        if (is_array($value)) {{
            return array_map(fn ($item) => $this->plain($item), $value);
        }}

        return $value;
    }}

    /** Whether a value is what was expected, as the dry run holds it: a number however it is written, a moment either way. */
    protected function fits(mixed $want, mixed $got): bool
    {{
        if (is_array($want) && $want !== [] && ! array_is_list($want)) {{
            if (! is_array($got)) {{
                return false;
            }}
            foreach ($want as $key => $value) {{
                $found = array_key_exists($key, $got) ? $got[$key] : ($got[$key.'_id'] ?? null);
                if (! $this->fits($value, $found)) {{
                    return false;
                }}
            }}

            return true;
        }}
        if (is_array($want)) {{
            if (! is_array($got) || count($want) !== count($got)) {{
                return false;
            }}
            $got = array_values($got);
            foreach (array_values($want) as $at => $value) {{
                if (! $this->fits($value, $got[$at])) {{
                    return false;
                }}
            }}

            return true;
        }}
        if (is_string($want) && is_string($got)) {{
            return $want === $got || $this->sameMoment($want, $got) || $this->samePlace($want, $got);
        }}
        if (is_int($want) || is_float($want) || is_int($got) || is_float($got)) {{
            return is_numeric($want) && is_numeric($got) && abs((float) $want - (float) $got) < 1e-9;
        }}

        return $want === $got;
    }}

    private function sameMoment(string $one, string $other): bool
    {{
        $moment = '/^\d{{4}}-\d{{2}}-\d{{2}}/';
        if (preg_match($moment, $one) !== 1 || preg_match($moment, $other) !== 1) {{
            return false;
        }}
        try {{
            return Carbon::parse($one)->equalTo(Carbon::parse($other));
        }} catch (\Throwable) {{
            return false;
        }}
    }}

    /** An address as the dry run writes it, `/orders/1`, and as the app does, in full: a file's signed for a while. */
    private function samePlace(string $path, string $url): bool
    {{
        if (! str_starts_with($path, '/')) {{
            return false;
        }}

        return url($path) === $url || (str_contains($url, 'signature=') && strtok($url, '?') === url($path));
    }}

    protected function shown(mixed $value): string
    {{
        return $value === null ? 'nothing' : (string) json_encode($value, JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE);
    }}
}}
"#
    );
    GenFile::new("tests/Feature/Highlevel/DryRunTestCase.php", content)
}

fn action_base(app: &AppManifest) -> GenFile {
    let natives = app.services.iter().any(|s| s.kind == "native");
    let mut uses: BTreeSet<String> = [
        "Closure",
        "Highlevel\\Failed",
        "Illuminate\\Database\\Eloquent\\Model",
        "Illuminate\\Http\\Client\\Request",
        "Illuminate\\Notifications\\Events\\NotificationSending",
        "Illuminate\\Queue\\Events\\JobProcessing",
        "Illuminate\\Support\\Facades\\Cache",
        "Illuminate\\Support\\Facades\\Event",
        "Illuminate\\Support\\Facades\\Http",
        "Illuminate\\Support\\Facades\\Queue",
        "Illuminate\\Support\\Facades\\Storage",
        "Illuminate\\Support\\Str",
        "Mockery",
        "Ramsey\\Uuid\\Uuid",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    if natives {
        uses.insert("App\\Highlevel\\Native".into());
    }
    // The app's jobs and notifications, by class, under the names the entries give them.
    let mut named: Vec<(String, String)> = Vec::new();
    for job in &app.jobs {
        named.push((job_class_name(job), job.name.clone()));
    }
    for n in &app.notifications {
        named.push((notification_class_name(n), n.name.clone()));
    }
    for (class, _) in &named {
        uses.insert(class.clone());
    }
    let names = if named.is_empty() {
        "[]".to_string()
    } else {
        format!("[\n{}    ]", named.iter().map(|(class, name)| format!("        {}::class => {},\n", short(class), q(name))).collect::<String>())
    };
    let forget = if natives { "\n    protected function tearDown(): void\n    {\n        Native::forget();\n\n        parent::tearDown();\n    }\n" } else { "" };
    let uses: String = uses.iter().map(|u| format!("use {u};\n")).collect();
    let content = format!(
        r#"{HEADER}namespace Tests\Feature\Highlevel;

{uses}
/**
 * What the tests of actions start from: the records their dry run starts
 * from, at the moment it is played. The jobs they start and the
 * notifications they send are recorded as they happen.
 */
abstract class ActionTestCase extends DryRunTestCase
{{
    /** The app's jobs and notifications, as the entries name them. */
    private const NAMES = {names};

    /** @var list<string> */
    private array $started = [];

    /** @var list<string> */
    private array $told = [];

    /** @var list<string> */
    private array $sent = [];

    protected function setUp(): void
    {{
        parent::setUp();

        Storage::fake();
        Queue::before(function (JobProcessing $event): void {{
            $name = self::NAMES[$event->job->resolveName()] ?? null;
            if ($name !== null) {{
                $this->started[] = $name;
            }}
        }});
        // A notification goes once to each recipient, by every channel it uses.
        Event::listen(function (NotificationSending $event): void {{
            $name = self::NAMES[$event->notification::class] ?? null;
            $who = $event->notifiable instanceof Model ? $event->notifiable->getKey() : spl_object_id($event->notifiable);
            $once = $event->notification->id.'@'.$who;
            if ($name !== null && ! in_array($once, $this->sent, true)) {{
                $this->sent[] = $once;
                $this->told[] = $name;
            }}
        }});
    }}
{forget}
    /** What the cache gives back for any key, as the dry run stood in for it. Writing to it does what it does. */
    protected function pretendCache(mixed $value): void
    {{
        $cache = Mockery::mock(Cache::getFacadeRoot());
        $cache->shouldReceive('get')->andReturn($value);
        Cache::swap($cache);
    }}

    /**
     * What the default disk gives back for any file, as the dry run stood in for it. Writing to it does what it does.
     *
     * @param  array<string, mixed>  $calls
     */
    protected function pretendDisk(array $calls): void
    {{
        $disk = Mockery::mock(Storage::disk());
        foreach ($calls as $method => $value) {{
            $disk->shouldReceive($method)->andReturn($value);
        }}
        Storage::set(config('filesystems.default'), $disk);
    }}

    /** The first new ids made, as the dry run makes them: counted, so that a test plays the same each time. */
    protected function pretendUuids(int $times): void
    {{
        Str::createUuidsUsingSequence(array_map(fn (int $n) => Uuid::fromString(sprintf('00000000-0000-4000-8000-%012d', $n)), range(1, $times)));
    }}

    /** The first random letters made, as the dry run makes them: the same ones each time. */
    protected function pretendRandom(int $times): void
    {{
        Str::createRandomStringsUsing(function (int $length) use (&$times): string {{
            if ($times-- > 0) {{
                return substr(str_repeat('k7f2q9x4m1b8', intdiv($length, 12) + 1), 0, $length);
            }}
            Str::createRandomStringsNormally();

            return Str::random($length);
        }});
    }}

    /** That the call refuses with this message, and this status when one is named. */
    protected function assertRefused(string $message, ?int $status, Closure $call): void
    {{
        try {{
            $call();
        }} catch (Failed $failed) {{
            $this->assertSame($message, $failed->getMessage(), 'It refused with another message.');
            if ($status !== null) {{
                $this->assertSame($status, $failed->getStatusCode(), 'It refused with another status.');
            }}

            return;
        }}
        $this->fail("It did not refuse, where “{{$message}}” was expected.");
    }}

    /** That the call breaks, as its dry run does: not with a refusal of its own, but on the way. */
    protected function assertBreaks(string $because, Closure $call): void
    {{
        try {{
            $call();
        }} catch (Failed $failed) {{
            $this->fail("It refused with “{{$failed->getMessage()}}”, where it was to break: {{$because}}");
        }} catch (\Throwable) {{
            $this->addToAssertionCount(1);

            return;
        }}
        $this->fail("It did not break, where it was to: {{$because}}");
    }}

    /**
     * That a record is there afterwards, with these values.
     *
     * @param  class-string<Model>  $model
     * @param  array<string, mixed>  $fields
     */
    protected function assertRecord(string $model, int $id, array $fields): void
    {{
        $record = $model::query()->find($id);
        $named = class_basename($model)." #{{$id}}";
        $this->assertNotNull($record, "{{$named}} is not there afterwards.");
        foreach ($fields as $key => $want) {{
            // A relation is held by its key: `customer` is `customer_id`.
            $column = array_key_exists($key, $record->getAttributes()) ? $key : $key.'_id';
            $got = $this->plain($record->getAttribute($column));
            $this->check($this->fits($want, $got), "{{$named}}: {{$key}} is ".$this->shown($got).', where '.$this->shown($want).' was expected.');
        }}
    }}

    /**
     * That these notifications were sent, in this order.
     *
     * @param  list<string>  $names
     */
    protected function assertTold(array $names): void
    {{
        $this->assertSame($names, $this->told, 'It sent other notifications.');
    }}

    /**
     * That these jobs were started, in this order.
     *
     * @param  list<string>  $names
     */
    protected function assertStarted(array $names): void
    {{
        $this->assertSame($names, $this->started, 'It started other jobs.');
    }}

    /**
     * The requests sent to other servers, in order: each to its method and
     * address, with the headers named, and the body whole when it is a text
     * or the fields named of it when it is not.
     *
     * @param  list<array<string, mixed>>  $want
     */
    protected function assertSends(array $want): void
    {{
        $sent = Http::recorded()->map(fn (array $pair) => $pair[0])->values()->all();
        $requests = fn (int $n): string => $n === 1 ? '1 request' : "{{$n}} requests";
        $this->check(count($sent) === count($want), 'It sent '.$requests(count($sent)).', where '.$requests(count($want)).' '.(count($want) === 1 ? 'was' : 'were').' expected.');
        foreach ($want as $at => $request) {{
            $n = $at + 1;
            /** @var Request $got */
            $got = $sent[$at];
            $url = $got->url();
            $method = strtoupper((string) $request['method']);
            $this->check(
                $got->method() === $method && ($url === $request['url'] || rawurldecode($url) === rawurldecode((string) $request['url'])),
                "Request {{$n}} went to {{$got->method()}} {{$url}}, where {{$method}} {{$request['url']}} was expected.",
            );
            foreach ($request['headers'] ?? [] as $name => $value) {{
                $value = is_string($value) ? $value : (string) json_encode($value);
                $had = $got->header((string) $name)[0] ?? null;
                $this->check($had === $value, "Request {{$n}} had {{$name}} ".($had === null ? 'not set' : "“{{$had}}”").", where “{{$value}}” was expected.");
            }}
            if (array_key_exists('body', $request)) {{
                if (is_string($request['body'])) {{
                    $this->check($got->body() === $request['body'], "Request {{$n}} sent {{$got->body()}}, where {{$request['body']}} was expected.");
                }} else {{
                    $data = $got->data();
                    $this->check($this->fits($request['body'], $data), "Request {{$n}} sent ".$this->shown($data).', where '.$this->shown($request['body']).' was expected.');
                }}
            }}
        }}
    }}
}}
"#
    );
    GenFile::new("tests/Feature/Highlevel/ActionTestCase.php", content)
}

// ------------------------------------------------------------ an action

/// The models in the order their records can be put in: a record after the
/// ones it points to. Relations across connections hold no key.
fn seeding_order(app: &AppManifest) -> Vec<&EntityInfo> {
    let mut placed: Vec<&EntityInfo> = Vec::new();
    let mut left: Vec<&EntityInfo> = app.entities.iter().collect();
    while !left.is_empty() {
        let ready = left.iter().position(|e| {
            e.fields.iter().filter(|f| f.kind == "belongs_to").all(|f| {
                let target = f.target.as_deref().unwrap_or_default();
                target == e.name || app.entity(target).is_none_or(|t| t.connection != e.connection || placed.iter().any(|p| p.name == target))
            })
        });
        // A ring of relations is put in the order the entries give.
        placed.push(left.remove(ready.unwrap_or(0)));
    }
    placed
}

/// Every model, the users first, in the order their records can be put in.
pub(super) fn models_of(app: &AppManifest) -> Vec<String> {
    let mut models: Vec<String> = vec![USER.to_string()];
    models.extend(seeding_order(app).into_iter().map(|e| e.name.clone()));
    models
}

pub(super) fn rows_of<'a>(records: &'a Map<String, Value>, model: &str) -> Vec<&'a Map<String, Value>> {
    records.get(model).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_object).collect()
}

/// One model's records, as a PHP array entry.
pub(super) fn table_php(app: &AppManifest, model: &str, class: &str, rows: &[&Map<String, Value>], indent: &str) -> String {
    if rows.is_empty() {
        return format!("{indent}{}::class => [],\n", short(class));
    }
    let mut out = format!("{indent}{}::class => [\n", short(class));
    for row in rows {
        out.push_str(&format!("{indent}    {},\n", row_php(app, model, row)));
    }
    out.push_str(&format!("{indent}],\n"));
    out
}

/// A record as the model takes it: its columns, with the values the dry run holds.
fn row_php(app: &AppManifest, model: &str, row: &Map<String, Value>) -> String {
    let mut cells: Vec<String> = Vec::new();
    match app.entity(model) {
        Some(entity) => {
            cells.push(format!("'id' => {}", literal(&row["id"])));
            for field in &entity.fields {
                let Some(column) = &field.column else { continue };
                let value = row.get(&field.name).cloned().unwrap_or(Value::Null);
                cells.push(format!("{} => {}", q(column), literal(&value)));
            }
            for stamp in ["created_at", "updated_at"] {
                if let Some(value) = row.get(stamp) {
                    cells.push(format!("{} => {}", q(stamp), literal(value)));
                }
            }
        }
        None => {
            for key in ["id", "name", "email"] {
                cells.push(format!("{} => {}", q(key), literal(row.get(key).unwrap_or(&Value::Null))));
            }
            if app.uses_roles() {
                cells.push(format!("'role' => {}", literal(row.get("role").unwrap_or(&Value::Null))));
            }
            cells.push("'password' => 'password'".into());
            // Signed in, a user of the sample is let in where only a verified one is.
            cells.push(format!("'email_verified_at' => {}", q(crate::dry::TEST_MOMENT)));
        }
    }
    format!("[{}]", cells.join(", "))
}

/// A value as an action's parameter of this type takes it.
fn arg_php(app: &AppManifest, ty: &TypeInfo, value: &Value, uses: &mut BTreeSet<String>) -> String {
    if value.is_null() {
        return "null".into();
    }
    let record = ty.kind == USER || app.entity(&ty.kind).is_some();
    if record {
        let class = model_class(app, &ty.kind);
        uses.insert(class.clone());
        let class = short(&class).to_string();
        return if ty.list { format!("{class}::query()->findMany({})", literal(value)) } else { format!("{class}::query()->findOrFail({})", literal(value)) };
    }
    if ty.list {
        let item = TypeInfo { list: false, optional: false, ..ty.clone() };
        let items: Vec<String> = value.as_array().into_iter().flatten().map(|v| arg_php(app, &item, v, uses)).collect();
        return format!("[{}]", items.join(", "));
    }
    match ty.kind.as_str() {
        "date" | "datetime" => {
            uses.insert("Illuminate\\Support\\Carbon".into());
            format!("Carbon::parse({})", literal(value))
        }
        // A decimal is taken as text, so that no digit is lost.
        "decimal" | "money" => match value {
            Value::Number(n) => q(&n.to_string()),
            other => literal(other),
        },
        "integer" => match value {
            Value::String(s) => s.trim().parse::<i64>().map(|n| n.to_string()).unwrap_or_else(|_| literal(value)),
            other => literal(other),
        },
        _ => literal(value),
    }
}

/// A test's name as a method's: `test_a_draft_with_a_line_is_paid`.
pub(super) fn method_name(name: &str, taken: &mut BTreeSet<String>) -> String {
    let mut out = String::from("test_");
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    let base = out.trim_end_matches('_').to_string();
    let mut chosen = base.clone();
    let mut n = 2;
    while !taken.insert(chosen.clone()) {
        chosen = format!("{base}_{n}");
        n += 1;
    }
    chosen
}

fn case_php(app: &AppManifest, action: &ActionInfo, case: &TestCase, method: &str, uses: &mut BTreeSet<String>) -> String {
    let mut body = String::new();
    let doc = format!("    /** {} */\n", case.name.replace("*/", "* /"));
    let played = match crate::dry::played(app, &action.name, case) {
        Ok(played) => played,
        Err(message) => {
            body.push_str(&format!("        $this->fail({});\n", q(&format!("It cannot be played: {message}"))));
            return format!("{doc}    public function {method}(): void\n    {{\n{body}    }}\n");
        }
    };
    let scenario = &played["scenario"];

    // Where it starts.
    // Only the records that are not the sample ones are written out.
    let mut tables = String::new();
    let records = scenario["records"].as_object().cloned().unwrap_or_default();
    let sample = crate::dry::sample_records(app);
    let sample = sample.as_object().cloned().unwrap_or_default();
    for model in models_of(app) {
        let rows = rows_of(&records, &model);
        if rows == rows_of(&sample, &model) {
            continue;
        }
        let class = model_class(app, &model);
        uses.insert(class.clone());
        tables.push_str(&table_php(app, &model, &class, &rows, "            "));
    }
    let now = q(scenario["now"].as_str().unwrap_or_default());
    if tables.is_empty() {
        body.push_str(&format!("        $this->startFrom({now});\n"));
    } else {
        body.push_str(&format!("        $this->startFrom({now}, [\n{tables}        ]);\n"));
    }
    if let Some(id) = scenario["as"]["id"].as_u64() {
        let class = model_class(app, USER);
        uses.insert(class.clone());
        body.push_str(&format!("        $this->actingAs({}::query()->findOrFail({id}));\n", short(&class)));
    }

    // What it cannot run, stood in for as the dry run stood in for it.
    let mut disk: Vec<String> = Vec::new();
    let mut http: Vec<(String, String)> = Vec::new();
    for stood in played["pretended"].as_array().into_iter().flatten() {
        let function = stood["function"].as_str().unwrap_or_default();
        let value = stood.get("returns").cloned().unwrap_or(Value::Null);
        let times = stood["times"].as_u64().unwrap_or(1);
        if let Some(method) = function.strip_prefix("storage.") {
            disk.push(format!("{} => {}", q(method), literal(&value)));
        } else if function == "cache.get" {
            body.push_str(&format!("        $this->pretendCache({});\n", literal(&value)));
        } else if function == "str.uuid" {
            body.push_str(&format!("        $this->pretendUuids({times});\n"));
        } else if function == "str.random" {
            body.push_str(&format!("        $this->pretendRandom({times});\n"));
        } else if let Some(native) = app.service(function) {
            uses.insert("App\\Highlevel\\Native".into());
            let given = match &native.returns {
                Some(ty) if ty.kind == USER || app.entity(&ty.kind).is_some() => format!("fn () => {}", arg_php(app, ty, &value, uses)),
                Some(ty) if matches!(ty.kind.as_str(), "date" | "datetime") && !value.is_null() => format!("fn () => {}", arg_php(app, ty, &value, uses)),
                _ => literal(&value),
            };
            body.push_str(&format!("        Native::pretend({}, {given});\n", q(function)));
        } else if function == "secret.get" {
            // Every secret, as the dry run stood each in: the value the test gives it, or its name.
            let given = case.pretend.as_ref().and_then(|p| p.get("secret.get")).and_then(Value::as_object);
            let secrets: Vec<String> = app
                .secrets()
                .iter()
                .map(|name| {
                    let value = given.and_then(|g| g.get(name)).and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| format!("<{name}>"));
                    format!("{} => {}", q(name), q(&value))
                })
                .collect();
            body.push_str(&format!("        config(['highlevel.secrets' => [{}]]);\n", secrets.join(", ")));
        } else if function == "http.send" {
            // The replies the dry run stood in, in order, the last for any after it.
            let reply = |given: Option<&Value>| {
                let reply = crate::dry::http_reply(given);
                let text = q(reply["body"].as_str().unwrap_or_default());
                match reply["status"].as_u64().unwrap_or(200) {
                    200 => text,
                    status => format!("{text}, {status}"),
                }
            };
            let fake = match case.pretend.as_ref().and_then(|p| p.get("http.send")) {
                Some(Value::Array(replies)) if replies.len() > 1 => {
                    let pushed: String = replies.iter().map(|r| format!("->push({})", reply(Some(r)))).collect();
                    format!("Http::sequence(){pushed}->whenEmpty(Http::response({}))", reply(replies.last()))
                }
                Some(Value::Array(replies)) => format!("Http::response({})", reply(replies.first())),
                given => format!("Http::response({})", reply(given)),
            };
            http.push(("SEND".into(), fake));
        } else if let Some(method) = function.strip_prefix("http.") {
            let text = match &value {
                Value::String(s) => q(s),
                Value::Null => "''".into(),
                other => q(&other.to_string()),
            };
            http.push((method.to_uppercase(), text));
        }
    }
    // One answer for every request, or one for each way of asking.
    match http.as_slice() {
        [] => {}
        // A request sent with http.send may be of any method: its replies answer every one.
        sent if sent.iter().any(|(method, _)| method == "SEND") => {
            let fake = sent.iter().find(|(method, _)| method == "SEND").map(|(_, fake)| fake.as_str()).unwrap_or_default();
            uses.insert("Illuminate\\Support\\Facades\\Http".into());
            body.push_str(&format!("        Http::fake(['*' => {fake}]);\n"));
        }
        [(_, text)] => {
            uses.insert("Illuminate\\Support\\Facades\\Http".into());
            body.push_str(&format!("        Http::fake(['*' => Http::response({text})]);\n"));
        }
        [(first, one), (_, other)] => {
            uses.insert("Illuminate\\Support\\Facades\\Http".into());
            uses.insert("Illuminate\\Http\\Client\\Request".into());
            body.push_str(&format!("        Http::fake(fn (Request $request) => Http::response($request->method() === {} ? {one} : {other}));\n", q(first)));
        }
        _ => {}
    }

    if !disk.is_empty() {
        body.push_str(&format!("        $this->pretendDisk([{}]);\n", disk.join(", ")));
    }

    // The call, with what the dry run gave it.
    let data = scenario["data"].as_object().cloned().unwrap_or_default();
    let args: Vec<String> = action.params.iter().map(|p| arg_php(app, &p.ty(), data.get(&p.name).unwrap_or(&Value::Null), uses)).collect();
    let class = action_class_name(action);
    uses.insert(class.clone());
    let call = format!("app({}::class)->handle({})", short(&class), args.join(", "));
    let expect = &case.expect;
    body.push('\n');
    match (&expect.fails, &expect.returns) {
        (Some(message), _) if played["outcome"]["broke"] == true && played["outcome"]["message"] == message.as_str() => {
            body.push_str(&format!("        $this->assertBreaks({}, fn () => {call});\n", q(message)));
        }
        (Some(message), _) => {
            let status = expect.status.map(|s| s.to_string()).unwrap_or_else(|| "null".into());
            body.push_str(&format!("        $this->assertRefused({}, {status}, fn () => {call});\n", q(message)));
        }
        (None, Some(want)) if action.returns.is_some() => {
            body.push_str(&format!("        $result = {call};\n\n        $this->assertFits({}, $result);\n", literal(want)));
        }
        _ => body.push_str(&format!("        {call};\n")),
    }

    // What it leaves behind.
    for (model, rows) in expect.records.iter().flatten() {
        let class = model_class(app, model);
        uses.insert(class.clone());
        for want in rows.as_array().into_iter().flatten().filter_map(Value::as_object) {
            let id = want.get("id").and_then(Value::as_u64).unwrap_or(0);
            let fields: Map<String, Value> = want.iter().filter(|(key, _)| *key != "id").map(|(k, v)| (k.clone(), v.clone())).collect();
            body.push_str(&format!("        $this->assertRecord({}::class, {id}, {});\n", short(&class), literal(&Value::Object(fields))));
        }
    }
    if let Some(names) = &expect.tells {
        body.push_str(&format!("        $this->assertTold({});\n", literal(&Value::from(names.clone()))));
    }
    if let Some(names) = &expect.starts {
        body.push_str(&format!("        $this->assertStarted({});\n", literal(&Value::from(names.clone()))));
    }
    if let Some(sends) = &expect.sends {
        body.push_str(&format!("        $this->assertSends({});\n", literal(&serde_json::to_value(sends).unwrap_or_default())));
    }
    format!("{doc}    public function {method}(): void\n    {{\n{body}    }}\n")
}

fn action_file(app: &AppManifest, action: &ActionInfo) -> GenFile {
    let mut uses: BTreeSet<String> = BTreeSet::new();
    uses.insert("Tests\\Feature\\Highlevel\\ActionTestCase".into());
    let mut taken = BTreeSet::new();
    let cases: Vec<String> = action.tests.iter().map(|case| case_php(app, action, case, &method_name(&case.name, &mut taken), &mut uses)).collect();
    let uses: String = uses.iter().map(|u| format!("use {u};\n")).collect();
    let content = format!(
        "{HEADER}namespace Tests\\Feature\\Highlevel\\Actions;\n\n{uses}\n/**\n * The tests written on {name}, played against the generated code from the\n * records their dry run starts from. `highlevel fn test {name}` plays them dry.\n */\nclass {name}Test extends ActionTestCase\n{{\n{}}}\n",
        cases.join("\n"),
        name = action.name,
    );
    GenFile::new(format!("tests/Feature/Highlevel/Actions/{}Test.php", action.name), content)
}
