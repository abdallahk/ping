//! Factories for every model and feature tests for every API endpoint, in PHP.
//!
//! The tests are worked out from the same manifest as the code: who may call
//! an endpoint, what it takes and what it answers. They run inside the app,
//! so they also show that the app around the generated code is set up right.

use super::php::{list, model_class, q, HEADER};
use super::GenFile;
use crate::app::{Allow, ApiInfo, AppManifest, ControllerInfo, EntityInfo, FieldInfo, Route};
use crate::names::studly;

pub fn generate(app: &AppManifest) -> Vec<GenFile> {
    let mut files = Vec::new();
    for e in &app.entities {
        files.push(factory(app, e).of("models", &e.name));
    }
    let tested = app.actions.iter().any(|a| !a.tests.is_empty());
    if !app.routes.is_empty() || tested || !app.pages.is_empty() {
        files.push(base_case(app));
    }
    if app.routes.is_empty() {
        return files;
    }
    files.push(api_case(app));
    for api in app.apis.iter().filter(|a| a.auth == "token") {
        files.push(auth_test(api).of("routes", &format!("{}/auth", api.version)));
    }
    for c in &app.controllers {
        files.push(controller_test(app, c).of("controllers", &format!("{}/{}", c.api, c.name)));
    }
    files
}

// ----------------------------------------------------------- factories

/// The namespace and folder of a model's factory, and its class name.
pub(super) fn factory_home(e: &EntityInfo) -> (String, String, String) {
    let name = format!("{}Factory", e.name);
    match &e.domain {
        Some(d) => (format!("Database\\Factories\\Domains\\{d}"), format!("database/factories/Domains/{d}"), name),
        None => ("Database\\Factories".to_string(), "database/factories".to_string(), name),
    }
}

fn bound(text: &Option<String>) -> Option<f64> {
    text.as_deref()?.parse().ok()
}

/// A made-up value for a field that passes the field's own rules.
fn fake(app: &AppManifest, f: &FieldInfo) -> String {
    let (min, max) = (bound(&f.min), bound(&f.max));
    // A range that holds whichever ends the field gives.
    let low = min.unwrap_or(0.0).min(max.unwrap_or(f64::MAX));
    let high = max.unwrap_or(low + 1000.0);
    let unique = if f.unique { "unique()->" } else { "" };
    match f.kind.as_str() {
        "belongs_to" if f.optional => "null".to_string(),
        "belongs_to" => format!("\\{}::factory()", model_class(app, f.target.as_deref().unwrap_or_default())),
        "enum" => {
            let values: Vec<String> = f.values.iter().map(|v| q(v)).collect();
            format!("fake()->randomElement({})", list(&values))
        }
        "integer" => format!("fake()->{unique}numberBetween({}, {})", low as i64, high as i64),
        "decimal" => format!("fake()->{unique}randomFloat(4, {low}, {high})"),
        "money" => format!("fake()->{unique}randomFloat(2, {low}, {high})"),
        "boolean" => "fake()->boolean()".to_string(),
        "date" => "fake()->date()".to_string(),
        "datetime" => "fake()->dateTimeBetween('-1 year')->format('Y-m-d H:i:s')".to_string(),
        "email" => format!("fake()->{unique}safeEmail()"),
        "longtext" => "fake()->paragraph()".to_string(),
        "richtext" => "'<p>'.fake()->sentence().'</p>'".to_string(),
        "tags" => {
            let words: Vec<String> = if f.values.is_empty() {
                ["new", "repeat", "priority", "gift", "wholesale", "local"].iter().map(|w| q(w)).collect()
            } else {
                f.values.iter().map(|v| q(v)).collect()
            };
            // Distinct tags, as many as the field asks for, at least one.
            let n = (min.unwrap_or(1.0) as usize).max(1).min(max.map(|m| m as usize).unwrap_or(2)).min(words.len());
            format!("fake()->randomElements({}, {n})", list(&words))
        }
        "keyvalue" => "['color' => fake()->safeColorName(), 'size' => fake()->randomElement(['Small', 'Large'])]".to_string(),
        // A file's path: the file is not there, as in a test that fakes the disk.
        "file" | "image" if f.optional => "null".to_string(),
        "file" | "image" => {
            let ext = f.accepts().first().cloned().unwrap_or_else(|| "pdf".to_string());
            format!("{}.fake()->uuid().{}", q(&format!("{}/", f.name.replace('_', "-"))), q(&format!("/{}.{ext}", f.name.replace('_', "-"))))
        }
        _ => {
            let longest = max.unwrap_or(255.0) as usize;
            let shortest = min.unwrap_or(0.0) as usize;
            if f.unique {
                let n = 10.clamp(shortest.min(longest), longest.max(1));
                format!("fake()->unique()->bothify({})", q(&format!("{}{}", "?".repeat(n / 2), "#".repeat(n - n / 2))))
            } else if longest >= 40 && shortest <= 10 {
                "fake()->words(3, true)".to_string()
            } else {
                let n = 8.clamp(shortest.min(longest), longest.max(1));
                format!("fake()->lexify({})", q(&"?".repeat(n)))
            }
        }
    }
}

fn factory(app: &AppManifest, e: &EntityInfo) -> GenFile {
    let (namespace, dir, name) = factory_home(e);
    let mut rows = String::new();
    for f in &e.fields {
        let Some(column) = &f.column else { continue };
        rows.push_str(&format!("            {} => {},\n", q(column), fake(app, f)));
    }
    let content = format!(
        "{HEADER}namespace {namespace};\n\nuse {model};\nuse Illuminate\\Database\\Eloquent\\Factories\\Factory;\n\n/**\n * Made-up {entity} records for tests and seeders. Every value passes the model's own rules.\n *\n * @extends Factory<{entity}>\n */\nclass {name} extends Factory\n{{\n    protected $model = {entity}::class;\n\n    public function definition(): array\n    {{\n        return [\n{rows}        ];\n    }}\n}}\n",
        model = model_class(app, &e.name),
        entity = e.name,
    );
    GenFile::new(format!("{dir}/{name}.php"), content)
}

// ---------------------------------------------------------------- tests

/// A made-up file to send for a field, of a kind it takes. Its type is told
/// by its name, so a test needs no image library.
fn upload(f: &FieldInfo, name: &str) -> String {
    let ext = f.accepts().first().cloned().unwrap_or_else(|| "pdf".to_string());
    format!("UploadedFile::fake()->create({}, 1)", q(&format!("{}.{ext}", name.replace('_', "-"))))
}

fn base_case(app: &AppManifest) -> GenFile {
    let named: Vec<String> = app.named_connections().iter().map(|(name, _)| q(name)).collect();
    let searchable = app.entities.iter().any(|e| !e.searchable.is_empty());
    let mut uses = vec!["use Illuminate\\Foundation\\Testing\\RefreshDatabase;", "use Tests\\TestCase;"];
    let mut body = String::new();
    if !named.is_empty() {
        uses.push("use Dotenv\\Dotenv;");
        uses.push("use Illuminate\\Foundation\\Testing\\RefreshDatabaseState;");
        uses.push("use Illuminate\\Support\\ConfigurationUrlParser;");
        uses.push("use Illuminate\\Support\\Facades\\Artisan;");
        // The default connection by its name, as Laravel names it in the tests
        // of the app's own, so that they all share its database in memory.
        let mut all = vec!["config('database.default')".to_string()];
        all.extend(named.iter().cloned());
        body.push_str(&format!(
            "    /**\n     * The default connection and the app's named ones, each emptied and rolled\n     * back. The default one is named as Laravel names it in the app's other tests,\n     * so that all of them share its database in memory.\n     *\n     * @return array<int, string>\n     */\n    protected function connectionsToTransact(): array\n    {{\n        return {};\n    }}\n\n",
            list(&all)
        ));
        body.push_str(&format!(
            "    protected function beforeRefreshingDatabase(): void\n    {{\n        $named = {};\n        // Tests in memory stay in memory: a named connection never reaches the database in .env.\n        if ($this->usingInMemoryDatabase()) {{\n            foreach ($named as $name) {{\n                config([\"database.connections.{{$name}}\" => ['driver' => 'sqlite', 'database' => ':memory:', 'prefix' => '', 'foreign_key_constraints' => true]]);\n                // An earlier test, such as the starter kit's, migrated without keeping\n                // this one's database: migrate once more, and keep them all.\n                if (! isset(RefreshDatabaseState::$inMemoryConnections[$name])) {{\n                    RefreshDatabaseState::$migrated = false;\n                }}\n            }}\n\n            return;\n        }}\n        // On real test databases the named ones are emptied with the default one,\n        // but never the database .env gives one of them.\n        if (! RefreshDatabaseState::$migrated) {{\n            $this->keepOutOfTheDatabasesInEnv();\n            foreach ($named as $name) {{\n                Artisan::call('db:wipe', ['--database' => $name, '--force' => true]);\n            }}\n        }}\n    }}\n\n",
            list(&named)
        ));
        // Each named connection as `.env` gives it, read as config/highlevel.php
        // reads it, with the prefix of its settings and a database to suggest.
        let in_env: String = app
            .named_connections()
            .iter()
            .map(|(name, driver)| {
                let env = super::php::connection_env(name);
                let mut settings = vec![format!("'driver' => {}", q(driver))];
                for (key, default) in super::php::connection_place(name, driver) {
                    settings.push(format!("'{key}' => $env['{env}_{}'] ?? {}", key.to_uppercase(), default.unwrap_or_else(|| "null".into())));
                }
                let example = if *driver == "sqlite" { ":memory:".to_string() } else { format!("{name}_test") };
                format!("            {} => [[{}], {}, {}],\n", q(name), settings.join(", "), q(&env), q(&example))
            })
            .collect();
        body.push_str(&format!(
            "    /**\n     * Stop before anything is emptied while a named connection is still the\n     * database .env gives it: the tests need one of their own, set in phpunit.xml.\n     */\n    private function keepOutOfTheDatabasesInEnv(): void\n    {{\n        $file = $this->app->environmentPath().DIRECTORY_SEPARATOR.'.env';\n        $env = is_file($file) ? Dotenv::parse((string) file_get_contents($file)) : [];\n        $inEnv = [\n{in_env}        ];\n        $parser = new ConfigurationUrlParser;\n        foreach ($inEnv as $name => [$outside, $prefix, $example]) {{\n            $testing = $parser->parseConfiguration(config(\"database.connections.{{$name}}\"));\n            if ($this->databaseOf($testing) !== $this->databaseOf($parser->parseConfiguration($outside))) {{\n                continue;\n            }}\n            $add = \"<env name=\\\"{{$prefix}}_DATABASE\\\" value=\\\"{{$example}}\\\"/>\";\n            if (! empty($outside['url'])) {{\n                $add .= \" and <env name=\\\"{{$prefix}}_URL\\\" value=\\\"\\\"/>\";\n            }}\n            $this->fail(\"The tests would empty the database of the `{{$name}}` connection, and it is the one .env gives it. Give the tests a database of their own: add {{$add}} to phpunit.xml, or a database made for them. Nothing was emptied.\");\n        }}\n    }}\n\n    /**\n     * Where a connection's database is: its file, or its server and its name.\n     *\n     * @param  array<string, mixed>  $settings\n     */\n    private function databaseOf(array $settings): string\n    {{\n        $database = (string) ($settings['database'] ?? '');\n        if (($settings['driver'] ?? null) === 'sqlite') {{\n            return realpath($database) ?: realpath(base_path($database)) ?: $database;\n        }}\n        $host = (string) ($settings['host'] ?? '');\n\n        return implode(' ', [in_array($host, ['localhost', '::1'], true) ? '127.0.0.1' : $host, (string) ($settings['port'] ?? ''), $database]);\n    }}\n\n"
        ));
    }
    let scout = if searchable {
        "        // Searches are answered in memory, whatever engine the app uses.\n        config(['scout.driver' => 'collection']);\n"
    } else {
        ""
    };
    if !scout.is_empty() {
        body.push_str(&format!("    protected function setUp(): void\n    {{\n        parent::setUp();\n\n{scout}    }}\n"));
    }
    uses.sort();
    let body = body.trim_end().to_string();
    let content = format!(
        "{HEADER}namespace Tests\\Feature\\Highlevel;\n\n{}\n\n/**\n * What every generated test starts from: empty databases.\n */\nabstract class HighlevelTestCase extends TestCase\n{{\n    use RefreshDatabase;\n{}}}\n",
        uses.join("\n"),
        if body.is_empty() { String::new() } else { format!("\n{body}\n") }
    );
    GenFile::new("tests/Feature/Highlevel/HighlevelTestCase.php", content)
}

fn api_case(app: &AppManifest) -> GenFile {
    let mut body = String::from("    protected function setUp(): void\n    {\n        parent::setUp();\n\n        // Jobs are recorded, not run.\n        Queue::fake();\n    }\n\n");
    let role = if app.uses_roles() {
        "    protected function user(?string $role = null): User\n    {\n        $user = User::factory()->create();\n        if ($role !== null) {\n            $user->forceFill(['role' => $role])->save();\n        }\n\n        return $user;\n    }\n"
    } else {
        "    protected function user(): User\n    {\n        return User::factory()->create();\n    }\n"
    };
    body.push_str(role);
    let content = format!(
        "{HEADER}namespace Tests\\Feature\\Highlevel;\n\nuse App\\Models\\User;\nuse Illuminate\\Support\\Facades\\Queue;\n\n/**\n * What every generated API test starts from: empty databases and a user to sign in as.\n */\nabstract class ApiTestCase extends HighlevelTestCase\n{{\n{body}}}\n"
    );
    GenFile::new("tests/Feature/Highlevel/ApiTestCase.php", content)
}

fn auth_test(api: &ApiInfo) -> GenFile {
    let v = studly(&api.version);
    let base = format!("/api/{}/auth", api.version);
    let register = if api.register {
        format!(
            "\n    public function test_anyone_can_register(): void\n    {{\n        $account = ['name' => 'Ada', 'email' => 'ada@example.com', 'password' => 'correct horse battery', 'password_confirmation' => 'correct horse battery'];\n\n        $this->postJson('{base}/register', [])\n            ->assertStatus(422)\n            ->assertJsonValidationErrors(['name', 'email', 'password']);\n        $token = $this->postJson('{base}/register', $account)\n            ->assertStatus(201)\n            ->assertJsonPath('data.user.email', 'ada@example.com')\n            ->json('data.token');\n        $this->postJson('{base}/register', $account)->assertStatus(422)->assertJsonValidationErrors(['email']);\n\n        $this->withToken($token)->getJson('{base}/me')->assertStatus(200)->assertJsonPath('data.name', 'Ada');\n    }}\n"
        )
    } else {
        String::new()
    };
    let content = format!(
        "{HEADER}namespace Tests\\Feature\\Highlevel\\Api\\{v};\n\nuse App\\Models\\User;\nuse Illuminate\\Support\\Facades\\Hash;\nuse Tests\\Feature\\Highlevel\\ApiTestCase;\n\nclass AuthTest extends ApiTestCase\n{{\n    public function test_a_user_signs_in_and_out(): void\n    {{\n        $user = User::factory()->create(['password' => Hash::make('correct horse battery')]);\n\n        $this->postJson('{base}/login', ['email' => $user->email, 'password' => 'wrong'])\n            ->assertStatus(422)\n            ->assertJsonValidationErrors(['email']);\n        $token = $this->postJson('{base}/login', ['email' => $user->email, 'password' => 'correct horse battery', 'device_name' => 'phone'])\n            ->assertStatus(200)\n            ->assertJsonPath('data.user.email', $user->email)\n            ->json('data.token');\n\n        $this->getJson('{base}/me')->assertStatus(401);\n        $this->withToken($token)->getJson('{base}/me')->assertStatus(200)->assertJsonPath('data.id', $user->id);\n\n        $this->withToken($token)->postJson('{base}/logout')->assertStatus(204);\n        $this->assertDatabaseCount('personal_access_tokens', 0);\n        $this->app['auth']->forgetGuards();\n        $this->withToken($token)->getJson('{base}/me')->assertStatus(401);\n    }}\n{register}\n    public function test_sign_in_attempts_are_limited(): void\n    {{\n        foreach (range(1, 6) as $attempt) {{\n            $this->postJson('{base}/login', ['email' => 'nobody@example.com', 'password' => 'guess'])->assertStatus(422);\n        }}\n        $this->postJson('{base}/login', ['email' => 'nobody@example.com', 'password' => 'guess'])->assertStatus(429);\n    }}\n}}\n"
    );
    GenFile::new(format!("tests/Feature/Highlevel/Api/{v}/AuthTest.php"), content)
}

/// Who a test signs in as to be let through.
enum Actor {
    Guest,
    Anyone,
    Role(String),
    Owner(String),
    Nobody,
}

fn actor(token_api: bool, rule: Option<&Vec<Allow>>, on_record: bool) -> Actor {
    let Some(rule) = rule else { return Actor::Nobody };
    if rule.contains(&Allow::Public) {
        return Actor::Guest;
    }
    if !token_api {
        return Actor::Nobody;
    }
    if rule.contains(&Allow::Authenticated) {
        return Actor::Anyone;
    }
    for allow in rule {
        if let Allow::Role { role } = allow {
            return Actor::Role(role.clone());
        }
    }
    for allow in rule {
        if let (true, Allow::Owner { field }) = (on_record, allow) {
            return Actor::Owner(field.clone());
        }
    }
    Actor::Nobody
}

/// Where the records of a route's model are served: `/api/v1/orders`.
fn collection(route: &Route) -> String {
    match route.path.split_once("/{id}") {
        Some((base, _)) => base.to_string(),
        None if route.action.is_some() => route.path.rsplit_once('/').map(|(base, _)| base.to_string()).unwrap_or_default(),
        None => route.path.clone(),
    }
}

/// The exposed fields as `assertJsonStructure` takes them.
fn structure(fields: &[String]) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut done: Vec<&str> = Vec::new();
    for path in fields {
        match path.split_once('.') {
            None => parts.push(q(path)),
            Some((head, _)) if !done.contains(&head) => {
                done.push(head);
                let inner: Vec<String> = fields
                    .iter()
                    .filter_map(|p| p.split_once('.'))
                    .filter(|(h, _)| *h == head)
                    .map(|(_, rest)| q(rest))
                    .collect();
                parts.push(format!("{} => {}", q(head), list(&inner)));
            }
            Some(_) => {}
        }
    }
    list(&parts)
}

struct Case<'a> {
    app: &'a AppManifest,
    entity: &'a EntityInfo,
    model: &'a str,
    uri: String,
    token_api: bool,
    /// `, 'analytics'` for a model off the default connection.
    connection: String,
    shape: String,
}

impl Case<'_> {
    fn rule(&self, op: &str) -> Option<&Vec<Allow>> {
        self.app.policies.iter().find(|p| p.entity == self.model).and_then(|p| p.rules.get(op))
    }

    /// The lines that sign the caller in, and what a record needs to belong to them.
    fn sign_in(&self, who: &Actor) -> (String, String) {
        match who {
            Actor::Guest | Actor::Nobody => (String::new(), String::new()),
            Actor::Anyone => ("        Sanctum::actingAs($this->user());\n".to_string(), String::new()),
            Actor::Role(role) => (format!("        Sanctum::actingAs($this->user({}));\n", q(role)), String::new()),
            Actor::Owner(field) => (
                "        Sanctum::actingAs($user = $this->user());\n".to_string(),
                format!("[{} => $user->id]", q(&format!("{field}_id"))),
            ),
        }
    }

    /// The test call for a route, and whether the route is on one record.
    fn method(&self, route: &Route) -> (&'static str, bool) {
        let method = match route.method.as_str() {
            "GET" => "getJson",
            "POST" => "postJson",
            "PUT" => "putJson",
            "PATCH" => "patchJson",
            _ => "deleteJson",
        };
        (method, route.path.contains("{id}"))
    }

    /// A call to the endpoint with nothing worth sending, for the tests of who gets in.
    fn bare_call(&self, route: &Route) -> String {
        let (method, _) = self.method(route);
        let target = match route.path.split_once("{id}") {
            Some((before, after)) => format!("\"{before}{{$record->id}}{after}\""),
            None => q(&route.path),
        };
        let body = if matches!(method, "postJson" | "putJson" | "patchJson") && (route.action.is_none() || !route.inputs.is_empty()) { ", []" } else { "" };
        format!("$this->{method}({target}{body})")
    }

    fn record(&self, state: &str) -> String {
        format!("        $record = {}::factory()->create({state});\n", self.model)
    }

    /// The tests of who is let in, which every operation has.
    fn access(&self, route: &Route) -> String {
        let op = route.operation.as_str();
        let (_, on_record) = self.method(route);
        let mut out = String::new();
        let record = if on_record { self.record("") } else { String::new() };
        if route.auth == "token" {
            out.push_str(&format!(
                "\n    public function test_{op}_needs_a_token(): void\n    {{\n{record}{}{}->assertStatus(401);\n    }}\n",
                if record.is_empty() { "        " } else { "\n        " },
                self.bare_call(route)
            ));
        }
        let open = self.rule(op).is_some_and(|r| r.contains(&Allow::Public) || r.contains(&Allow::Authenticated));
        if self.token_api && !open {
            out.push_str(&format!(
                "\n    public function test_{op}_is_refused_to_a_user_the_policy_does_not_name(): void\n    {{\n        Sanctum::actingAs($this->user());\n{record}\n        {}->assertStatus(403);\n    }}\n",
                self.bare_call(route)
            ));
        }
        // A record's owner is let in whatever their role.
        let owner = self.rule(op).into_iter().flatten().find_map(|a| match a {
            Allow::Owner { field } => Some(field),
            _ => None,
        });
        // Whether an action then goes through depends on what it is sent.
        if let (true, true, Some(field), None) = (self.token_api, on_record, owner, &route.action) {
            let status = if op == "delete" { 204 } else { 200 };
            out.push_str(&format!(
                "\n    public function test_{op}_is_allowed_to_the_{field}_of_the_record(): void\n    {{\n        Sanctum::actingAs($user = $this->user());\n{}\n        {}->assertStatus({status});\n    }}\n",
                self.record(&format!("[{} => $user->id]", q(&format!("{field}_id")))),
                self.bare_call(route)
            ));
        }
        out
    }

    fn columns(&self, request: Option<&String>, api: &str) -> Vec<&FieldInfo> {
        let fields = request
            .and_then(|name| self.app.requests.iter().find(|r| r.api == api && &r.name == name))
            .map(|r| r.fields.as_slice())
            .unwrap_or_default();
        fields.iter().filter_map(|name| self.entity.field(name)).filter(|f| f.column.is_some()).collect()
    }
}

fn controller_test(app: &AppManifest, c: &ControllerInfo) -> GenFile {
    let v = studly(&c.api);
    let entity = app.entity(&c.entity);
    let routes: Vec<&Route> = app.routes.iter().filter(|r| r.api == c.api && r.controller == c.name).collect();
    let fields = routes.iter().find(|r| r.action.is_none() && !r.fields.is_empty()).map(|r| r.fields.clone()).unwrap_or_default();
    let Some(entity) = entity else {
        return GenFile::new(format!("tests/Feature/Highlevel/Api/{v}/{}Test.php", c.entity), String::new());
    };
    let token_api = app.apis.iter().any(|a| a.version == c.api && a.auth == "token");
    let case = Case {
        app,
        entity,
        model: &c.entity,
        uri: routes.first().map(|r| collection(r)).unwrap_or_default(),
        token_api,
        connection: entity.named_connection().map(|n| format!(", {}", q(n))).unwrap_or_default(),
        shape: structure(&fields),
    };
    let (model, uri, shape, table) = (case.model, case.uri.as_str(), case.shape.as_str(), entity.table.as_str());
    let conn = case.connection.as_str();
    let mut methods = String::new();

    for route in &routes {
        let op = route.operation.as_str();
        let (_, on_record) = case.method(route);
        let who = actor(token_api, case.rule(op), on_record);
        let allowed = !matches!(who, Actor::Nobody);
        let (sign_in, state) = case.sign_in(&who);
        methods.push_str(&case.access(route));
        if !allowed {
            continue;
        }
        if route.action.is_some() {
            // What the action does is the application's to test; what the endpoint
            // refuses to pass on to it is tested here.
            let required: Vec<String> = route.inputs.iter().filter(|p| !p.optional).map(|p| q(&p.name)).collect();
            if !required.is_empty() {
                let record = if on_record { case.record(&state) } else { String::new() };
                methods.push_str(&format!(
                    "\n    public function test_{op}_checks_what_is_sent(): void\n    {{\n{sign_in}{record}\n        {}\n            ->assertStatus(422)\n            ->assertJsonValidationErrors({});\n    }}\n",
                    case.bare_call(route),
                    list(&required)
                ));
            }
            continue;
        }
        match op {
            "list" => {
                methods.push_str(&format!(
                    "\n    public function test_list_answers_with_a_page_of_records(): void\n    {{\n{sign_in}        {model}::factory()->count(3)->create();\n\n        $this->getJson('{uri}')\n            ->assertStatus(200)\n            ->assertJsonCount(3, 'data')\n            ->assertJsonPath('meta.total', 3)\n            ->assertJsonStructure(['data' => ['*' => {shape}]]);\n    }}\n"
                ));
                let mut checks = String::new();
                let mut typed = None;
                for name in &route.filters {
                    let Some(f) = entity.field(name) else { continue };
                    let Some(column) = &f.column else { continue };
                    // Tags: a record is listed when one of its tags is the one asked for.
                    if f.kind == "tags" {
                        checks.push_str(&format!(
                            "\n        $value = $records[0]->{column}[0];\n        $this->getJson('{uri}?'.http_build_query([{n} => $value]))\n            ->assertStatus(200)\n            ->assertJsonCount({model}::whereJsonContains({c}, $value)->count(), 'data');\n",
                            n = q(name),
                            c = q(column),
                        ));
                        continue;
                    }
                    if f.kind != "text" && f.kind != "longtext" && f.kind != "email" {
                        typed.get_or_insert(name.clone());
                    }
                    // A date is compared as the database holds it, which a test cannot say in general.
                    if matches!(f.kind.as_str(), "date" | "datetime") {
                        continue;
                    }
                    let sent = if f.kind == "boolean" { "$value ? 1 : 0" } else { "$value" };
                    checks.push_str(&format!(
                        "\n        $value = $records[0]->{column};\n        $this->getJson('{uri}?'.http_build_query([{n} => {sent}]))\n            ->assertStatus(200)\n            ->assertJsonCount({model}::where({c}, $value)->count(), 'data');\n",
                        n = q(name),
                        c = q(column),
                    ));
                }
                if let Some(name) = typed {
                    checks.push_str(&format!(
                        "\n        // A value of the wrong kind is the caller's mistake.\n        $this->getJson('{uri}?{name}=not-a-value')->assertStatus(422)->assertJsonValidationErrors([{}]);\n",
                        q(&name)
                    ));
                }
                if !checks.is_empty() {
                    methods.push_str(&format!(
                        "\n    public function test_list_is_filtered(): void\n    {{\n{sign_in}        $records = {model}::factory()->count(3)->create();\n{checks}    }}\n"
                    ));
                }
                if !route.sorts.is_empty() {
                    let mut checks = String::new();
                    for name in &route.sorts {
                        checks.push_str(&format!(
                            "        $this->getJson('{uri}?sort={name}')->assertStatus(200)->assertJsonPath('data.*.id', {model}::orderBy({c})->orderBy('id')->pluck('id')->all());\n        $this->getJson('{uri}?sort=-{name}')->assertStatus(200)->assertJsonPath('data.*.id', {model}::orderByDesc({c})->orderBy('id')->pluck('id')->all());\n",
                            c = q(name),
                        ));
                    }
                    // The order is told by the ids, so the resource has to show them.
                    if fields.iter().any(|f| f == "id") {
                        methods.push_str(&format!(
                            "\n    public function test_list_is_sorted(): void\n    {{\n{sign_in}        {model}::factory()->count(3)->create();\n\n{checks}    }}\n"
                        ));
                    }
                }
                if route.search {
                    let by = entity
                        .searchable
                        .iter()
                        .find(|name| entity.field(name).is_some_and(|f| !f.optional && f.kind != "enum"))
                        .or(entity.searchable.first());
                    if let (Some(by), true) = (by, fields.iter().any(|f| f == "id")) {
                        methods.push_str(&format!(
                            "\n    public function test_list_is_searched(): void\n    {{\n{sign_in}        $records = {model}::factory()->count(3)->create();\n\n        $this->getJson('{uri}?'.http_build_query(['search' => $records[0]->{by}]))\n            ->assertStatus(200)\n            ->assertJsonFragment(['id' => $records[0]->id]);\n        $this->getJson('{uri}?search=no-record-says-this')->assertStatus(200)->assertJsonCount(0, 'data');\n    }}\n"
                        ));
                    }
                }
            }
            "create" => {
                let columns = case.columns(c.requests.get("create"), &c.api);
                let names: Vec<String> = columns.iter().filter_map(|f| f.column.as_ref()).map(|c| q(c)).collect();
                let uploads: Vec<&FieldInfo> = columns.iter().copied().filter(|f| f.is_file()).collect();
                if uploads.is_empty() {
                    methods.push_str(&format!(
                        "\n    public function test_create_stores_a_record(): void\n    {{\n{sign_in}        $data = Arr::only({model}::factory()->raw(), {});\n\n        $this->postJson('{uri}', $data)\n            ->assertStatus(201)\n            ->assertJsonStructure(['data' => {shape}]);\n\n        $this->assertDatabaseCount('{table}', 1{conn});\n    }}\n",
                        list(&names)
                    ));
                } else {
                    // Files are sent as a form is, and kept on the disk.
                    let sent: String = uploads.iter().map(|f| format!("        $data[{}] = {};\n", q(&f.name), upload(f, &f.name))).collect();
                    let kept: String = uploads.iter().map(|f| format!("        Storage::assertExists($record->{});\n", f.name)).collect();
                    methods.push_str(&format!(
                        "\n    public function test_create_stores_a_record(): void\n    {{\n{sign_in}        Storage::fake();\n        $data = Arr::only({model}::factory()->raw(), {});\n{sent}\n        $this->post('{uri}', $data, ['Accept' => 'application/json'])\n            ->assertStatus(201)\n            ->assertJsonStructure(['data' => {shape}]);\n\n        $this->assertDatabaseCount('{table}', 1{conn});\n        $record = {model}::query()->sole();\n{kept}    }}\n",
                        list(&names)
                    ));
                }
                let required: Vec<String> = columns
                    .iter()
                    .filter(|f| !f.optional && f.default.is_none())
                    .filter_map(|f| f.column.as_ref())
                    .map(|c| q(c))
                    .collect();
                // Formatted text is cleaned of what could run in a reader's browser.
                if let Some(f) = columns.iter().find(|f| f.kind == "richtext") {
                    methods.push_str(&format!(
                        "\n    public function test_formatted_text_is_cleaned(): void\n    {{\n        $record = {model}::factory()->create([{} => '<h1 onclick=\"steal()\">Kept</h1><script>steal()</script><a href=\"javascript:steal()\">link</a>']);\n\n        $this->assertSame('<h2>Kept</h2><a>link</a>', $record->refresh()->{});\n    }}\n",
                        q(&f.name),
                        f.name,
                    ));
                }
                if !required.is_empty() {
                    methods.push_str(&format!(
                        "\n    public function test_create_checks_what_is_sent(): void\n    {{\n{sign_in}\n        $this->postJson('{uri}', [])\n            ->assertStatus(422)\n            ->assertJsonValidationErrors({});\n\n        $this->assertDatabaseCount('{table}', 0{conn});\n    }}\n",
                        list(&required)
                    ));
                }
            }
            "show" => {
                let id = if fields.iter().any(|f| f == "id") { "\n            ->assertJsonPath('data.id', $record->id)" } else { "" };
                methods.push_str(&format!(
                    "\n    public function test_show_answers_with_the_record(): void\n    {{\n{sign_in}{}\n        $this->getJson(\"{uri}/{{$record->id}}\")\n            ->assertStatus(200){id}\n            ->assertJsonStructure(['data' => {shape}]);\n    }}\n\n    public function test_show_answers_404_when_there_is_no_such_record(): void\n    {{\n{sign_in}\n        $this->getJson('{uri}/0')->assertStatus(404);\n    }}\n",
                    case.record(&state)
                ));
                // A file is reached through the link the record gives, and only with its signature.
                if let Some(f) = entity.fields.iter().find(|f| f.is_file() && fields.iter().any(|n| n == &f.name)) {
                    let field = f.name.as_str();
                    methods.push_str(&format!(
                        "\n    public function test_a_file_is_sent_through_its_link(): void\n    {{\n{sign_in}{}        Storage::fake();\n        $record->update([{} => {}]);\n        $url = $this->getJson(\"{uri}/{{$record->id}}\")->assertStatus(200)->json('data.{field}.url');\n\n        $this->get($url)->assertStatus(200)->assertHeader('X-Content-Type-Options', 'nosniff');\n        $this->get(strtok($url, '?'))->assertStatus(403);\n    }}\n",
                        case.record(&state),
                        q(field),
                        upload(f, field),
                    ));
                }
            }
            "update" => {
                let columns = case.columns(c.requests.get("update"), &c.api);
                // A file is left as it is unless one is sent: its test is its own.
                let names: Vec<String> = columns.iter().filter(|f| !f.is_file()).filter_map(|f| f.column.as_ref()).map(|c| q(c)).collect();
                if let Some(f) = columns.iter().find(|f| f.is_file()) {
                    let field = f.name.as_str();
                    methods.push_str(&format!(
                        "\n    public function test_update_replaces_a_file(): void\n    {{\n{sign_in}{}        Storage::fake();\n\n        $this->patch(\"{uri}/{{$record->id}}\", [{n} => {}], ['Accept' => 'application/json'])->assertStatus(200);\n        $first = $record->refresh()->{field};\n        Storage::assertExists($first);\n\n        $this->patch(\"{uri}/{{$record->id}}\", [{n} => {}], ['Accept' => 'application/json'])->assertStatus(200);\n        Storage::assertMissing($first);\n        Storage::assertExists($record->refresh()->{field});\n    }}\n",
                        case.record(&state),
                        upload(f, "first"),
                        upload(f, "second"),
                        n = q(field),
                    ));
                }
                // One field whose new value reads back exactly as it was sent.
                let told = columns
                    .iter()
                    .find(|f| matches!(f.kind.as_str(), "text" | "email" | "enum" | "integer" | "longtext"))
                    .and_then(|f| f.column.as_ref())
                    .map(|column| format!("\n        $this->assertSame($data[{}], $record->refresh()->{column});\n", q(column)))
                    .unwrap_or_default();
                methods.push_str(&format!(
                    "\n    public function test_update_changes_the_record(): void\n    {{\n{sign_in}{}        $data = Arr::only({model}::factory()->raw(), {});\n\n        $this->patchJson(\"{uri}/{{$record->id}}\", $data)\n            ->assertStatus(200)\n            ->assertJsonStructure(['data' => {shape}]);\n{told}    }}\n",
                    case.record(&state),
                    list(&names)
                ));
            }
            _ => {
                methods.push_str(&format!(
                    "\n    public function test_delete_removes_the_record(): void\n    {{\n{sign_in}{}\n        $this->deleteJson(\"{uri}/{{$record->id}}\")->assertStatus(204);\n\n        $this->assertDatabaseMissing('{table}', ['id' => $record->id]{conn});\n    }}\n",
                    case.record(&state)
                ));
                // A deleted record's files go with it.
                if let Some(f) = entity.fields.iter().find(|f| f.is_file()) {
                    let field = f.name.as_str();
                    methods.push_str(&format!(
                        "\n    public function test_delete_removes_its_files(): void\n    {{\n{sign_in}{}        Storage::fake();\n        $record->update([{} => {}]);\n        $kept = $record->{field};\n        Storage::assertExists($kept);\n\n        $this->deleteJson(\"{uri}/{{$record->id}}\")->assertStatus(204);\n\n        Storage::assertMissing($kept);\n    }}\n",
                        case.record(&state),
                        q(field),
                        upload(f, field),
                    ));
                }
            }
        }
    }

    let mut uses = vec![format!("use {};", model_class(app, model)), "use Tests\\Feature\\Highlevel\\ApiTestCase;".to_string()];
    if methods.contains("Arr::only(") {
        uses.push("use Illuminate\\Support\\Arr;".to_string());
    }
    if methods.contains("Sanctum::") {
        uses.push("use Laravel\\Sanctum\\Sanctum;".to_string());
    }
    if methods.contains("UploadedFile::") {
        uses.push("use Illuminate\\Http\\UploadedFile;".to_string());
    }
    if methods.contains("Storage::") {
        uses.push("use Illuminate\\Support\\Facades\\Storage;".to_string());
    }
    uses.sort();
    let content = format!(
        "{HEADER}namespace Tests\\Feature\\Highlevel\\Api\\{v};\n\n{}\n\n/**\n * The {model} endpoints of the {} API: who is let in, what they take and what they answer.\n */\nclass {model}Test extends ApiTestCase\n{{{}}}\n",
        uses.join("\n"),
        c.api,
        methods.trim_start_matches('\n').lines().map(|l| format!("\n{l}")).collect::<String>() + "\n",
    );
    GenFile::new(format!("tests/Feature/Highlevel/Api/{v}/{model}Test.php"), content)
}
