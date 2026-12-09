//! Drives the built binary through a whole project.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Run {
    code: i32,
    out: String,
    err: String,
}

fn highlevel(dir: &Path, args: &[&str]) -> Run {
    highlevel_with(dir, args, &[])
}

/// The binary run with these environment variables set, as `dev` runs it.
fn highlevel_with(dir: &Path, args: &[&str], vars: &[(&str, &str)]) -> Run {
    let output = Command::new(env!("CARGO_BIN_EXE_highlevel"))
        .arg("-C")
        .arg(dir)
        .args(args)
        .envs(vars.iter().copied())
        .output()
        .expect("the binary runs");
    Run {
        code: output.status.code().unwrap_or(-1),
        out: String::from_utf8_lossy(&output.stdout).to_string(),
        err: String::from_utf8_lossy(&output.stderr).to_string(),
    }
}

/// A fresh project folder holding a copy of the example app's entries.
fn project(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&dir);
    copy(&Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/shop/highlevel"), &dir.join("highlevel"));
    dir
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn json(run: &Run) -> serde_json::Value {
    serde_json::from_str(&run.out).unwrap_or_else(|e| panic!("not JSON ({e}): {}", run.out))
}

/// Put the example's written PHP bodies in place, as a person would write them.
fn write_bodies(dir: &Path) {
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/shop/highlevel/native");
    copy(&from, &dir.join("highlevel/native"));
}

#[test]
fn check_plan_apply_cycle() {
    let dir = project("cycle");
    // Start as a project whose native functions have been declared but not written.
    fs::remove_dir_all(dir.join("highlevel/native")).unwrap();

    let check = highlevel(&dir, &["check"]);
    assert_eq!(check.code, 0, "{}", check.err);

    // Planning changes nothing on disk.
    let plan = highlevel(&dir, &["plan", "--json"]);
    assert_eq!(plan.code, 0, "{}", plan.err);
    assert_eq!(json(&plan)["summary"]["update"], 0);
    assert!(!dir.join("app").exists());
    assert!(!dir.join("highlevel/state/files.json").exists());

    // Functions that are only stubs block generation, and the stubs get written.
    let blocked = highlevel(&dir, &["apply", "--no-app"]);
    assert_eq!(blocked.code, 1);
    assert!(blocked.err.contains("send_receipt"), "{}", blocked.err);
    assert!(!dir.join("app").exists());
    for ext in ["php", "go", "rs"] {
        assert!(dir.join(format!("highlevel/native/send_receipt.{ext}")).exists());
    }

    write_bodies(&dir);
    let apply = highlevel(&dir, &["apply", "--no-app"]);
    assert_eq!(apply.code, 0, "{}", apply.err);
    // Each domain's code sits together under app/Domains.
    assert!(dir.join("app/Domains/Sales/Models/Order.php").exists());
    assert!(dir.join("app/Domains/Sales/Jobs/SendReceipt.php").exists());
    assert!(dir.join("app/Domains/Analytics/Policies/PageViewPolicy.php").exists());
    assert!(dir.join("config/highlevel.php").exists());
    // All state is JSON under highlevel/state.
    for file in ["files.json", "app.json", "schema.json", "migrations/000001.json"] {
        assert!(dir.join("highlevel/state").join(file).exists(), "{file}");
    }
    let app: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.join("highlevel/state/app.json")).unwrap()).unwrap();
    assert_eq!(app["domains"], serde_json::json!(["Analytics", "Sales"]));
    assert_eq!(app["connections"]["analytics"], "sqlite");
    assert_eq!(app["routes"].as_array().unwrap().len(), 31);
    let guest = app["routes"].as_array().unwrap().iter().find(|r| r["path"] == "/api/v1/page-views" && r["method"] == "POST").unwrap();
    assert_eq!((guest["auth"].as_str(), guest["allowed"].as_str()), (Some("optional"), Some("public")));
    assert_eq!(app["schedules"][0]["cron"], "0 2 * * *");
    // The manifest is a set of registries, named in Laravel's words.
    for registry in [
        "models", "observers", "policies", "events", "listeners", "jobs", "commands", "notifications",
        "services", "actions", "middleware", "requests", "resources", "controllers", "routes", "schedules",
    ] {
        assert!(app[registry].is_array(), "{registry}");
    }
    assert_eq!(app["listeners"][0]["name"], "SendReceiptOnOrderCreated");
    assert_eq!(app["listeners"][0]["event"], "OrderCreated");
    assert_eq!(app["policies"].as_array().unwrap().len(), 5);
    // Each registry entry is one generated class, and files.json says which.
    let files: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.join("highlevel/state/files.json")).unwrap()).unwrap();
    for (file, from) in [
        ("app/Domains/Sales/Models/Order.php", "models/Order"),
        ("app/Domains/Sales/Observers/OrderObserver.php", "observers/OrderObserver"),
        ("app/Domains/Sales/Events/OrderCreated.php", "events/OrderCreated"),
        ("app/Domains/Sales/Listeners/SendReceiptOnOrderCreated.php", "listeners/SendReceiptOnOrderCreated"),
        ("app/Domains/Sales/Console/Commands/RunPruneDrafts.php", "commands/RunPruneDrafts"),
        ("app/Domains/Sales/Http/Requests/Api/V1/StoreOrderRequest.php", "requests/v1/StoreOrderRequest"),
        ("app/Highlevel/OptionalAuth.php", "middleware/OptionalAuth"),
    ] {
        assert_eq!(files["files"][file]["from"], from, "{file}");
    }
    // A model is two classes: the generated base, written on every apply, and
    // the class at the usual path, written once and then the developer's.
    assert_eq!(files["files"]["app/Domains/Sales/Models/Order.php"]["owned"], true);
    assert_eq!(files["files"]["app/Highlevel/Generated/Domains/Sales/Models/Order.php"]["from"], "models/Order");
    assert!(files["files"]["app/Highlevel/Generated/Domains/Sales/Models/Order.php"].get("owned").is_none());
    let yours = fs::read_to_string(dir.join("app/Domains/Sales/Models/Order.php")).unwrap();
    assert!(yours.contains("use App\\Highlevel\\Generated\\Domains\\Sales\\Models\\Order as Generated;"), "{yours}");
    assert!(yours.contains("class Order extends Generated\n{"), "{yours}");
    let order = fs::read_to_string(dir.join("app/Highlevel/Generated/Domains/Sales/Models/Order.php")).unwrap();
    assert!(order.contains("namespace App\\Highlevel\\Generated\\Domains\\Sales\\Models;"), "{order}");
    assert!(order.contains("\nabstract class Order extends Model"), "{order}");
    assert!(order.contains("#[ObservedBy(OrderObserver::class)]"));
    // The glossary's terms become docblocks, under the same names the entries use.
    assert!(order.contains("/**\n * A customer's purchase, from draft to shipped.\n"), "{order}");
    assert!(order.contains(" * @property string $total What the customer pays, tax included.\n"), "{order}");
    // A job's steps are calls: standard functions written out, native ones through the wrapper.
    let job = fs::read_to_string(dir.join("app/Domains/Sales/Jobs/PruneDrafts.php")).unwrap();
    assert!(job.contains("$removed = Native::prune_drafts(30);"), "{job}");
    assert!(job.contains("$any_removed = $removed > 0;") && job.contains("use Illuminate\\Support\\Facades\\Log;"), "{job}");
    // A step's term, keyed by its number, is the comment above it.
    assert!(
        job.contains("// Only worth a log line when something was removed.\n        if ($any_removed) {\n            Log::info($message);"),
        "{job}"
    );
    // `registry` lists one, with the files written from each entry.
    let listed = json(&highlevel(&dir, &["--json", "registry", "listeners"]));
    assert_eq!(listed["entries"][0]["entry"]["job"], "SendReceipt");
    assert_eq!(listed["entries"][0]["files"][0], "app/Domains/Sales/Listeners/SendReceiptOnOrderCreated.php");
    assert_eq!(json(&highlevel(&dir, &["--json", "registry"]))["registries"]["routes"], 31);
    assert_eq!(highlevel(&dir, &["registry", "nonsense"]).code, 1);
    let migration = dir.join("database/migrations/2026_01_01_000001_highlevel_batch_1.php");
    let first = fs::read_to_string(&migration).unwrap();
    assert!(first.contains("Schema::create('orders'"));
    // The second connection gets a migration file of its own.
    let analytics = fs::read_to_string(
        dir.join("database/migrations/2026_01_01_000001_highlevel_batch_1_analytics.php"),
    )
    .unwrap();
    assert!(analytics.contains("protected $connection = 'analytics';"));
    assert!(analytics.contains("Schema::connection('analytics')->create('page_views'"));
    assert!(!first.contains("page_views"));
    // While the tests run in memory, so does the second connection: for every
    // test of the app, the starter kit's own too, not only Highlevel's.
    let provider = fs::read_to_string(dir.join("app/Providers/HighlevelServiceProvider.php")).unwrap();
    assert!(provider.contains("$inMemory = $this->app->runningUnitTests()\n            && config('database.connections.'.config('database.default').'.database') === ':memory:';"), "{provider}");
    assert!(provider.contains("if ($inMemory) {\n                $connection = ['driver' => 'sqlite', 'database' => ':memory:'"), "{provider}");
    // Highlevel's tests name the default connection as Laravel names it in the
    // app's other tests, so that all of them share its database in memory, and
    // migrate again when an earlier test did not keep the second one's.
    let case = fs::read_to_string(dir.join("tests/Feature/Highlevel/HighlevelTestCase.php")).unwrap();
    assert!(case.contains("protected function connectionsToTransact(): array\n    {\n        return [config('database.default'), 'analytics'];"), "{case}");
    assert!(case.contains("if (! isset(RefreshDatabaseState::$inMemoryConnections[$name])) {\n                    RefreshDatabaseState::$migrated = false;"), "{case}");
    // A rule that lets guests in is not put behind the token check.
    let routes = fs::read_to_string(dir.join("routes/highlevel/api_v1.php")).unwrap();
    assert!(routes.contains("Route::post('page-views', [PageViewController::class, 'store'])->middleware(OptionalAuth::class.':sanctum')->name('page_views.store');"));
    assert!(routes.contains("Route::get('customers', [CustomerController::class, 'index'])->middleware('auth:sanctum')->name('customers.index');"));
    // Every generated route is named under `highlevel.`, a name no route of the developer's own takes.
    assert!(routes.contains("    ->name('highlevel.api.v1.')\n    ->group("), "{routes}");
    assert!(routes.contains("[OrderController::class, 'shipPaid'])->middleware('auth:sanctum')->name('orders.ship_paid');"), "{routes}");
    assert!(routes.contains("[AuthController::class, 'login'])->middleware('throttle:6,1')->name('auth.login');"), "{routes}");

    // A second apply finds nothing to do.
    let again = highlevel(&dir, &["plan", "--json"]);
    let summary = &json(&again)["summary"];
    assert_eq!((summary["create"].as_u64(), summary["update"].as_u64(), summary["delete"].as_u64()), (Some(0), Some(0), Some(0)));

    // A new field becomes a second batch; the first migration is left alone.
    let add = highlevel(&dir, &["add", "field", "Order", "shipped_at:datetime?"]);
    assert_eq!(add.code, 0, "{}", add.err);
    let apply = highlevel(&dir, &["apply", "--no-app"]);
    assert_eq!(apply.code, 0, "{}", apply.err);
    let second =
        fs::read_to_string(dir.join("database/migrations/2026_01_01_000002_highlevel_batch_2.php")).unwrap();
    assert!(second.contains("$table->dateTime('shipped_at')->nullable()"));
    assert_eq!(fs::read_to_string(&migration).unwrap(), first);
    let model = fs::read_to_string(dir.join("app/Highlevel/Generated/Domains/Sales/Models/Order.php")).unwrap();
    assert!(model.contains("'shipped_at'"));
    // The developer's class is not written again.
    assert_eq!(fs::read_to_string(dir.join("app/Domains/Sales/Models/Order.php")).unwrap(), yours);
    // A model in another domain is imported, as Pint would have it.
    assert!(model.contains("use App\\Models\\User;\n"), "{model}");
    assert!(model.contains("belongsTo(User::class, 'owner_id')"), "{model}");
}

#[test]
fn escaped_files_stop_apply() {
    let dir = project("escaped");
    write_bodies(&dir);
    assert_eq!(highlevel(&dir, &["apply", "--no-app"]).code, 0);

    // The class at the usual path is the developer's: an edit there is expected,
    // is not escaped, and outlives every apply.
    let yours = dir.join("app/Domains/Sales/Models/Order.php");
    let stub = fs::read_to_string(&yours).unwrap();
    let edited = stub.replace("    //\n", "    public function scopeRecent($query)\n    {\n        return $query->latest();\n    }\n");
    assert_ne!(edited, stub);
    fs::write(&yours, &edited).unwrap();
    assert_eq!(json(&highlevel(&dir, &["status", "--json"]))["escaped"], serde_json::json!([]));
    highlevel(&dir, &["add", "field", "Order", "note:string?"]);
    let applied = highlevel(&dir, &["apply", "--no-app"]);
    assert_eq!(applied.code, 0, "{}", applied.err);
    assert_eq!(fs::read_to_string(&yours).unwrap(), edited);

    // A hand edit to a generated file changes its hash.
    let model = dir.join("app/Highlevel/Generated/Domains/Sales/Models/Order.php");
    let original = fs::read_to_string(&model).unwrap();
    assert!(original.contains("'note'"), "{original}");
    fs::write(&model, format!("{original}\n// a hand edit\n")).unwrap();

    let status = json(&highlevel(&dir, &["status", "--json"]));
    assert_eq!(status["escaped"], serde_json::json!(["app/Highlevel/Generated/Domains/Sales/Models/Order.php"]));
    let help = status["escaped_help"].as_str().unwrap_or_default().to_string();
    assert!(help.contains("into app/Domains/Sales/Models/Order.php, the class of yours over"), "{help}");
    // While the entries are invalid there is no plan, and the ways on are the same.
    let entry = dir.join("highlevel/domains/sales/models/Order.json");
    let valid = fs::read_to_string(&entry).unwrap();
    fs::write(&entry, valid.replacen("\"fields\": [", "\"fields\": [{\"name\": \"x\", \"type\": \"nope\"}, ", 1)).unwrap();
    let invalid = highlevel(&dir, &["status"]);
    assert_eq!(invalid.code, 1);
    assert!(invalid.out.contains("\nProblems\n") && invalid.out.contains(&format!("  ! app/Highlevel/Generated/Domains/Sales/Models/Order.php\n  {}\n", help.lines().next().unwrap())), "{}", invalid.out);
    assert_eq!(json(&highlevel(&dir, &["status", "--json"]))["escaped_help"], help.as_str());
    fs::write(&entry, valid).unwrap();

    let refused = highlevel(&dir, &["apply", "--no-app"]);
    assert_eq!(refused.code, 1);
    assert!(refused.err.contains("edited by hand"), "{}", refused.err);
    assert!(fs::read_to_string(&model).unwrap().contains("a hand edit"));

    // The same goes for a migration.
    let migration = dir.join("database/migrations/2026_01_01_000001_highlevel_batch_1.php");
    let written = fs::read_to_string(&migration).unwrap();
    fs::write(&migration, format!("{written}\n// changed\n")).unwrap();
    let status = json(&highlevel(&dir, &["status", "--json"]));
    assert_eq!(status["escaped"].as_array().unwrap().len(), 2);

    // --force puts the generated content back.
    let forced = highlevel(&dir, &["apply", "--no-app", "--force"]);
    assert_eq!(forced.code, 0, "{}", forced.err);
    assert_eq!(fs::read_to_string(&model).unwrap(), original);
    assert_eq!(fs::read_to_string(&migration).unwrap(), written);
    assert_eq!(json(&highlevel(&dir, &["status", "--json"]))["escaped"], serde_json::json!([]));
}

#[test]
fn destructive_changes_need_consent() {
    let dir = project("destructive");
    write_bodies(&dir);
    assert_eq!(highlevel(&dir, &["apply", "--no-app"]).code, 0);

    // Take `note` out of the model and out of everything that names it.
    let sales = dir.join("highlevel/domains/sales");
    let model = sales.join("models/Order.json");
    let text = fs::read_to_string(&model).unwrap();
    let line = "    {\"name\": \"note\", \"type\": \"longtext\", \"optional\": true},\n";
    assert!(text.contains(line), "{text}");
    fs::write(&model, text.replace(line, "").replace("\"searchable\": [\"number\", \"note\"]", "\"searchable\": [\"number\"]")).unwrap();
    for file in ["resources/v1/OrderResource.json", "requests/v1/StoreOrderRequest.json", "requests/v1/UpdateOrderRequest.json"] {
        let path = sales.join(file);
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"note\", "), "{file}: {text}");
        fs::write(&path, text.replace("\"note\", ", "")).unwrap();
    }
    let page = sales.join("pages/Order.list.json");
    let text = fs::read_to_string(&page).unwrap();
    let column = "        {\"field\": \"note\", \"limit\": 40, \"hidden\": true},\n";
    assert!(text.contains(column) && text.contains("\"note\", "), "{text}");
    fs::write(&page, text.replace(column, "").replace("\"note\", ", "")).unwrap();
    // The form's section for it goes too.
    let form = sales.join("forms/Order.json");
    let text = fs::read_to_string(&form).unwrap();
    let start = text.find(",\n    {\n      \"title\": \"Packing\"").expect(&text);
    let end = start + text[start..].find("\n    }").unwrap() + "\n    }".len();
    fs::write(&form, format!("{}{}", &text[..start], &text[end..])).unwrap();

    // Dropping the field loses data, and removing it from the API breaks clients.
    let refused = highlevel(&dir, &["apply", "--no-app"]);
    assert_eq!(refused.code, 1);
    assert!(refused.err.contains("drop column orders.note"), "{}", refused.err);
    assert!(refused.err.contains("GET /api/v1/orders: remove field `note`"), "{}", refused.err);
    let half = highlevel(&dir, &["apply", "--no-app", "--allow-destructive"]);
    assert_eq!(half.code, 1);
    assert!(half.err.contains("--allow-breaking"), "{}", half.err);
    assert!(!dir.join("highlevel/state/migrations/000002.json").exists());

    let allowed = highlevel(&dir, &["apply", "--no-app", "--allow-destructive", "--allow-breaking"]);
    assert_eq!(allowed.code, 0, "{}", allowed.err);
    assert!(dir.join("highlevel/state/migrations/000002.json").exists());
}

#[test]
fn a_new_field_reaches_the_api_and_the_forms_as_in_the_console() {
    let dir = project("field_reach");
    let entry = |path: &str| -> serde_json::Value {
        serde_json::from_str(&fs::read_to_string(dir.join("highlevel/domains/sales").join(path)).unwrap()).unwrap()
    };
    let has = |path: &str, key: &str, name: &str| entry(path)[key].as_array().unwrap().iter().any(|f| f == name);

    // By default, as the console's form: the responses and the table, the requests and the forms.
    let add = highlevel(&dir, &["add", "field", "Order", "gift:boolean=false"]);
    assert_eq!(add.code, 0, "{}", add.err);
    assert!(add.out.starts_with("Added field Order.gift, in OrderResource, both requests and the Order.list table\n"), "{}", add.out);
    assert!(has("resources/v1/OrderResource.json", "fields", "gift"));
    assert!(has("requests/v1/StoreOrderRequest.json", "fields", "gift"));
    assert!(has("requests/v1/UpdateOrderRequest.json", "fields", "gift"));
    let columns = &entry("pages/Order.list.json")["blocks"][2]["columns"];
    assert_eq!(columns.as_array().unwrap().last().unwrap(), "gift", "{columns}");

    // Asked to, it stays out of them.
    let add = highlevel(&dir, &["add", "field", "Order", "wrap:boolean=false", "--no-show", "--no-ask"]);
    assert_eq!(add.code, 0, "{}", add.err);
    assert!(add.out.starts_with("Added field Order.wrap\n"), "{}", add.out);
    assert!(!has("resources/v1/OrderResource.json", "fields", "wrap"));
    assert!(!has("requests/v1/StoreOrderRequest.json", "fields", "wrap"));
    let add = highlevel(&dir, &["add", "field", "Order", "label:text?", "--no-ask"]);
    assert!(add.out.starts_with("Added field Order.label, in OrderResource and the Order.list table\n"), "{}", add.out);
    assert!(!has("requests/v1/UpdateOrderRequest.json", "fields", "label"));
    // A relation is shown by the id it points to; the same field twice is refused.
    let add = highlevel(&dir, &["add", "field", "Order", "packer:User?", "--json"]);
    assert_eq!(json(&add)["added"], "field Order.packer, in OrderResource, both requests and the Order.list table", "{}", add.err);
    assert!(has("resources/v1/OrderResource.json", "fields", "packer.id"));
    let again = highlevel(&dir, &["add", "field", "Order", "gift:boolean"]);
    assert_eq!(again.code, 1);
    assert!(again.err.contains("has a field `gift` already"), "{}", again.err);
    // The console sends the field as its entry; a file turns the app's storage on, as there.
    let bare = Path::new(env!("CARGO_TARGET_TMPDIR")).join("field_storage");
    let _ = fs::remove_dir_all(&bare);
    fs::create_dir_all(&bare).unwrap();
    assert_eq!(highlevel(&bare, &["init", "--name", "docs"]).code, 0);
    assert_eq!(highlevel(&bare, &["add", "model", "Doc", "title:text"]).code, 0);
    let add = highlevel(&bare, &["add", "field", "Doc", r#"{"name": "scan", "type": "file", "optional": true}"#]);
    assert_eq!(add.code, 0, "{}", add.err);
    // In no API yet: said so, with the command that puts it there.
    assert!(add.out.contains("Doc is in no API yet") && add.out.contains("`highlevel add resource Doc`"), "{}", add.out);
    assert!(add.out.contains("Note: The app keeps files now"), "{}", add.out);
    assert!(fs::read_to_string(bare.join("highlevel/app.json")).unwrap().contains("\"storage\": \"local\""));
    assert_eq!(highlevel(&bare, &["check"]).code, 0);

    // `add resource` on a model the API serves changes it, a list at a time.
    let bare = highlevel(&dir, &["add", "resource", "Order"]);
    assert_eq!(bare.code, 1);
    assert!(bare.err.contains("is in API v1 already") && bare.err.contains("--fields") && bare.err.contains("--ask"), "{}", bare.err);
    let shown = highlevel(&dir, &["--json", "add", "resource", "Order", "--fields", "id,number,status,total,wrap"]);
    assert_eq!(shown.code, 0, "{}", shown.err);
    // A whole list that leaves fields out says which, and how to put them back.
    let said = json(&shown);
    assert!(said["changed"].as_str().unwrap().starts_with("Order in api v1: OrderResource shows id, number, status, total, wrap, and no longer note, "), "{said}");
    assert_eq!(said["dropped"]["OrderResource"], serde_json::json!(["note", "customer.name", "created_at", "gift", "label", "packer.id"]));
    assert!(said["notes"][0].as_str().unwrap().contains("`highlevel add resource Order --fields +note,+customer.name,"), "{said}");
    assert_eq!(entry("resources/v1/OrderResource.json")["fields"], serde_json::json!(["id", "number", "status", "total", "wrap"]));
    // `+name` and `-name` change the list there is, and drop only what is named.
    let changed = highlevel(&dir, &["add", "resource", "Order", "--fields", "+note,-wrap"]);
    assert_eq!(changed.code, 0, "{}", changed.err);
    assert!(changed.out.starts_with("Changed Order in api v1: OrderResource shows id, number, status, total, note, and no longer wrap\n"), "{}", changed.out);
    assert!(!changed.out.contains("Note:"), "{}", changed.out);
    let changed = highlevel(&dir, &["add", "resource", "Order", "--fields", "-note", "--fields", "+wrap"]);
    assert_eq!(changed.code, 0, "{}", changed.err);
    assert_eq!(entry("resources/v1/OrderResource.json")["fields"], serde_json::json!(["id", "number", "status", "total", "wrap"]));
    let missing = highlevel(&dir, &["add", "resource", "Order", "--fields", "-gift"]);
    assert!(missing.code == 1 && missing.err.contains("there is no `gift` to take out"), "{}", missing.err);
    let mixed = highlevel(&dir, &["add", "resource", "Order", "--fields", "id,+gift"]);
    assert!(mixed.code == 1 && mixed.err.contains("not both"), "{}", mixed.err);
    let asked = highlevel(&dir, &["add", "resource", "Order", "--ask", "number,status,total,note,customer,owner,wrap"]);
    assert_eq!(asked.code, 0, "{}", asked.err);
    assert!(has("requests/v1/StoreOrderRequest.json", "fields", "wrap") && has("requests/v1/UpdateOrderRequest.json", "fields", "wrap"));
    assert!(!has("requests/v1/UpdateOrderRequest.json", "fields", "gift"));
    assert!(asked.out.contains("Note: StoreOrderRequest and UpdateOrderRequest no longer take "), "{}", asked.out);
    let asked = highlevel(&dir, &["add", "resource", "Order", "--ask", "+gift"]);
    assert_eq!(asked.code, 0, "{}", asked.err);
    assert!(has("requests/v1/StoreOrderRequest.json", "fields", "gift") && has("requests/v1/UpdateOrderRequest.json", "fields", "wrap"));
    // Nothing to change is said so.
    let same = highlevel(&dir, &["add", "resource", "Order", "--fields", "id,number,status,total,wrap"]);
    assert_eq!(same.code, 1);
    assert!(same.err.contains("already as asked"), "{}", same.err);
    assert_eq!(highlevel(&dir, &["check"]).code, 0);
}

#[test]
fn an_invalid_edit_writes_nothing() {
    let dir = project("invalid");

    // The model does not exist, so the relation cannot be added.
    let order = dir.join("highlevel/domains/sales/models/Order.json");
    let before = fs::read_to_string(&order).unwrap();
    let add = highlevel(&dir, &["add", "field", "Order", "warehouse:Warehouse"]);
    assert_eq!(add.code, 1);
    assert!(add.err.contains("Warehouse"), "{}", add.err);
    assert_eq!(fs::read_to_string(&order).unwrap(), before);
    // Nor can a step call a function nobody declared.
    let job = highlevel(&dir, &["add", "job", "Broken", "--do", "restock()"]);
    assert_eq!(job.code, 1);
    assert!(job.err.contains("restock"), "{}", job.err);
    assert!(!dir.join("highlevel/jobs/Broken.json").exists());

    // A valid chain of operations builds on itself.
    for args in [
        vec!["add", "model", "Warehouse", "name:text", "capacity:integer:min(0)=0"],
        vec!["add", "native", "restock", "--param", "warehouse:Warehouse", "--returns", "integer"],
        vec![
            "add", "job", "Restock", "--param", "warehouse:Warehouse",
            "--do", "added = restock(warehouse)",
            "--do", "name = str.upper(warehouse.name)",
            "--do", "log.info(name)",
        ],
        vec!["add", "hook", "Warehouse", "created", "Restock"],
        vec!["add", "job", "Nightly", "--sync", "--timeout", "30", "--do", "prune_drafts(7)"],
        vec!["add", "schedule", "daily at 03:30", "Nightly"],
        vec!["add", "model", "Invoice", "number:text:unique", "--domain", "Billing"],
        vec!["add", "term", "Warehouse.capacity", "How many pallets fit."],
        vec!["add", "term", "Restock.2", "Labels are printed in capitals."],
    ] {
        let run = highlevel(&dir, &args);
        assert_eq!(run.code, 0, "{args:?}: {}", run.err);
    }
    // Every entry is a JSON file that says what it is.
    let entry = |path: &str| -> serde_json::Value {
        serde_json::from_str(&fs::read_to_string(dir.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))).unwrap()
    };
    // With a domain the model is filed under it; without one it uses Laravel's own layout.
    let invoice = entry("highlevel/domains/billing/models/Invoice.json");
    assert_eq!((invoice["kind"].as_str(), invoice["domain"].as_str()), (Some("model"), Some("Billing")));
    assert_eq!(entry("highlevel/models/Warehouse.json")["fields"][1], serde_json::json!({"name": "capacity", "type": "integer", "min": 0, "default": 0}));
    let restock = entry("highlevel/jobs/Restock.json");
    assert_eq!(restock["steps"][0], serde_json::json!({"call": "restock", "args": ["$warehouse"], "as": "added"}));
    assert_eq!(restock["steps"][1], serde_json::json!({"call": "str.upper", "args": ["$warehouse.name"], "as": "name"}));
    assert_eq!(entry("highlevel/listeners/RestockOnWarehouseCreated.json")["event"], "WarehouseCreated");
    assert_eq!(entry("highlevel/glossary.json")["terms"]["Restock.2"], "Labels are printed in capitals.");
    // A term has to name something.
    let term = highlevel(&dir, &["add", "term", "Restock.9", "No such step."]);
    assert_eq!(term.code, 1);
    assert!(term.err.contains("Restock.9"), "{}", term.err);

    let plan = highlevel(&dir, &["plan"]).out;
    assert!(plan.contains("+ app/Domains/Billing/Models/Invoice.php"), "{plan}");
    assert!(plan.contains("+ app/Models/Warehouse.php"), "{plan}");
    assert!(plan.contains("+ app/Listeners/RestockOnWarehouseCreated.php"), "{plan}");
    // A resource needs a policy rule for everything it exposes.
    let resource = highlevel(&dir, &["add", "resource", "Warehouse"]);
    assert_eq!(resource.code, 1);
    assert!(resource.err.contains("policy"), "{}", resource.err);
    assert!(!dir.join("highlevel/controllers/v1/WarehouseController.json").exists());
    for args in [
        vec!["add", "policy", "Warehouse", "list,show=authenticated", "create,update=role:admin"],
        vec!["add", "policy", "Warehouse", "delete=role:admin"],
        vec!["add", "resource", "Warehouse"],
        // A model that already has a policy gets the rule added to it.
        vec!["add", "policy", "PageView", "show=role:admin"],
    ] {
        let run = highlevel(&dir, &args);
        assert_eq!(run.code, 0, "{args:?}: {}", run.err);
    }
    assert_eq!(
        entry("highlevel/policies/WarehousePolicy.json")["rules"],
        serde_json::json!({
            "list": ["authenticated"], "show": ["authenticated"],
            "create": ["role:admin"], "update": ["role:admin"], "delete": ["role:admin"]
        })
    );
    assert_eq!(entry("highlevel/controllers/v1/WarehouseController.json")["model"], "Warehouse");
    assert_eq!(entry("highlevel/domains/analytics/policies/PageViewPolicy.json")["rules"]["show"], serde_json::json!(["role:admin"]));

    let schedules = json(&highlevel(&dir, &["schedule", "list", "--json"]));
    let nightly = schedules["schedules"].as_array().unwrap().iter().find(|s| s["job"] == "Nightly").unwrap();
    assert_eq!(nightly["cron"], "30 3 * * *");
    assert_eq!(nightly["run"], "sync");
    assert_eq!(highlevel(&dir, &["check"]).code, 0);
    // What `add` writes is already in the standard layout.
    assert_eq!(json(&highlevel(&dir, &["format", "--json"]))["formatted"], serde_json::json!([]));
}

#[test]
fn entries_are_removed_renamed_and_changed() {
    let dir = project("editing");
    write_bodies(&dir);
    assert_eq!(highlevel(&dir, &["apply", "--no-app"]).code, 0);
    assert_eq!(json(&highlevel(&dir, &["--json", "diff"]))["changes"], serde_json::json!([]));
    let entry = |path: &str| -> serde_json::Value {
        serde_json::from_str(&fs::read_to_string(dir.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))).unwrap()
    };
    let ok = |args: &[&str]| {
        let run = highlevel(&dir, args);
        assert_eq!(run.code, 0, "{args:?}: {}", run.err);
        run
    };

    // A field is renamed wherever it is named, and remembers its old name.
    let field = ok(&["rename", "field", "Order", "number", "reference"]);
    // Code written by hand is not rewritten; the files that name the field are pointed out.
    assert!(
        field.out.contains("Note: highlevel/native/send_receipt.php is written by hand and names `number`; change it there yourself."),
        "{}",
        field.out
    );
    let order = entry("highlevel/domains/sales/models/Order.json");
    assert_eq!(order["fields"][0], serde_json::json!({"name": "reference", "was": "number", "type": "text", "unique": true}));
    assert_eq!(entry("highlevel/domains/sales/requests/v1/StoreOrderRequest.json")["fields"][0], "reference");
    assert_eq!(entry("highlevel/domains/sales/resources/v1/OrderResource.json")["fields"][1], "reference");
    assert_eq!(entry("highlevel/domains/sales/forms/Order.json")["sections"][0]["fields"][0]["field"], "reference");
    // A step that reaches into the record follows.
    let job = entry("highlevel/domains/sales/jobs/SendReceipt.json");
    assert_eq!(job["steps"][1]["args"][1], "$order.reference");
    assert!(entry("highlevel/glossary.json")["terms"]["Order.reference"].is_string());
    // So does a text, in a step or in a notification, and what a notification keeps.
    assert_eq!(entry("highlevel/domains/sales/actions/PayOrder.json")["steps"][0]["fail"]["text"], "Order {order.reference} is not a draft.");
    let shipped = entry("highlevel/domains/sales/notifications/OrderShipped.json");
    assert_eq!(shipped["subject"], "Order {order.reference} has shipped");
    assert_eq!(shipped["data"]["number"], "$order.reference");
    // A field named in a `where`, a `set` or a `sort` is that model's field.
    ok(&["rename", "field", "Order", "status", "state"]);
    let ship = entry("highlevel/domains/sales/actions/ShipPaidOrders.json");
    assert_eq!(ship["steps"][0]["where"], serde_json::json!({"state": "paid"}));
    assert_eq!(ship["steps"][1]["do"][0]["set"], serde_json::json!({"state": "shipped"}));
    assert_eq!(entry("highlevel/domains/sales/actions/Revenue.json")["steps"][0]["then"][0]["where"]["state"], serde_json::json!({"in": ["paid", "shipped"]}));
    // A field the form shows on another's value follows that one.
    assert_eq!(entry("highlevel/domains/sales/forms/Order.json")["sections"][2]["fields"][0]["when"], serde_json::json!({"state": ["paid", "shipped"]}));
    ok(&["rename", "field", "Order", "state", "status"]);
    ok(&["rename", "field", "OrderItem", "order", "purchase"]);
    assert_eq!(entry("highlevel/domains/sales/actions/PayOrder.json")["steps"][1]["where"], serde_json::json!({"purchase": "$order"}));
    assert_eq!(entry("highlevel/domains/sales/actions/AddItem.json")["steps"][1]["set"]["purchase"], "$order");
    ok(&["rename", "field", "OrderItem", "purchase", "order"]);
    ok(&["check"]);

    // A model takes the entries named after it along, and their files.
    let renamed = ok(&["rename", "model", "Order", "Purchase"]);
    assert!(renamed.out.contains("7 entries named after it"), "{}", renamed.out);
    assert!(renamed.out.contains("Note: highlevel/native/prune_drafts.php is written by hand and names `Order`"), "{}", renamed.out);
    assert!(renamed.out.contains("Note: highlevel/native/send_receipt.php is written by hand and names `Order`"), "{}", renamed.out);
    assert!(!dir.join("highlevel/domains/sales/models/Order.json").exists());
    let purchase = entry("highlevel/domains/sales/models/Purchase.json");
    assert_eq!((purchase["name"].as_str(), purchase["was"].as_str()), (Some("Purchase"), Some("Order")));
    assert_eq!(entry("highlevel/domains/sales/policies/PurchasePolicy.json")["model"], "Purchase");
    assert_eq!(entry("highlevel/domains/sales/listeners/SendReceiptOnPurchaseCreated.json")["event"], "PurchaseCreated");
    assert_eq!(entry("highlevel/domains/sales/controllers/v1/PurchaseController.json")["requests"]["create"], "StorePurchaseRequest");
    assert_eq!(entry("highlevel/domains/sales/models/Customer.json")["fields"][2]["model"], "Purchase");
    assert_eq!(entry("highlevel/domains/sales/jobs/SendReceipt.json")["params"][0]["type"], "Purchase");
    assert_eq!(entry("highlevel/services/send_receipt.json")["params"][0]["type"], "Purchase");
    // Steps that name the model follow; an action keeps the name it was given.
    let ship = entry("highlevel/domains/sales/actions/ShipPaidOrders.json");
    assert_eq!(ship["steps"][0]["query"], "Purchase");
    assert_eq!(entry("highlevel/domains/sales/actions/Revenue.json")["steps"][1]["sum"], "Purchase.total");
    assert_eq!(entry("highlevel/domains/sales/actions/PayOrder.json")["params"][0]["type"], "Purchase");
    assert_eq!(entry("highlevel/domains/sales/controllers/v1/PurchaseController.json")["endpoints"][0]["action"], "PayOrder");
    assert!(entry("highlevel/domains/sales/policies/PurchasePolicy.json")["rules"]["pay"].is_array());
    // An action, a notification and a job are renamed wherever a step or an endpoint names them.
    ok(&["rename", "action", "PayOrder", "PayPurchase"]);
    assert_eq!(entry("highlevel/domains/sales/controllers/v1/PurchaseController.json")["endpoints"][0]["action"], "PayPurchase");
    assert!(entry("highlevel/glossary.json")["terms"]["PayPurchase.3"].is_string());
    ok(&["rename", "notification", "OrderPaid", "PurchasePaid"]);
    assert_eq!(entry("highlevel/domains/sales/actions/PayPurchase.json")["steps"][4]["with"], "PurchasePaid");
    ok(&["rename", "job", "SendReceipt", "MailReceipt"]);
    assert_eq!(entry("highlevel/domains/sales/actions/PayPurchase.json")["steps"][5]["dispatch"], "MailReceipt");
    ok(&["rename", "job", "MailReceipt", "SendReceipt"]);
    ok(&["check"]);
    assert!(entry("highlevel/glossary.json")["terms"]["Purchase.reference"].is_string());
    // A field of a model renamed since the last apply remembers its old name
    // all the same; given that name back, it has nothing to rename.
    ok(&["rename", "field", "Purchase", "status", "phase"]);
    let field = |name: &str| entry("highlevel/domains/sales/models/Purchase.json")["fields"].as_array().unwrap().iter().find(|f| f["name"] == name).cloned().unwrap();
    assert_eq!(field("phase")["was"], "status");
    let plan = highlevel(&dir, &["plan"]).out;
    assert!(plan.contains("rename column purchases.status to phase") && !plan.contains("drop "), "{plan}");
    ok(&["rename", "field", "Purchase", "phase", "status"]);
    assert!(field("status").get("was").is_none(), "{}", field("status"));

    // The plan renames the table and the column; nothing is dropped.
    let plan = highlevel(&dir, &["plan"]).out;
    assert!(plan.contains("rename table orders to purchases"), "{plan}");
    assert!(plan.contains("rename column purchases.number to reference"), "{plan}");
    assert!(!plan.contains("drop "), "{plan}");
    // The old routes are gone, which clients would notice.
    assert_eq!(highlevel(&dir, &["apply", "--no-app"]).code, 1);
    ok(&["apply", "--no-app", "--allow-breaking"]);
    let migration =
        fs::read_to_string(dir.join("database/migrations/2026_01_01_000002_highlevel_batch_2.php")).unwrap();
    assert!(migration.contains("Schema::rename('orders', 'purchases');"), "{migration}");
    assert!(migration.contains("$table->renameColumn('number', 'reference');"), "{migration}");
    assert!(migration.contains("$table->renameIndex('orders_number_unique', 'purchases_number_unique');"), "{migration}");
    assert!(migration.contains("$table->renameIndex('purchases_number_unique', 'purchases_reference_unique');"), "{migration}");
    // Once applied, the old names ask for nothing more.
    assert_eq!(json(&highlevel(&dir, &["plan", "--json"]))["summary"]["create"], 0);

    // Renamed again once that is applied, the `was` left behind names a table
    // and a column that are gone: the rename is from the names as applied.
    ok(&["rename", "field", "Purchase", "reference", "code"]);
    ok(&["rename", "model", "Purchase", "Sale"]);
    let plan = highlevel(&dir, &["plan"]).out;
    assert!(plan.contains("rename table purchases to sales") && plan.contains("rename column sales.reference to code") && !plan.contains("drop "), "{plan}");
    ok(&["rename", "model", "Sale", "Purchase"]);
    ok(&["rename", "field", "Purchase", "code", "reference"]);
    assert_eq!(json(&highlevel(&dir, &["plan", "--json"]))["summary"]["create"], 0);

    // A field's definition changes in place. Narrowing it needs consent.
    ok(&["change", "field", "Purchase", "note:text=none"]);
    let plan = highlevel(&dir, &["plan"]).out;
    assert!(plan.contains("change column purchases.note: longtext to text, now required, default none"), "{plan}");
    let refused = highlevel(&dir, &["apply", "--no-app"]);
    assert_eq!(refused.code, 1);
    assert!(refused.err.contains("--allow-destructive"), "{}", refused.err);
    ok(&["apply", "--no-app", "--allow-destructive"]);
    let migration =
        fs::read_to_string(dir.join("database/migrations/2026_01_01_000003_highlevel_batch_3.php")).unwrap();
    assert!(migration.contains("DB::table('purchases')->whereNull('note')->update(['note' => 'none']);"), "{migration}");
    assert!(migration.contains("$table->string('note')->default('none')->change();"), "{migration}");

    // Removing takes along what exists only for the thing removed.
    let job = ok(&["remove", "job", "PruneDrafts"]);
    assert!(job.out.contains("command RunPruneDrafts"), "{}", job.out);
    assert!(!dir.join("highlevel/schedules.json").exists());
    assert!(entry("highlevel/glossary.json")["terms"]["PruneDrafts.4"].is_null());
    ok(&["remove", "hook", "Purchase", "created", "SendReceipt"]);
    assert!(!dir.join("highlevel/domains/sales/events/PurchaseCreated.json").exists());
    ok(&["remove", "field", "Purchase", "note"]);
    assert!(!fs::read_to_string(dir.join("highlevel/domains/sales/resources/v1/PurchaseResource.json")).unwrap().contains("note"));
    // The form's section held only the note, and goes with it.
    let form: serde_json::Value = serde_json::from_str(&fs::read_to_string(dir.join("highlevel/domains/sales/forms/Purchase.json")).unwrap()).unwrap();
    assert_eq!(form["model"], "Purchase");
    assert_eq!(form["sections"].as_array().unwrap().len(), 2, "{form}");
    // What still depends on it stops the removal, and says why.
    let policy = highlevel(&dir, &["remove", "policy", "Customer", "delete"]);
    assert_eq!(policy.code, 1);
    assert!(policy.err.contains("CustomerController"), "{}", policy.err);
    let model = highlevel(&dir, &["remove", "model", "Customer"]);
    assert_eq!(model.code, 1);
    assert!(model.err.contains("Customer"), "{}", model.err);
    assert!(dir.join("highlevel/domains/sales/models/Customer.json").exists());
    ok(&["remove", "endpoint", "Purchase", "add_item"]);
    assert!(!fs::read_to_string(dir.join("highlevel/domains/sales/policies/PurchasePolicy.json")).unwrap().contains("add_item"));
    ok(&["remove", "resource", "OrderItem"]);
    // Steps that still work on the model stop its removal.
    let used = highlevel(&dir, &["remove", "model", "OrderItem"]);
    assert_eq!(used.code, 1);
    assert!(used.err.contains("AddItem"), "{}", used.err);
    ok(&["remove", "action", "AddItem"]);
    // An action that an endpoint serves stays while it does.
    let served = highlevel(&dir, &["remove", "action", "PayPurchase"]);
    assert_eq!(served.code, 1);
    assert!(served.err.contains("PurchaseController"), "{}", served.err);
    ok(&["remove", "endpoint", "Purchase", "pay"]);
    ok(&["remove", "action", "PayPurchase"]);
    ok(&["remove", "notification", "PurchasePaid"]);
    let gone = ok(&["remove", "model", "OrderItem"]);
    assert!(gone.out.contains("policy OrderItemPolicy"), "{}", gone.out);
    // The list of items on the other side went with it.
    assert!(!fs::read_to_string(dir.join("highlevel/domains/sales/models/Purchase.json")).unwrap().contains("has_many"));
    // A native body written by hand is not deleted with its entry.
    let native = ok(&["remove", "native", "prune_drafts"]);
    assert!(native.out.contains("was kept"), "{}", native.out);
    assert!(dir.join("highlevel/native/prune_drafts.php").exists());
    assert!(dir.join("highlevel/native/prune_drafts.go").exists());

    let diff = highlevel(&dir, &["diff"]).out;
    assert!(diff.contains("- models/OrderItem"), "{diff}");
    assert!(diff.contains("- jobs/PruneDrafts"), "{diff}");
    assert!(diff.contains("~ models/Purchase  (fields, searchable)"), "{diff}");
    // A search follows a field to its new name.
    assert!(fs::read_to_string(dir.join("highlevel/domains/sales/models/Purchase.json")).unwrap().contains("\"searchable\": [\"reference\"]"));
    assert_eq!(highlevel(&dir, &["check"]).code, 0);
}

#[test]
fn endpoints_values_and_domains_are_renamed() {
    let dir = project("renaming");
    write_bodies(&dir);
    let entry = |path: &str| -> serde_json::Value {
        serde_json::from_str(&fs::read_to_string(dir.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))).unwrap()
    };
    let ok = |args: &[&str]| {
        let run = highlevel(&dir, args);
        assert_eq!(run.code, 0, "{args:?}: {}", run.err);
        run
    };
    let refused = |args: &[&str], said: &str| {
        let run = highlevel(&dir, args);
        assert_eq!(run.code, 1, "{args:?}: {}", run.out);
        assert!(run.err.contains(said), "{args:?}: {}", run.err);
    };
    // Pages name the endpoint and the value, and the icons mark them and the domain.
    ok(&["add", "block", "Order.record", r#"{"type": "action", "endpoint": "Order.pay", "title": "Pay it"}"#]);
    ok(&["change", "block", "Order.list", "records", r#"actions=["pay","delete"]"#]);
    ok(&["ui", "icon", "Order.pay", "CreditCard"]);
    ok(&["ui", "icon", "Order.status=paid", "BadgeCheck"]);
    ok(&["ui", "icon", "domain:Sales", "Store"]);
    ok(&["apply", "--no-app"]);

    // An endpoint takes its rule along, the buttons and actions that run it, and its icon.
    let endpoint = ok(&["rename", "endpoint", "Order", "pay", "settle"]);
    assert!(endpoint.out.contains("Note: An endpoint's address is part of the API: `pay` moves to `settle`, so `apply` asks for `--allow-breaking`."), "{}", endpoint.out);
    assert_eq!(entry("highlevel/domains/sales/controllers/v1/OrderController.json")["endpoints"][0], serde_json::json!({"name": "settle", "action": "PayOrder"}));
    let rules = entry("highlevel/domains/sales/policies/OrderPolicy.json")["rules"].clone();
    assert!(rules["settle"].is_array() && rules.get("pay").is_none(), "{rules}");
    let record = entry("highlevel/domains/sales/pages/Order.record.json");
    assert_eq!(record["blocks"][0]["buttons"], serde_json::json!(["settle", "add_item", "receipt", "delete"]));
    assert_eq!(record["blocks"][3]["endpoint"], "Order.settle");
    assert_eq!(entry("highlevel/domains/sales/pages/Order.list.json")["blocks"][2]["actions"], serde_json::json!(["settle", "delete"]));
    let icons = entry("highlevel/ui.json")["icons"].clone();
    assert!(icons["Order.settle"] == "CreditCard" && icons.get("Order.pay").is_none(), "{icons}");
    ok(&["check"]);
    refused(&["rename", "endpoint", "Order", "setle", "charge"], "`Order` has no endpoint `setle`. Did you mean `settle`?");
    refused(&["rename", "endpoint", "Order", "settle", "add_item"], "`Order` already has an endpoint `add_item`.");

    // A value of an enum is renamed wherever a step, a test, a form or a page
    // compares the field with it, and remembers what the rows hold.
    let value = ok(&["rename", "value", "Order", "status", "paid", "settled"]);
    assert!(value.out.contains("Note: The rows that hold `paid` hold `settled` after the next apply."), "{}", value.out);
    let status = || entry("highlevel/domains/sales/models/Order.json")["fields"][1].clone();
    assert_eq!(
        status(),
        serde_json::json!({"name": "status", "type": "enum", "values": ["draft", "settled", "shipped"], "values_was": {"settled": "paid"}, "default": "draft"})
    );
    let ship = entry("highlevel/domains/sales/actions/ShipPaidOrders.json");
    assert_eq!(ship["steps"][0]["where"], serde_json::json!({"status": "settled"}));
    assert_eq!(ship["tests"][0]["records"]["Order"][0]["status"], "settled");
    let pay = entry("highlevel/domains/sales/actions/PayOrder.json");
    assert_eq!(pay["steps"][3]["set"], serde_json::json!({"status": "settled"}));
    assert_eq!(pay["tests"][0]["expect"]["returns"], serde_json::json!({"status": "settled"}));
    assert_eq!(entry("highlevel/domains/sales/actions/Revenue.json")["steps"][0]["then"][0]["where"]["status"], serde_json::json!({"in": ["settled", "shipped"]}));
    assert_eq!(entry("highlevel/domains/sales/forms/Order.json")["sections"][2]["fields"][0]["when"], serde_json::json!({"status": ["settled", "shipped"]}));
    let list = entry("highlevel/domains/sales/pages/Order.list.json");
    assert_eq!(list["blocks"][1]["blocks"][1]["where"], serde_json::json!({"status": "settled"}));
    assert_eq!(list["blocks"][2]["views"][1]["where"], serde_json::json!({"status": "settled"}));
    assert_eq!(entry("highlevel/pages/Overview.json")["blocks"][1]["blocks"][0]["where"]["status"], serde_json::json!({"in": ["settled", "shipped"]}));
    assert_eq!(entry("highlevel/ui.json")["icons"]["Order.status=settled"], "BadgeCheck");
    ok(&["check"]);
    // Renamed again, it still remembers what the rows hold; given that name back, it has nothing to rename.
    ok(&["rename", "value", "Order", "status", "settled", "closed"]);
    assert_eq!(status()["values_was"], serde_json::json!({"closed": "paid"}));
    ok(&["check"]);
    ok(&["rename", "value", "Order", "status", "closed", "paid"]);
    assert_eq!(status(), serde_json::json!({"name": "status", "type": "enum", "values": ["draft", "paid", "shipped"], "default": "draft"}));
    assert!(!highlevel(&dir, &["plan"]).out.contains("rename value"));
    ok(&["rename", "value", "Order", "status", "paid", "settled"]);
    refused(&["rename", "value", "Order", "status", "setled", "closed"], "`Order.status` has no value `setled`. Did you mean `settled`?");
    refused(&["rename", "value", "Order", "state", "paid", "closed"], "Did you mean `status`?");
    refused(&["rename", "value", "Order", "status", "settled", "shipped"], "`Order.status` already has a value `shipped`.");

    // The plan renames the value in the rows, which clients of the API notice; nothing is dropped.
    let plan = highlevel(&dir, &["plan"]).out;
    assert!(plan.contains("rename value orders.status paid to settled"), "{plan}");
    assert!(plan.contains("Order.status: value `paid` is now `settled`  ← breaks existing clients"), "{plan}");
    assert!(plan.contains("remove POST /api/v1/orders/{id}/pay  ← breaks existing clients"), "{plan}");
    assert!(!plan.contains("drop "), "{plan}");
    let breaking = highlevel(&dir, &["apply", "--no-app"]);
    assert_eq!(breaking.code, 1);
    assert!(breaking.err.contains("--allow-breaking"), "{}", breaking.err);
    ok(&["apply", "--no-app", "--allow-breaking"]);
    let migration =
        fs::read_to_string(dir.join("database/migrations/2026_01_01_000002_highlevel_batch_2.php")).unwrap();
    assert!(migration.contains("DB::table('orders')->where('status', 'paid')->update(['status' => 'settled']);"), "{migration}");
    assert!(migration.contains("DB::table('orders')->where('status', 'settled')->update(['status' => 'paid']);"), "{migration}");
    // Once applied, the old value asks for nothing more.
    assert!(!highlevel(&dir, &["plan"]).out.contains("rename value"));

    // A domain takes its entries' folder along, and its icon; the code moves with it, the data stays.
    refused(&["rename", "domain", "Sale", "Commerce"], "There is no domain `Sale`. Did you mean `Sales`?");
    refused(&["rename", "domain", "Sales", "commerce"], "`commerce` is not a domain name.");
    let domain = ok(&["rename", "domain", "Sales", "Commerce"]);
    assert!(domain.out.contains("Note: highlevel/native/send_receipt.php is written by hand and names `App\\Domains\\Sales`"), "{}", domain.out);
    assert!(!dir.join("highlevel/domains/sales").exists());
    assert_eq!(entry("highlevel/domains/commerce/models/Order.json")["domain"], "Commerce");
    assert_eq!(entry("highlevel/domains/commerce/actions/PayOrder.json")["domain"], "Commerce");
    let icons = entry("highlevel/ui.json")["icons"].clone();
    assert!(icons["domain:Commerce"] == "Store" && icons.get("domain:Sales").is_none(), "{icons}");
    ok(&["check"]);
    let plan = highlevel(&dir, &["plan"]).out;
    assert!(!plan.contains("Schema") && !plan.contains("API:"), "{plan}");
    assert!(plan.contains("- app/Domains/Sales/Models/Order.php"), "{plan}");
    ok(&["apply", "--no-app"]);
    assert!(dir.join("app/Domains/Commerce/Models/Order.php").exists());
    assert!(!dir.join("app/Domains/Sales").exists());
    assert!(!dir.join("database/migrations/2026_01_01_000003_highlevel_batch_3.php").exists());
}

#[test]
fn problems_point_into_the_entry() {
    let dir = project("problems");
    let job = dir.join("highlevel/domains/sales/jobs/SendReceipt.json");
    let text = fs::read_to_string(&job).unwrap();
    fs::write(&job, text.replace("\"$order.number\"", "\"$order.nmber\"").replace("\"log.info\"", "\"log.inf\"")).unwrap();
    let check = highlevel(&dir, &["check"]);
    assert_eq!(check.code, 1);
    // Every problem in one run, each with the file and the place inside it.
    assert!(check.err.contains("highlevel/domains/sales/jobs/SendReceipt.json: SendReceipt: steps.2"), "{}", check.err);
    assert!(check.err.contains("nmber"), "{}", check.err);
    assert!(check.err.contains("log.inf"), "{}", check.err);
    assert!(check.err.contains("log.info"), "{}", check.err);

    // A file that is not JSON is reported by line and column.
    fs::write(&job, "{\n  \"kind\": \"job\",\n").unwrap();
    let check = highlevel(&dir, &["check"]);
    assert_eq!(check.code, 1);
    assert!(check.err.contains("SendReceipt.json:3:1"), "{}", check.err);
}

#[test]
fn functions_are_listed() {
    let dir = project("functions");
    let all = json(&highlevel(&dir, &["--json", "functions"]));
    let names: Vec<&str> = all["functions"].as_array().unwrap().iter().filter_map(|f| f["name"].as_str()).collect();
    for name in ["str.upper", "num.add", "log.info", "mail.send", "send_receipt", "prune_drafts"] {
        assert!(names.contains(&name), "{name}: {names:?}");
    }
    let text = highlevel(&dir, &["functions", "str."]).out;
    assert!(text.contains("str.upper") && !text.contains("num.add"), "{text}");
}

/// `git` in a folder, as a person with a name commits.
fn git_in(dir: &Path, args: &[&str]) {
    let done = Command::new("git").args(["-c", "user.name=Ada", "-c", "user.email=ada@example.com", "-c", "init.defaultBranch=main"]).args(args).current_dir(dir).output().expect("git runs");
    assert!(done.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&done.stderr));
}

/// `highlevel deploy` against a stand-in for Laravel Cloud's CLI: what stops
/// a deploy, signing in, a new application and its first deploy streamed,
/// a failed one, and the record of each kept in the project, out of git.
#[cfg(unix)]
#[test]
fn deploy_follows_laravel_cloud_and_keeps_each_record() {
    if Command::new("node").arg("--version").output().is_err() {
        eprintln!("skipped: no node for the stand-in");
        return;
    }
    let dir = project("deploy");
    let fake = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/console/fake-cloud.js");
    let state = dir.join("cloud-state.json");
    let (fake, state) = (fake.to_str().unwrap().to_string(), state.to_str().unwrap().to_string());
    // The project is its own repository, or none, even where the tests run inside one.
    let ceiling = dir.parent().unwrap().to_str().unwrap().to_string();
    let vars = [("HIGHLEVEL_CLOUD", fake.as_str()), ("FAKE_CLOUD_STATE", state.as_str()), ("GIT_CEILING_DIRECTORIES", ceiling.as_str())];
    let deploy = |args: &[&str]| highlevel_with(&dir, &[&["deploy"][..], args].concat(), &vars);

    // No app yet: that is said first, and nothing is asked of Cloud.
    let status = json(&deploy(&["status", "--json"]));
    assert_eq!(status["local"]["blocked"]["step"], "app", "{status}");
    assert_eq!(status["local"]["cli"]["version"], "0.8.8", "{status}");
    let refused = deploy(&[]);
    assert_eq!(refused.code, 1, "{}{}", refused.out, refused.err);
    assert!(refused.err.contains("no app here to deploy"), "{}", refused.err);

    // An app, but no repository for Cloud to build from.
    fs::write(dir.join("artisan"), "<?php\n").unwrap();
    fs::write(dir.join(".gitignore"), "cloud-state.json\n").unwrap();
    assert_eq!(json(&deploy(&["status", "--json"]))["local"]["blocked"]["step"], "repo");
    git_in(&dir, &["init", "-q"]);
    git_in(&dir, &["add", "-A"]);
    git_in(&dir, &["commit", "-qm", "The shop"]);
    assert_eq!(json(&deploy(&["status", "--json"]))["local"]["blocked"]["step"], "remote");

    // On GitHub, as far as this repository knows: `origin/main` holds what is committed.
    git_in(&dir, &["remote", "add", "origin", "git@github.com:acme/shop.git"]);
    git_in(&dir, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    git_in(&dir, &["branch", "-q", "--set-upstream-to=origin/main"]);
    let status = json(&deploy(&["status", "--json"]));
    assert!(status["local"]["blocked"].is_null(), "{status}");
    assert!(status["local"]["left_behind"].is_null(), "{status}");
    assert_eq!(status["local"]["git"]["repository"], "acme/shop");
    assert_eq!(status["cloud"]["signed_in"], false, "{status}");
    let refused = deploy(&[]);
    assert_eq!(refused.code, 1);
    assert!(refused.err.contains("not signed in to Laravel Cloud"), "{}", refused.err);

    // Signed in, and nothing on Cloud deploys this repository yet.
    fs::write(&state, r#"{ "signedIn": true, "apps": [], "deployments": [] }"#).unwrap();
    let refused = deploy(&[]);
    assert_eq!(refused.code, 1);
    assert!(refused.err.contains("Nothing on Laravel Cloud deploys acme/shop yet"), "{}", refused.err);

    // Ship: the application is made, and its first deploy streams its build log.
    let shipped = deploy(&["ship", "--name", "Shop", "--region", "eu-central-1", "--database", "postgres"]);
    assert_eq!(shipped.code, 0, "{}{}", shipped.out, shipped.err);
    for line in ["$ cloud ship --name Shop --region eu-central-1 --database postgres", "Build · Install Composer dependencies", "    Installing dependencies from lock file", "Deploy · Go live", "Live in 6s, at https://shop.laravel.cloud", "kept in .highlevel/deployments/depl-0001.json"] {
        assert!(shipped.out.contains(line), "{line}\n{}", shipped.out);
    }
    let first: serde_json::Value = serde_json::from_str(&fs::read_to_string(dir.join(".highlevel/deployments/depl-0001.json")).unwrap()).unwrap();
    assert_eq!(first["from"], "terminal");
    assert_eq!(first["state"], "ok", "{first}");
    assert_eq!(first["words"], "Deployed");
    assert_eq!(first["application"]["name"], "Shop", "{first}");
    assert_eq!(first["url"], "https://shop.laravel.cloud");
    assert_eq!(first["by"], "Ada Lovelace");
    assert_eq!(first["logs"]["build"]["steps"].as_array().unwrap().len(), 2, "{first}");
    assert!(first["events"].as_array().unwrap().iter().any(|e| e["text"] == "Deployment depl-0001 started."), "{first}");

    // Cloud lists it now: live, and kept here, from a terminal.
    let status = json(&deploy(&["status", "--json"]));
    let listed = &status["cloud"]["deployments"][0];
    assert_eq!(listed["id"], "depl-0001", "{status}");
    assert_eq!(listed["live"], true);
    assert_eq!(listed["kept"], true);
    assert_eq!(listed["from"], "terminal");
    let text = deploy(&["status"]).out;
    assert!(text.contains("Application  Shop (eu-central-1), from acme/shop"), "{text}");

    // A deploy an agent asked for, of a commit that does not build: it fails, and says where.
    fs::write(dir.join("routes.php"), "<?php\n").unwrap();
    git_in(&dir, &["add", "-A"]);
    git_in(&dir, &["commit", "-qm", "Add routes, break the build"]);
    let behind = json(&deploy(&["status", "--json"]));
    assert_eq!(behind["local"]["left_behind"], "1 commit not pushed. Laravel Cloud deploys what `origin/main` holds, without them.", "{behind}");
    git_in(&dir, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    let failed = highlevel_with(&dir, &["deploy"], &[vars[0], vars[1], vars[2], ("HIGHLEVEL_MCP", "1")]);
    assert_eq!(failed.code, 1, "{}{}", failed.out, failed.err);
    assert!(failed.out.contains("Build · Build assets"), "{}", failed.out);
    assert!(failed.out.contains("  It failed at “Build assets”: The build command failed."), "{}", failed.out);
    assert!(failed.err.contains("the deploy did not go live. `highlevel deploy logs` shows each step"), "{}", failed.err);
    let second: serde_json::Value = serde_json::from_str(&fs::read_to_string(dir.join(".highlevel/deployments/depl-0002.json")).unwrap()).unwrap();
    assert_eq!(second["from"], "agent");
    assert_eq!(second["state"], "failed", "{second}");
    assert_eq!(second["failure"], "The build command failed.");
    assert_eq!(second["message"], "Add routes, break the build");

    // Its log, read back from the record: what it was, then each step and its output.
    let logs = deploy(&["logs", "depl-0002"]);
    assert_eq!(logs.code, 0, "{}{}", logs.out, logs.err);
    for line in ["Build failed", "Install Composer dependencies", "Build assets", "error: Could not resolve \"./missing\"", "The build command failed.", "Deploy: did not run, as the build failed."] {
        assert!(logs.out.contains(line), "{line}\n{}", logs.out);
    }

    // A deploy cancelled on Cloud's dashboard while it builds, where alone Cloud
    // cancels one: where to cancel it is said as it starts, and it ends cancelled.
    git_in(&dir, &["commit", "-q", "--allow-empty", "-m", "A slow build"]);
    git_in(&dir, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    let running = Command::new(env!("CARGO_BIN_EXE_highlevel"))
        .arg("-C")
        .arg(&dir)
        .arg("deploy")
        .envs(vars.iter().copied())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let third = dir.join(".highlevel/deployments/depl-0003.json");
    let kept = || serde_json::from_str::<serde_json::Value>(&fs::read_to_string(&third).unwrap_or_default()).unwrap_or_default();
    wait_for("the third deployment's record", || kept()["state"] == "running");
    assert_eq!(kept()["cancellable"], true, "{}", kept());
    assert_eq!(kept()["dashboard"], "https://cloud.laravel.com/acme/shop/production", "{}", kept());
    let mut cloud: serde_json::Value = serde_json::from_str(&fs::read_to_string(&state).unwrap()).unwrap();
    cloud["deployments"][2]["status"] = "cancelled".into();
    fs::write(&state, cloud.to_string()).unwrap();
    let cancelled = running.wait_with_output().unwrap();
    let (out, err) = (String::from_utf8_lossy(&cancelled.stdout), String::from_utf8_lossy(&cancelled.stderr));
    assert_eq!(cancelled.status.code(), Some(1), "{out}{err}");
    assert!(out.contains("  It can be cancelled while it builds, on Laravel Cloud's dashboard: https://cloud.laravel.com/acme/shop/production."), "{out}");
    assert!(out.contains("  Cancelled on Laravel Cloud. What was live stays live."), "{out}");
    assert!(!out.contains("was cancelled.") && !err.contains("Deployment `depl-0003` was cancelled."), "said once: {out}{err}");
    assert!(err.contains("error: the deploy was cancelled, so it did not go live."), "{err}");
    let third = kept();
    assert_eq!(third["state"], "cancelled", "{third}");
    assert_eq!(third["words"], "Cancelled");
    assert_eq!(third["cancellable"], false);
    assert!(deploy(&["status"]).out.contains("  Dashboard    https://cloud.laravel.com/acme/shop/production"));
    let logs = deploy(&["logs", "depl-0003"]).out;
    for line in ["Deployment depl-0003: Cancelled", "■ Build · Install Composer dependencies", "    Installing dependencies from lock file", "Deploy: did not run, as it was cancelled."] {
        assert!(logs.contains(line), "{line}\n{logs}");
    }

    // The records stay out of git.
    let porcelain = Command::new("git").args(["status", "--porcelain"]).current_dir(&dir).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&porcelain.stdout), "", "the records are left out of git");
}

/// A Go app on Laravel Cloud: Postgres, as Cloud gives a Laravel Go app and
/// as its kit builds it, and never a database its build has no driver for,
/// which is refused, with how to build one, before Cloud is asked anything.
#[cfg(unix)]
#[test]
fn deploy_gives_a_go_app_a_database_its_build_reaches() {
    if Command::new("node").arg("--version").output().is_err() {
        eprintln!("skipped: no node for the stand-in");
        return;
    }
    let dir = project("deploy-go");
    let fake = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/console/fake-cloud.js");
    let state = dir.join("cloud-state.json");
    let (fake, state) = (fake.to_str().unwrap().to_string(), state.to_str().unwrap().to_string());
    let ceiling = dir.parent().unwrap().to_str().unwrap().to_string();
    let vars = [("HIGHLEVEL_CLOUD", fake.as_str()), ("FAKE_CLOUD_STATE", state.as_str()), ("GIT_CEILING_DIRECTORIES", ceiling.as_str())];
    let deploy = |args: &[&str]| highlevel_with(&dir, &[&["deploy"][..], args].concat(), &vars);
    fs::write(dir.join("go.mod"), "module app\n\ngo 1.27\n\nrequire go.laravel.com v0.2.0\n").unwrap();
    fs::create_dir_all(dir.join("bootstrap")).unwrap();
    fs::write(dir.join("bootstrap/app.go"), "package bootstrap\n\nimport (\n\t\"go.laravel.com/db/postgres\"\n)\n").unwrap();
    fs::write(dir.join("bootstrap/highlevel.go"), "package bootstrap\n\nimport (\n\t\"go.laravel.com/db/sqlite\"\n)\n").unwrap();
    fs::write(dir.join(".gitignore"), "cloud-state.json\n").unwrap();
    git_in(&dir, &["init", "-q"]);
    git_in(&dir, &["add", "-A"]);
    git_in(&dir, &["commit", "-qm", "The shop, in Go"]);
    git_in(&dir, &["remote", "add", "origin", "git@github.com:acme/shop.git"]);
    git_in(&dir, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    git_in(&dir, &["branch", "-q", "--set-upstream-to=origin/main"]);

    // On SQLite here, it is given Postgres there; its build has no MySQL driver.
    let status = json(&deploy(&["status", "--json"]));
    assert!(status["local"]["blocked"].is_null(), "{status}");
    assert_eq!((status["local"]["lang"].as_str(), status["local"]["ship"]["database"].as_str()), (Some("go"), Some("postgres")), "{status}");
    let databases = status["local"]["ship"]["databases"].as_array().unwrap();
    let unusable = |key: &str| databases.iter().find(|d| d["key"] == key).unwrap()["unusable"].clone();
    assert!(unusable("postgres").is_null() && unusable("none").is_null(), "{status}");
    assert!(unusable("mysql").as_str().is_some_and(|why| why.starts_with("The app's Go build has no MySQL driver")), "{status}");

    // MySQL is refused before Cloud is asked: signed out as it is, the driver is what is said.
    let refused = deploy(&["ship", "--database", "mysql"]);
    assert_eq!(refused.code, 1, "{}{}", refused.out, refused.err);
    assert!(refused.err.contains("Register `mysql.Driver` among the drivers in `bootstrap/app.go`") && refused.err.contains("Or make it with Postgres instead."), "{}", refused.err);
    assert!(!refused.out.contains("$ cloud ship"), "{}", refused.out);

    // Signed in, it is made with Postgres, as the status said.
    fs::write(&state, r#"{ "signedIn": true, "apps": [], "deployments": [] }"#).unwrap();
    let shipped = deploy(&["ship", "--name", "Shop"]);
    assert_eq!(shipped.code, 0, "{}{}", shipped.out, shipped.err);
    assert!(shipped.out.contains("$ cloud ship --name Shop --region us-east-2 --database postgres --json --no-interaction"), "{}", shipped.out);
}

/// A folder holding a `php` that records how it was called. Servers stay up
/// until they are stopped; a job fails when its class is named `Broken`.
#[cfg(unix)]
fn fake_php(dir: &Path) -> (PathBuf, PathBuf) {
    use std::os::unix::fs::PermissionsExt;
    let bin = dir.join("fake-bin");
    let log = dir.join("php.log");
    fs::create_dir_all(&bin).unwrap();
    // The processes that run until stopped note their pid, which `exec` keeps.
    let script = format!(
        "#!/bin/sh\necho \"$*\" >> '{}'\ncase \"$2\" in\n  serve|queue:listen|schedule:work) echo $$ >> '{}'; echo \"$2 is up\"; exec sleep 60 ;;\nesac\ncase \"$*\" in *Broken*) echo 'RuntimeException: it broke' >&2; exit 1 ;; esac\nexit 0\n",
        log.display(),
        dir.join("php.pids").display()
    );
    fs::write(bin.join("php"), script).unwrap();
    fs::set_permissions(bin.join("php"), fs::Permissions::from_mode(0o755)).unwrap();
    (bin, log)
}

#[cfg(unix)]
fn with_path(bin: &Path) -> String {
    format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default())
}

#[cfg(unix)]
fn wait_for(what: &str, done: impl Fn() -> bool) {
    for _ in 0..200 {
        if done() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    panic!("timed out waiting for {what}");
}

#[cfg(unix)]
#[test]
fn a_job_is_run_once_by_hand() {
    let dir = project("schedule-run");
    write_bodies(&dir);
    let (bin, log) = fake_php(&dir);
    let run = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_highlevel"))
            .arg("-C")
            .arg(&dir)
            .args(args)
            .env("PATH", with_path(&bin))
            .output()
            .unwrap();
        (output.status.code().unwrap(), String::from_utf8_lossy(&output.stdout).to_string(), String::from_utf8_lossy(&output.stderr).to_string())
    };

    // The code that runs is the applied one.
    let (code, _, err) = run(&["schedule", "run", "PruneDrafts"]);
    assert_eq!(code, 1);
    assert!(err.contains("has not been generated yet"), "{err}");
    assert_eq!(highlevel(&dir, &["apply", "--no-app"]).code, 0);
    let (code, _, err) = run(&["schedule", "run", "PruneDrafts"]);
    assert_eq!(code, 1);
    assert!(err.contains("not a Laravel app"), "{err}");

    fs::write(dir.join("artisan"), "").unwrap();
    let (code, out, _) = run(&["schedule", "run", "PruneDrafts"]);
    assert_eq!(code, 0);
    assert!(out.contains("PruneDrafts ran in"), "{out}");
    let (code, out, _) = run(&["--json", "schedule", "run", "PruneDrafts", "--queue"]);
    assert_eq!(code, 0);
    let said: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(said["ran"], "queued");
    let calls = fs::read_to_string(&log).unwrap();
    assert!(calls.contains(r"\App\Domains\Sales\Jobs\PruneDrafts::dispatchSync()"), "{calls}");
    assert!(calls.contains(r"\App\Domains\Sales\Jobs\PruneDrafts::dispatch()"), "{calls}");

    // Only a job without parameters, and only one that exists.
    let (code, _, err) = run(&["schedule", "run", "SendReceipt"]);
    assert_eq!(code, 1);
    assert!(err.contains("takes parameters (order: Order)"), "{err}");
    let (code, _, err) = run(&["schedule", "run", "Nope"]);
    assert_eq!(code, 1);
    assert!(err.contains("Jobs that can be run: PruneDrafts"), "{err}");

    // A job that fails is a failed command.
    assert_eq!(highlevel(&dir, &["add", "job", "Broken", "--do", "log.info(\"x\")"]).code, 0);
    assert_eq!(highlevel(&dir, &["apply", "--no-app"]).code, 0);
    let (code, out, _) = run(&["--json", "schedule", "run", "Broken"]);
    assert_eq!(code, 1);
    let said: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(said["ok"], false);
    assert_eq!(said["output"], "RuntimeException: it broke");
}

#[cfg(unix)]
#[test]
fn dev_runs_the_app_and_applies_changes() {
    use std::process::Stdio;
    let dir = project("dev");
    write_bodies(&dir);
    let (bin, log) = fake_php(&dir);
    let calls = || fs::read_to_string(&log).unwrap_or_default();

    // Without a Laravel app there is nothing to run.
    let none = highlevel(&dir, &["dev", "--no-console"]);
    assert_eq!(none.code, 1);
    assert!(none.err.contains("There is no app here to run yet") && none.err.contains("`highlevel new`"), "{}", none.err);
    // With the console, it serves the console alone, and says why.
    {
        use std::io::BufRead;
        let mut alone = Command::new(env!("CARGO_BIN_EXE_highlevel"))
            .arg("-C")
            .arg(&dir)
            .args(["dev", "--console-port", "0"])
            .env("PATH", with_path(&bin))
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut said = String::new();
        let mut lines = std::io::BufReader::new(alone.stdout.take().unwrap()).lines();
        while let Some(Ok(line)) = lines.next() {
            said.push_str(&line);
            said.push('\n');
            if line.starts_with("Highlevel console: ") {
                break;
            }
        }
        let _ = alone.kill();
        let _ = alone.wait();
        assert!(said.contains("There is no app here to run yet") && said.contains("the console is served alone"), "{said}");
        let url = said.lines().find_map(|l| l.strip_prefix("Highlevel console: http://")).unwrap().trim_end_matches('/').to_string();
        assert!(url.starts_with("127.0.0.1:"), "{said}");
        assert!(!calls().contains("artisan serve"), "{}", calls());
    }

    fs::write(dir.join("artisan"), "").unwrap();
    let mut dev = Command::new(env!("CARGO_BIN_EXE_highlevel"))
        .arg("-C")
        .arg(&dir)
        .args(["dev", "--port", "8123", "--console-port", "8124"])
        .env("PATH", with_path(&bin))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();

    // It applies and migrates first, then starts the three processes.
    wait_for("the servers", || {
        let calls = calls();
        ["artisan serve --host 127.0.0.1 --port 8123", "artisan queue:listen", "artisan schedule:work"].iter().all(|c| calls.contains(c))
    });
    // (Before them, only questions of its version: which PHP to start.)
    let asked: Vec<String> = calls().lines().filter(|l| !l.contains("PHP_VERSION")).map(str::to_string).collect();
    assert_eq!(asked[..2], ["--version", "artisan migrate --force"], "{}", calls());
    assert!(dir.join("app/Domains/Sales/Models/Order.php").exists());

    // The console is served beside the app and knows where the app runs.
    wait_for("the console", || std::net::TcpStream::connect("127.0.0.1:8124").is_ok());
    let (_, page) = http("127.0.0.1:8124", "GET", "/", "", "");
    let (_, state) = http("127.0.0.1:8124", "GET", "/api/state", &token_in(&page), "");
    let state: serde_json::Value = serde_json::from_str(&state).unwrap();
    assert_eq!(state["app"], "http://127.0.0.1:8123");
    assert_eq!(state["laravel"], true);

    // A changed entry is applied and migrated without a restart.
    assert_eq!(highlevel(&dir, &["add", "model", "Coupon", "code:text:unique"]).code, 0);
    wait_for("the change to be applied", || dir.join("app/Models/Coupon.php").exists());
    wait_for("the second migration", || calls().matches("artisan migrate --force").count() == 2);
    // `dev` notes the entries as they are once the migration has run; a change
    // made before then is taken for one it has applied. On a busy machine that
    // takes a moment after the migration is called.
    std::thread::sleep(std::time::Duration::from_millis(500));

    // An invalid entry is reported; everything keeps running.
    let app = fs::read_to_string(dir.join("highlevel/models/Coupon.json")).unwrap();
    fs::write(dir.join("highlevel/models/Coupon.json"), app.replace("\"text\"", "\"words\"")).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(2000));
    assert!(dev.try_wait().unwrap().is_none(), "dev stopped on an invalid entry");
    assert_eq!(calls().matches("artisan migrate --force").count(), 2);

    // Stopping it stops what it started.
    assert!(Command::new("kill").args(["-TERM", &dev.id().to_string()]).status().unwrap().success());
    let output = dev.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(0));
    let said = String::from_utf8_lossy(&output.stdout);
    assert!(said.contains("web   | serve is up"), "{said}");
    assert!(said.contains("App      http://127.0.0.1:8123") && said.contains("Console  http://127.0.0.1:8124/"), "{said}");
    assert!(said.contains("models/Coupon.json changed"), "{said}");
    assert!(said.contains("unknown type `words`") || said.contains("words"), "{said}");
    assert!(said.contains("The app runs as it was last applied"), "{said}");
    let left: Vec<String> = started_by_fake_php(&dir).into_iter().filter(|pid| still_running(pid)).collect();
    assert!(left.is_empty(), "left running: {left:?}");
}

/// The pids of the processes the fake `php` ran until stopped.
#[cfg(unix)]
fn started_by_fake_php(dir: &Path) -> Vec<String> {
    fs::read_to_string(dir.join("php.pids")).unwrap_or_default().lines().map(String::from).collect()
}

/// Whether a process is still running: one that has ended and is not yet
/// reaped by whoever took it over is not.
#[cfg(unix)]
fn still_running(pid: &str) -> bool {
    match fs::read_to_string(format!("/proc/{pid}/stat")) {
        Ok(stat) => stat.rsplit_once(") ").is_some_and(|(_, rest)| !rest.starts_with('Z')),
        Err(_) if Path::new("/proc/self").exists() => false,
        Err(_) => Command::new("kill").args(["-0", pid]).stderr(std::process::Stdio::null()).status().is_ok_and(|s| s.success()),
    }
}

/// `dev` stops what it started however it ends: asked to by Ctrl-C or a
/// hang-up, when nobody reads what it prints any more, and on Linux when it
/// is killed outright. What it starts is in groups of its own, which the
/// terminal's signals do not reach: stopping them is always `dev`'s to do.
#[cfg(unix)]
#[test]
fn dev_leaves_nothing_running_however_it_ends() {
    use std::process::Stdio;
    let mut ways = vec!["HUP", "INT", "nobody reads it"];
    if cfg!(target_os = "linux") {
        ways.push("KILL");
    }
    for (n, way) in ways.into_iter().enumerate() {
        let dir = project(&format!("dev-stops-{n}"));
        write_bodies(&dir);
        let (bin, log) = fake_php(&dir);
        fs::write(dir.join("artisan"), "").unwrap();
        let port = (8140 + n).to_string();
        let mut dev = Command::new(env!("CARGO_BIN_EXE_highlevel"))
            .arg("-C")
            .arg(&dir)
            .args(["dev", "--port", &port, "--no-console"])
            .env("PATH", with_path(&bin))
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        wait_for("the servers", || started_by_fake_php(&dir).len() == 3);
        let started = started_by_fake_php(&dir);
        let signal = if way == "nobody reads it" {
            // Whoever read what `dev` prints has gone; then it has something to say.
            drop(dev.stdout.take());
            assert_eq!(highlevel(&dir, &["add", "field", "Order", "gift:boolean=false"]).code, 0);
            wait_for("the change to be migrated", || fs::read_to_string(&log).unwrap_or_default().matches("artisan migrate --force").count() == 2);
            std::thread::sleep(std::time::Duration::from_millis(300));
            assert!(dev.try_wait().unwrap().is_none(), "dev stopped when nobody read what it printed");
            "TERM"
        } else {
            way
        };
        assert!(Command::new("kill").args([&format!("-{signal}"), &dev.id().to_string()]).status().unwrap().success());
        let mut ended = None;
        for _ in 0..200 {
            ended = dev.try_wait().unwrap();
            if ended.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let Some(status) = ended else {
            let _ = dev.kill();
            panic!("{way}: dev did not stop");
        };
        if way != "KILL" {
            assert_eq!(status.code(), Some(0), "{way}: {status}");
        }
        wait_for(&format!("what dev started to stop after {way}"), || started.iter().all(|pid| !still_running(pid)));
    }
}

/// One request to the console, as a browser would make it.
#[cfg(unix)]
fn http(addr: &str, method: &str, path: &str, token: &str, body: &str) -> (u16, String) {
    use std::io::{Read, Write};
    let mut stream = std::net::TcpStream::connect(addr).unwrap();
    write!(stream, "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nX-Highlevel-Token: {token}\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    let status = answer.get(9..12).and_then(|s| s.parse().ok()).unwrap_or(0);
    (status, answer.split_once("\r\n\r\n").map(|(_, b)| b.to_string()).unwrap_or_default())
}

/// The token the console's page carries for its own calls.
#[cfg(unix)]
fn token_in(page: &str) -> String {
    let at = page.find("highlevel-token\" content=\"").expect("the page carries a token") + "highlevel-token\" content=\"".len();
    page[at..].split('"').next().unwrap().to_string()
}

#[test]
fn entries_are_written_only_when_the_app_stays_valid() {
    let dir = project("write");
    let order = "highlevel/domains/sales/models/Order.json";
    let before = fs::read_to_string(dir.join(order)).unwrap();

    // One file, given on the command line.
    let wider = before.replace("\"shipped\"]", "\"shipped\", \"returned\"]");
    let run = highlevel(&dir, &["--json", "write", order, "--content", &wider]);
    assert_eq!(run.code, 0, "{}", run.err);
    assert_eq!(json(&run)["files"][0], order);
    assert!(fs::read_to_string(dir.join(order)).unwrap().contains("returned"));

    // Content the app is not valid with is refused, and the file stays.
    let run = highlevel(&dir, &["--json", "write", order, "--content", &wider.replace("\"Customer\"", "\"Nobody\"")]);
    assert_eq!(run.code, 1);
    assert!(run.out.contains("unknown model `Nobody`") && json(&run)["ok"] == false, "{}", run.out);
    assert!(fs::read_to_string(dir.join(order)).unwrap().contains("\"Customer\""));

    // Only entry files, and only entries.
    for (file, content) in [("highlevel/state/app.json", "{\"kind\": \"model\"}"), ("highlevel/native/x.json", "{}"), ("composer.json", "{}"), ("highlevel/../x.json", "{}"), ("highlevel/models/X.json", "[]"), ("highlevel/models/X.json", "7")] {
        let run = highlevel(&dir, &["write", file, "--content", content]);
        assert_ne!(run.code, 0, "{file} {content}");
    }
    assert!(!dir.join("highlevel/models/X.json").exists());

    // Deleting is checked the same way: a model something relates to cannot just go.
    let run = highlevel(&dir, &["write", "highlevel/domains/sales/models/Customer.json", "--delete"]);
    assert_eq!(run.code, 1);
    assert!(dir.join("highlevel/domains/sales/models/Customer.json").exists());
    let run = highlevel(&dir, &["write", "highlevel/domains/sales/commands/RunPruneDrafts.json", "--delete"]);
    assert_eq!(run.code, 0, "{}", run.err);
    assert!(!dir.join("highlevel/domains/sales/commands/RunPruneDrafts.json").exists());
}

/// A stand-in for Claude Code that is signed in and answers in its format.
#[cfg(unix)]
fn fake_claude(dir: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join("fake-claude");
    let script = r#"#!/bin/sh
case "$1" in
  --version) echo "0.0.0 (stand-in)";;
  auth) echo '{"loggedIn":true,"authMethod":"claude.ai","apiProvider":"firstParty"}';;
  *) prompt=$(cat)
     echo "$@" > "$0.args"
     resumed=no
     for a in "$@"; do [ "$a" = "--resume" ] && resumed=yes; done
     echo '{"type":"system","subtype":"init","session_id":"s1","model":"m","tools":["mcp__highlevel__check"],"mcp_servers":[{"name":"highlevel","status":"connected"}]}'
     if [ "$prompt" = "wait" ]; then sleep 60; fi
     echo "{\"type\":\"assistant\",\"message\":{\"content\":[{\"type\":\"text\",\"text\":\"heard: $prompt, resumed: $resumed\"}]}}"
     echo '{"type":"result","subtype":"success","is_error":false,"result":"ok","session_id":"s1","num_turns":1,"duration_ms":5}'
  ;;
esac
"#;
    fs::write(&path, script).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[cfg(unix)]
#[test]
fn the_console_serves_the_same_operations() {
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("console");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let claude = fake_claude(&dir);
    let mut console = Command::new(env!("CARGO_BIN_EXE_highlevel"))
        .arg("-C")
        .arg(&dir)
        .args(["console", "--port", "0"])
        .env("HIGHLEVEL_CLAUDE", &claude)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut first = String::new();
    BufReader::new(console.stdout.take().unwrap()).read_line(&mut first).unwrap();
    let addr = first.trim().trim_start_matches("Highlevel console: http://").trim_end_matches('/').to_string();
    let get = |path: &str, token: &str| http(&addr, "GET", path, token, "");
    let value = |body: &str| serde_json::from_str::<serde_json::Value>(body).unwrap_or_else(|e| panic!("not JSON ({e}): {body}"));

    // The page carries a token; nothing else reaches the API.
    let (status, page) = get("/", "");
    assert_eq!(status, 200);
    let token = token_in(&page);
    assert_eq!(get("/api/state", "").0, 403);
    assert_eq!(get("/api/state", "guess").0, 403);
    for script in ["/console.js", "/editors.js", "/logic.js", "/canvas.js", "/entry.js", "/play.js", "/compose.js", "/library.js", "/wizard.js", "/console.css"] {
        assert_eq!(get(script, "").0, 200, "{script}");
    }
    let post = |path: &str, body: &str| value(&http(&addr, "POST", path, &token, body).1);

    // An empty folder: the wizard's first step starts the project.
    assert_eq!(value(&get("/api/state", &token).1)["project"], false);
    assert_eq!(post("/api/tool/check", "{}")["ok"], false);
    assert_eq!(post("/api/tool/init", r#"{"name": "desk"}"#)["ok"], true);
    let state = value(&get("/api/state", &token).1);
    assert_eq!(state["project"], true);
    assert!(state["files"]["highlevel/app.json"].as_str().unwrap().contains("\"desk\""));
    assert_eq!(state["check"]["ok"], true);

    // Entries that name each other arrive in one checked write.
    let models = r#"{
        "highlevel/models/Desk.json": {"kind": "model", "name": "Desk", "fields": [{"name": "label", "type": "text"}, {"name": "bookings", "type": "has_many", "model": "Booking"}]},
        "highlevel/models/Booking.json": {"kind": "model", "name": "Booking", "fields": [{"name": "day", "type": "date"}, {"name": "desk", "type": "belongs_to", "model": "Desk"}]}
    }"#;
    assert_eq!(post("/api/write", models)["ok"], true);
    let refused = post("/api/write", r#"{"highlevel/models/Desk.json": null}"#);
    assert_eq!(refused["ok"], false);
    assert!(refused["data"]["diagnostics"][0]["message"].as_str().unwrap().contains("Desk"), "{refused}");
    assert!(dir.join("highlevel/models/Desk.json").exists());

    // The tools are the agent's tools, with the same refusals.
    assert_eq!(post("/api/tool/add_policy", r#"{"model": "Desk", "rules": ["list,show=public"]}"#)["ok"], true);
    let added = post("/api/tool/add_resource", r#"{"model": "Desk", "only": ["list", "show"]}"#);
    assert_eq!(added["ok"], true, "{added}");
    assert_eq!(post("/api/tool/add_field", r#"{"model": "Nope", "field": "x:text"}"#)["ok"], false);
    assert_eq!(post("/api/tool/nothing", "{}")["ok"], false);
    let rev = value(&get("/api/rev", &token).1)["rev"].as_str().unwrap().to_string();
    // The play button: a dry run of an entry point, which changes nothing.
    let played = post("/api/tool/try", r#"{"entry": "GET /api/v1/desks", "as": "guest"}"#);
    assert_eq!(played["ok"], true, "{played}");
    assert_eq!(played["data"]["outcome"]["status"], 200);
    assert_eq!(played["data"]["outcome"]["body"]["data"].as_array().unwrap().len(), 3);
    assert_eq!(played["data"]["trace"][0]["at"], "auth");
    let unplayable = post("/api/tool/try", r#"{"entry": "GET /api/v1/desks/{id}", "records": {"Chair": []}}"#);
    assert_eq!(unplayable["ok"], false);
    assert!(unplayable["data"]["error"].as_str().unwrap().contains("not a model"), "{unplayable}");
    assert_eq!(value(&get("/api/rev", &token).1)["rev"], rev.as_str());
    assert_eq!(post("/api/tool/apply", r#"{"no_app": true}"#)["ok"], true);
    assert!(dir.join("app/Models/Desk.php").exists());
    assert_ne!(value(&get("/api/rev", &token).1)["rev"], rev.as_str());
    let state = value(&get("/api/state", &token).1);
    assert_eq!(state["routes"]["routes"].as_array().unwrap().iter().filter(|r| r["model"] == "Desk").count(), 2);
    assert_eq!(state["status"]["pending"]["summary"]["create"], 0);

    // The agent is the installed Claude Code, given Highlevel's MCP server.
    let agent = value(&get("/api/agent", &token).1);
    assert_eq!(agent["claude"]["signed_in"], true);
    assert_eq!(agent["claude"]["method"], "with a Claude subscription");
    assert_eq!(post("/api/agent/send", r#"{"prompt": ""}"#)["ok"], false);
    assert_eq!(post("/api/agent/send", r#"{"prompt": "hello"}"#)["ok"], true);
    let events = |after: usize| value(&get(&format!("/api/agent/events?after={after}"), &token).1);
    wait_for("the agent's answer", || events(0)["events"].as_array().unwrap().iter().any(|e| e["kind"] == "done"));
    let first = events(0);
    let kinds: Vec<&str> = first["events"].as_array().unwrap().iter().map(|e| e["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["user", "start", "text", "done"]);
    assert_eq!(first["events"][2]["text"], "heard: hello, resumed: no");
    let args = fs::read_to_string(dir.join("fake-claude.args")).unwrap();
    for part in ["-p --output-format stream-json --verbose", "--strict-mcp-config --mcp-config {\"mcpServers\":{\"highlevel\":", "--tools Read,Glob,Grep,Edit,Write", "--permission-mode dontAsk", "--allowedTools mcp__highlevel Edit(highlevel/native/**)"] {
        assert!(args.contains(part), "{part} not in {args}");
    }

    // The next request carries the conversation on; a new conversation does not.
    assert_eq!(post("/api/agent/send", r#"{"prompt": "again"}"#)["ok"], true);
    wait_for("the second answer", || events(4)["events"].as_array().unwrap().iter().any(|e| e["kind"] == "done"));
    assert_eq!(events(4)["events"][2]["text"], "heard: again, resumed: yes");
    assert_eq!(post("/api/agent/reset", "{}")["ok"], true);
    assert_eq!(events(0)["next"], 0);

    // An agent at work can be stopped, and only one works at a time.
    assert_eq!(post("/api/agent/send", r#"{"prompt": "wait"}"#)["ok"], true);
    wait_for("the agent to start", || events(0)["events"].as_array().unwrap().len() >= 2);
    assert_eq!(post("/api/agent/send", r#"{"prompt": "more"}"#)["ok"], false);
    assert_eq!(post("/api/agent/stop", "{}")["ok"], true);
    wait_for("the agent to stop", || events(0)["running"] == false);
    let stopped = events(0);
    let last = stopped["events"].as_array().unwrap().last().unwrap();
    assert_eq!(last["ok"], false);
    assert_eq!(last["text"], "The agent was stopped.");

    assert!(Command::new("kill").args(["-TERM", &console.id().to_string()]).status().unwrap().success());
    let _ = console.wait();
}

/// A stand-in for Grok Build: an ACP agent that answers with a message, uses
/// one of Highlevel's tools, asks to run a command and to edit a native
/// function, asks for a file through the console, and stays until it is ended.
#[cfg(unix)]
fn fake_grok(dir: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join("fake-grok");
    let script = r#"#!/usr/bin/env python3
import json, os, sys, time
log = open(sys.argv[0] + ".log", "a")
def note(*what): log.write(json.dumps(what) + "\n"); log.flush()
if sys.argv[1:] == ["--version"]:
    print("grok 9.9.9"); sys.exit(0)
note("args", sys.argv[1:], {k: v for k, v in os.environ.items() if k.startswith("GROK_")})
def send(message): sys.stdout.write(json.dumps(message) + "\n"); sys.stdout.flush()
def update(u): send({"jsonrpc": "2.0", "method": "session/update", "params": {"sessionId": "g1", "update": u}})
def ask(id, method, params):
    send({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
    while True:
        answer = json.loads(sys.stdin.readline())
        if answer.get("id") == id: return answer
cwd = None
while True:
    line = sys.stdin.readline()
    if not line:
        time.sleep(30); sys.exit(0)
    m = json.loads(line); method = m.get("method"); id = m.get("id"); params = m.get("params") or {}
    if method == "initialize":
        send({"jsonrpc": "2.0", "id": id, "result": {"protocolVersion": 1, "agentCapabilities": {"loadSession": True}, "authMethods": [{"id": "cached_token"}, {"id": "xai.api_key"}]}})
    elif method == "authenticate":
        note("authenticate", params.get("methodId"))
        send({"jsonrpc": "2.0", "id": id, "result": {}})
    elif method in ("session/new", "session/resume"):
        note(method, params)
        cwd = params["cwd"]
        if method == "session/resume" and params.get("sessionId") != "g1":
            send({"jsonrpc": "2.0", "id": id, "error": {"code": -32002, "message": "no such session"}})
        else:
            send({"jsonrpc": "2.0", "id": id, "result": {"sessionId": "g1"} if method == "session/new" else {}})
    elif method == "session/prompt":
        text = params["prompt"][0]["text"]
        if text == "wait": time.sleep(60)
        update({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "heard: "}})
        update({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": text}})
        if text == "hello":
            update({"sessionUpdate": "tool_call", "toolCallId": "c1", "title": "highlevel__check", "kind": "other", "status": "pending", "rawInput": {}})
            update({"sessionUpdate": "tool_call_update", "toolCallId": "c1", "status": "completed", "content": [{"type": "content", "content": {"type": "text", "text": "fine"}}]})
            options = [{"optionId": "a1", "name": "Allow", "kind": "allow_once"}, {"optionId": "r1", "name": "Reject", "kind": "reject_once"}]
            run = {"toolCallId": "c2", "title": "Run ls", "kind": "execute", "status": "pending", "rawInput": {"command": "ls"}}
            update(dict(run, sessionUpdate="tool_call"))
            note("run", ask(100, "session/request_permission", {"sessionId": "g1", "toolCall": run, "options": options})["result"])
            update({"sessionUpdate": "tool_call_update", "toolCallId": "c2", "status": "failed"})
            native = cwd + "/highlevel/native/Discount.php"
            edit = {"toolCallId": "c3", "title": "Edit Discount.php", "kind": "edit", "status": "pending", "locations": [{"path": native}], "rawInput": {"file_path": native}}
            update(dict(edit, sessionUpdate="tool_call"))
            note("edit", ask(101, "session/request_permission", {"sessionId": "g1", "toolCall": edit, "options": options})["result"])
            update({"sessionUpdate": "tool_call_update", "toolCallId": "c3", "status": "completed", "content": [{"type": "diff", "path": native, "oldText": "", "newText": "x"}]})
            note("read", ask(102, "fs/read_text_file", {"sessionId": "g1", "path": "/etc/hostname"}).get("error"))
            update({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": " Done."}})
        send({"jsonrpc": "2.0", "id": id, "result": {"stopReason": "end_turn"}})
        # Its last words, after the end of the turn.
        update({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": " Bye."}})
"#;
    fs::write(&path, script).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[cfg(unix)]
#[test]
fn the_console_runs_grok_build_over_acp() {
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("console-grok");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("grok-home")).unwrap();
    fs::write(dir.join("grok-home/auth.json"), "{}").unwrap();
    assert_eq!(highlevel(&dir, &["init", "--name", "desk"]).code, 0);
    let grok = fake_grok(&dir);
    let mut console = Command::new(env!("CARGO_BIN_EXE_highlevel"))
        .arg("-C")
        .arg(&dir)
        .args(["console", "--port", "0"])
        .env("HIGHLEVEL_GROK", &grok)
        .env("GROK_HOME", dir.join("grok-home"))
        .env_remove("XAI_API_KEY")
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut first = String::new();
    BufReader::new(console.stdout.take().unwrap()).read_line(&mut first).unwrap();
    let addr = first.trim().trim_start_matches("Highlevel console: http://").trim_end_matches('/').to_string();
    let value = |body: &str| serde_json::from_str::<serde_json::Value>(body).unwrap_or_else(|e| panic!("not JSON ({e}): {body}"));
    let token = token_in(&http(&addr, "GET", "/", "", "").1);
    let get = |path: &str| value(&http(&addr, "GET", path, &token, "").1);
    let post = |path: &str, body: &str| value(&http(&addr, "POST", path, &token, body).1);
    let events = |after: usize| get(&format!("/api/agent/events?after={after}"));
    let log = || fs::read_to_string(dir.join("fake-grok.log")).unwrap_or_default();

    // Installed, and signed in with what `grok login` kept; its sign-in is in a terminal.
    let agent = get("/api/agent");
    let agent = &agent["agents"]["grok"];
    assert_eq!(agent["installed"], true, "{agent}");
    assert_eq!(agent["version"], "grok 9.9.9");
    assert_eq!(agent["signed_in"], true);
    assert_eq!(agent["method"], "with its own sign-in");
    let login = post("/api/agent/login", r#"{"harness": "grok"}"#);
    assert_eq!(login["ok"], false);
    assert!(login["text"].as_str().unwrap_or_default().contains("grok login"), "{login}");
    assert!(post("/api/agent/send", r#"{"prompt": "hi", "harness": "cursor"}"#)["text"].as_str().unwrap_or_default().contains("Grok Build"));

    // A turn: what it writes, Highlevel's tool, a command refused, a native function's edit allowed.
    assert_eq!(post("/api/agent/send", r#"{"prompt": "hello", "harness": "grok"}"#)["ok"], true);
    wait_for("Grok's answer", || events(0)["events"].as_array().unwrap().iter().any(|e| e["kind"] == "done"));
    wait_for("the run to end", || events(0)["running"] == false);
    let said = events(0);
    let said = said["events"].as_array().unwrap();
    let kinds: Vec<&str> = said.iter().map(|e| e["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["user", "text", "tool", "result", "tool", "result", "tool", "result", "text", "done"], "{said:?}");
    assert_eq!(said[1]["text"], "heard: hello");
    assert_eq!((said[2]["name"].as_str(), said[2]["ours"].as_bool()), (Some("check"), Some(true)));
    assert_eq!(said[3]["text"], "fine");
    assert_eq!((said[4]["name"].as_str(), said[4]["ours"].as_bool()), (Some("Bash"), Some(false)));
    assert_eq!(said[5]["ok"], false);
    assert!(said[5]["text"].as_str().unwrap().contains("runs no commands"), "{}", said[5]);
    assert_eq!(said[6]["name"], "Edit");
    assert!(said[7]["text"].as_str().unwrap().starts_with("Edited "), "{}", said[7]);
    assert_eq!(said[8]["text"], " Done. Bye.");
    assert_eq!(said[9]["ok"], true);
    assert_eq!(said[9]["turns"], 3);
    let log = log();
    assert!(log.contains(r#"["args", ["agent", "--no-leader", "stdio"]"#), "{log}");
    for setting in [r#""GROK_WEB_FETCH": "0""#, r#""GROK_SUBAGENTS": "0""#, r#""GROK_CLAUDE_MCPS_ENABLED": "0""#, r#""GROK_DISABLE_AUTOUPDATER": "1""#] {
        assert!(log.contains(setting), "{setting} not in {log}");
    }
    assert!(log.contains(r#"["authenticate", "cached_token"]"#), "{log}");
    let opened: serde_json::Value = log.lines().find(|l| l.starts_with(r#"["session/new""#)).map(|l| value(l)[1].clone()).unwrap();
    assert_eq!(opened["mcpServers"][0]["name"], "highlevel");
    assert_eq!(opened["mcpServers"][0]["args"].as_array().unwrap()[2..], [serde_json::json!("mcp"), serde_json::json!("--no-deploy")]);
    assert_eq!((opened["_meta"]["yoloMode"].as_bool(), opened["_meta"]["autoMode"].as_bool()), (Some(false), Some(false)));
    assert!(opened["_meta"]["rules"].as_str().unwrap().contains("Highlevel"));
    assert!(log.contains(r#"["run", {"outcome": {"outcome": "selected", "optionId": "r1"}}]"#), "{log}");
    assert!(log.contains(r#"["edit", {"outcome": {"outcome": "selected", "optionId": "a1"}}]"#), "{log}");
    assert!(log.contains(r#"["read", {"code": -32601"#), "{log}");

    // The next request takes the session up again, with no new rules.
    assert_eq!(post("/api/agent/send", r#"{"prompt": "again", "harness": "grok"}"#)["ok"], true);
    wait_for("the second answer", || events(10)["events"].as_array().unwrap().iter().any(|e| e["kind"] == "done"));
    assert_eq!(events(10)["events"][1]["text"], "heard: again Bye.");
    let resumed: serde_json::Value = fs::read_to_string(dir.join("fake-grok.log")).unwrap().lines().find(|l| l.starts_with(r#"["session/resume""#)).map(|l| value(l)[1].clone()).unwrap();
    assert_eq!(resumed["sessionId"], "g1");
    assert!(resumed["_meta"].get("rules").is_none());

    // A turn at work is stopped as any other agent's.
    wait_for("the run to end", || events(0)["running"] == false);
    assert_eq!(post("/api/agent/reset", "{}")["ok"], true);
    assert_eq!(post("/api/agent/send", r#"{"prompt": "wait", "harness": "grok"}"#)["ok"], true);
    wait_for("Grok to start", || fs::read_to_string(dir.join("fake-grok.log")).unwrap_or_default().matches("session/new").count() == 2);
    assert_eq!(post("/api/agent/stop", "{}")["ok"], true);
    wait_for("Grok to stop", || events(0)["running"] == false);
    let stopped = events(0);
    assert_eq!(stopped["events"].as_array().unwrap().last().unwrap()["text"], "The agent was stopped.");

    assert!(Command::new("kill").args(["-TERM", &console.id().to_string()]).status().unwrap().success());
    let _ = console.wait();
}

#[test]
fn agents_use_the_operations_over_mcp() {
    use std::io::Write;
    use std::process::Stdio;
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("mcp");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    assert_eq!(highlevel(&dir, &["init", "--name", "demo"]).code, 0);

    let mut server = Command::new(env!("CARGO_BIN_EXE_highlevel"))
        .arg("-C")
        .arg(&dir)
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let call = |id: u32, name: &str, arguments: serde_json::Value| {
        serde_json::json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": name, "arguments": arguments } }).to_string()
    };
    let messages = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}"#.to_string(),
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#.to_string(),
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#.to_string(),
        call(3, "add_model", serde_json::json!({ "name": "Order", "fields": ["number:text:unique", "total:money", "note:text?"] })),
        call(4, "add_policy", serde_json::json!({ "model": "Order", "rules": ["list,show=public", "create,update,delete=public"] })),
        call(5, "add_api", serde_json::json!({ "version": "v1", "auth": "none" })),
        call(6, "add_resource", serde_json::json!({ "model": "Order", "filter": ["number"], "sort": ["total"] })),
        call(7, "add_field", serde_json::json!({ "model": "Order", "field": "oops" })),
        call(8, "apply", serde_json::json!({ "no_app": true })),
        call(9, "routes", serde_json::json!({})),
        call(10, "rename", serde_json::json!({ "what": "field", "names": ["Order", "note", "remark"] })),
        call(11, "remove", serde_json::json!({ "what": "resource", "names": ["Order"], "api": "v1" })),
        call(12, "apply", serde_json::json!({})),
        call(13, "apply", serde_json::json!({ "allow_breaking": true })),
        call(14, "add_job", serde_json::json!({ "name": "Tidy", "steps": ["log.info(\"tidying\")"], "sync": true, "timeout": 30 })),
        call(15, "add_hook", serde_json::json!({ "model": "Order", "on": "created", "job": "Tidy" })),
        call(16, "add_job", serde_json::json!({ "name": "Greet", "params": ["order:Order"], "steps": ["log.info(order.number)"], "timeout": 30 })),
        call(17, "add_hook", serde_json::json!({ "model": "Order", "on": "created", "job": "Greet", "sync": true })),
        call(18, "add_schedule", serde_json::json!({ "cadence": "daily at 02:00", "job": "Tidy", "timezone": "Europe/London" })),
        call(19, "schedule_list", serde_json::json!({})),
        call(20, "check", serde_json::json!({})),
        call(21, "try", serde_json::json!({ "entry": "event OrderCreated 5", "records": { "Order": [{ "id": 5, "number": "B-1", "total": 12.5 }] }, "now": "2026-03-14 09:30" })),
        call(22, "try", serde_json::json!({ "entry": "event OrderCreated 6" })),
        call(23, "try", serde_json::json!({ "entry": "job Tidy" })),
        call(24, "try", serde_json::json!({ "entry": "GET /api/v1/nothing" })),
        call(25, "try", serde_json::json!({ "entry": "job Tidy", "records": "@/etc/hostname" })),
        call(26, "add_action", serde_json::json!({ "name": "Discount", "params": ["order:Order", "percent:integer"], "returns": "decimal", "steps": [
            { "fail": "A discount is at most 50.", "when": { "call": "is.greater", "args": ["$percent", 50] } },
            "part = num.multiply(order.total, percent)",
            "off = num.divide(part, 100)",
            { "return": "$off" },
        ] })),
        call(27, "add_test", serde_json::json!({ "action": "Discount", "name": "ten percent of 200", "given": { "order": 5, "percent": 10 }, "records": { "Order": [{ "id": 5, "total": 200 }] }, "returns": "20" })),
        call(28, "add_test", serde_json::json!({ "action": "Discount", "name": "over fifty is refused", "given": { "order": 5, "percent": 60 }, "records": { "Order": [{ "id": 5, "total": 200 }] }, "fails": "A discount is at most 50.", "status": 422, "tells": ["none"] })),
        call(29, "fn_test", serde_json::json!({})),
        call(30, "add_test", serde_json::json!({ "action": "Discount", "name": "wrong", "given": { "order": 5, "percent": 10 }, "records": { "Order": [{ "id": 5, "total": 200 }] }, "returns": "25" })),
        call(31, "fn_test", serde_json::json!({ "name": "Discount" })),
        call(32, "remove", serde_json::json!({ "what": "test", "names": ["Discount", "wrong"] })),
        call(33, "fn_call", serde_json::json!({ "name": "num.round", "args": ["2.456", "1"] })),
        call(34, "fn_call", serde_json::json!({ "name": "Discount", "data": { "order": 5, "percent": 10 }, "records": { "Order": [{ "id": 5, "total": 80 }] } })),
        call(35, "add_test", serde_json::json!({ "action": "Discount", "name": "bad", "given": { "amount": 1 } })),
        call(36, "fn_test", serde_json::json!({})),
    ];
    {
        let mut stdin = server.stdin.take().unwrap();
        for message in &messages {
            writeln!(stdin, "{message}").unwrap();
        }
    }
    let output = server.wait_with_output().unwrap();
    assert!(output.status.success());
    let replies: Vec<serde_json::Value> =
        String::from_utf8_lossy(&output.stdout).lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    // One reply for each request, none for the notification.
    assert_eq!(replies.len(), messages.len() - 1);
    let reply = |id: u64| replies.iter().find(|r| r["id"] == id).unwrap_or_else(|| panic!("no reply {id}"));
    let result = |id: u64| &reply(id)["result"];

    assert_eq!(result(1)["serverInfo"]["name"], "highlevel");
    let tools = result(2)["tools"].as_array().unwrap();
    assert!(tools.iter().any(|t| t["name"] == "apply" && t["inputSchema"]["properties"]["allow_destructive"]["type"] == "boolean"));
    assert!(tools.iter().any(|t| t["name"] == "check" && t["annotations"]["readOnlyHint"] == true));

    for id in [3, 4, 5, 6] {
        assert_eq!(result(id)["isError"], false, "{}", result(id));
    }
    // A refusal comes back as the tool's answer, with what the CLI said.
    assert_eq!(result(7)["isError"], true);
    assert!(result(7)["structuredContent"]["error"].as_str().unwrap().contains("is not a field"));
    assert_eq!(result(8)["structuredContent"]["applied"], true);
    assert_eq!(result(9)["structuredContent"]["routes"].as_array().unwrap().len(), 5);
    let controller = "app/Http/Controllers/Api/V1/OrderController.php";
    let written = |id: u64, action: &str| {
        result(id)["structuredContent"]["files"].as_array().unwrap().iter().any(|f| f["path"] == controller && f["action"] == action)
    };
    assert!(written(8, "create"), "{}", result(8));

    assert_eq!(result(10)["isError"], false, "{}", result(10));
    assert_eq!(result(11)["isError"], false, "{}", result(11));
    // The same consent as on the command line.
    assert_eq!(result(12)["isError"], true);
    assert_eq!(result(12)["structuredContent"]["error"], "breaking API changes");
    assert_eq!(result(13)["structuredContent"]["applied"], true);
    assert!(written(13, "delete"), "{}", result(13));
    assert!(!dir.join(controller).exists());

    // A hook takes a job that takes the record; the refusal says so, and the right job is accepted.
    assert_eq!(result(14)["isError"], false, "{}", result(14));
    assert_eq!(result(15)["isError"], true, "{}", result(15));
    assert_eq!(result(16)["isError"], false, "{}", result(16));
    assert_eq!(result(17)["isError"], false, "{}", result(17));
    assert_eq!(result(18)["isError"], false, "{}", result(18));
    assert_eq!(result(19)["structuredContent"]["schedules"][0]["timezone"], "Europe/London");
    assert_eq!(result(20)["structuredContent"]["ok"], true, "{}", result(20));

    // A dry run: the endpoint answers, its hooks are played, and nothing is stored.
    assert!(tools.iter().any(|t| t["name"] == "try" && t["annotations"]["readOnlyHint"] == true && t["inputSchema"]["properties"]["data"]["type"] == "object"));
    let tried = &result(21)["structuredContent"];
    assert_eq!(result(21)["isError"], false, "{}", result(21));
    assert_eq!(tried["outcome"]["kind"], "done", "{tried}");
    assert_eq!(tried["scenario"]["now"], "2026-03-14 09:30:00");
    let at = |key: &str| tried["trace"].as_array().unwrap().iter().filter(|e| e["at"] == key).map(|e| e["state"].as_str().unwrap().to_string()).collect::<Vec<_>>().join(",");
    assert_eq!(at("trigger"), "done");
    assert_eq!(at("Greet"), "entered,done", "{tried}");
    assert_eq!(at("Greet:1"), "done");
    assert_eq!(tried["effects"]["logs"][0]["message"], "B-1");
    assert_eq!(result(22)["isError"], true);
    assert!(result(22)["structuredContent"]["error"].as_str().unwrap().contains("no Order has the id 6"), "{}", result(22));
    assert_eq!(result(23)["structuredContent"]["outcome"]["kind"], "done");
    // What cannot be played is a refusal, and a tool reads no file.
    assert_eq!(result(24)["isError"], true);
    assert!(result(24)["structuredContent"]["error"].as_str().unwrap().contains("no endpoint answers"), "{}", result(24));
    assert_eq!(result(25)["isError"], true, "{}", result(25));

    // A function of the app's own, with tests an agent writes and plays.
    assert!(tools.iter().any(|t| t["name"] == "fn_test" && t["annotations"]["readOnlyHint"] == true));
    assert!(tools.iter().any(|t| t["name"] == "add_test" && t["inputSchema"]["properties"]["given"]["type"] == "object"));
    for id in [26, 27, 28] {
        assert_eq!(result(id)["isError"], false, "{}", result(id));
    }
    let action: serde_json::Value = serde_json::from_str(&fs::read_to_string(dir.join("highlevel/actions/Discount.json")).unwrap()).unwrap();
    assert_eq!(action["tests"][0], serde_json::json!({ "name": "ten percent of 200", "given": { "order": 5, "percent": 10 }, "records": { "Order": [{ "id": 5, "total": 200 }] }, "expect": { "returns": 20 } }));
    assert_eq!(action["tests"][1]["expect"], serde_json::json!({ "fails": "A discount is at most 50.", "status": 422, "tells": [] }));
    let played = &result(29)["structuredContent"];
    assert_eq!(result(29)["isError"], false, "{}", result(29));
    assert_eq!((played["passed"].as_u64(), played["failed"].as_u64()), (Some(2), Some(0)), "{played}");
    // A test that does not hold fails the run, and says what happened in its place.
    let failed = &result(31)["structuredContent"];
    assert_eq!(result(31)["isError"], true);
    assert_eq!(failed["failed"], 1, "{failed}");
    assert_eq!(failed["functions"][0]["tests"][2]["problems"][0], "it gave back 20, where 25 was expected");
    assert_eq!(result(32)["isError"], false, "{}", result(32));
    assert_eq!(result(36)["structuredContent"]["passed"], 2);
    // Any function is called with arguments, in order or by name.
    assert_eq!(result(33)["structuredContent"]["outcome"]["value"], 2.5, "{}", result(33));
    assert_eq!(result(33)["structuredContent"]["entry"]["of"], "standard");
    assert_eq!(result(34)["structuredContent"]["outcome"]["value"], 8, "{}", result(34));
    assert_eq!(result(35)["isError"], true);
    assert!(result(35)["content"][0]["text"].as_str().unwrap().contains("unknown parameter `amount`"), "{}", result(35));
}

/// Talk to `highlevel mcp` in a folder: one reply for each request, by id.
fn over_mcp(dir: &Path, protocol: &str, requests: &[(&str, serde_json::Value)]) -> Vec<serde_json::Value> {
    use std::io::Write;
    use std::process::Stdio;
    let mut server = Command::new(env!("CARGO_BIN_EXE_highlevel")).arg("-C").arg(dir).arg("mcp").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    {
        let mut stdin = server.stdin.take().unwrap();
        let hello = serde_json::json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": { "protocolVersion": protocol, "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } });
        writeln!(stdin, "{hello}").unwrap();
        for (id, (method, params)) in requests.iter().enumerate() {
            // A tool is called by its name; anything else is a method.
            let message = if method.contains('/') {
                serde_json::json!({ "jsonrpc": "2.0", "id": id + 1, "method": method, "params": params })
            } else {
                serde_json::json!({ "jsonrpc": "2.0", "id": id + 1, "method": "tools/call", "params": { "name": method, "arguments": params } })
            };
            writeln!(stdin, "{message}").unwrap();
        }
    }
    let output = server.wait_with_output().unwrap();
    assert!(output.status.success());
    let mut replies: Vec<serde_json::Value> = String::from_utf8_lossy(&output.stdout).lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    replies.sort_by_key(|r| r["id"].as_u64());
    assert_eq!(replies.len(), requests.len() + 1);
    replies.into_iter().map(|r| r["result"].clone()).collect()
}

#[test]
fn an_agent_starts_from_an_empty_folder() {
    use serde_json::json;
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("mcp-empty");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let r = over_mcp(
        &dir,
        "2025-06-18",
        &[
            ("status", json!({})),
            ("init", json!({ "name": "demo" })),
            ("init", json!({})),
            ("add_model", json!({ "name": "Order", "fields": ["number:text:unique", "total:money"] })),
            ("add_resource", json!({ "model": "Order" })),
            ("add_policy", json!({ "model": "Order", "rules": ["list,show,create,update,delete=authenticated"] })),
            ("add_resource", json!({ "model": "Order" })),
            ("try", json!({ "entry": "GET /api/v1/orders" })),
            ("try", json!({ "entry": "GET /api/v1/orders", "verbose": true })),
            ("plan", json!({})),
            ("add_ui", json!({})),
            ("reference", json!({ "topic": "policy" })),
            ("reference", json!({ "topic": "polcy" })),
            ("resources/list", json!({})),
            ("resources/read", json!({ "uri": "highlevel://project/models/Order.json" })),
            ("resources/read", json!({ "uri": "highlevel://reference/steps" })),
            ("apply", json!({})),
            ("doctor", json!({})),
            ("target", json!({ "do": "add", "lang": "go" })),
        ],
    );
    let text = |i: usize| r[i]["content"][0]["text"].as_str().unwrap_or_default().to_string();
    let data = |i: usize| &r[i]["structuredContent"];

    // Nothing here yet: every tool says to call `init`, and the instructions say it first.
    assert!(r[0]["instructions"].as_str().unwrap().contains("No project yet: call `init`."));
    assert_eq!(r[1]["isError"], true);
    assert!(text(1).contains("has no highlevel/ folder. Call `init` to start one."), "{}", text(1));
    // `init` makes the project and says what to call next, as tool calls.
    assert_eq!(r[2]["isError"], false, "{}", r[2]);
    assert!(dir.join("highlevel/app.json").exists());
    assert!(data(2)["created"].as_array().unwrap().iter().any(|f| f == "highlevel/app.json"), "{}", r[2]);
    assert!(data(2)["next"][0].as_str().unwrap().starts_with("add_model {\"name\": \"Order\""), "{}", r[2]);
    assert!(!text(2).contains("highlevel add"), "{}", text(2));
    assert_eq!(r[3]["isError"], true);
    assert!(text(3).starts_with("There is a project here already"), "{}", text(3));

    // The text of a result says what happened; the data is in structuredContent alone.
    assert_eq!(text(4), "Added model Order: highlevel/models/Order.json.");
    // A refusal's help reads as the tool call that fixes it.
    assert_eq!(r[5]["isError"], true);
    let fix = r#"`add_policy {"model": "Order", "rules": ["list,show,create,update=authenticated", "delete=role:admin"]}`"#;
    assert!(text(5).contains(fix), "{}", text(5));
    assert!(data(5)["error"].as_str().unwrap().contains(fix), "{}", r[5]);
    assert_eq!(r[7]["isError"], false, "{}", r[7]);

    // A dry run: the status first, and the sample records only when asked for.
    assert!(text(8).starts_with("200 GET /api/v1/orders as "), "{}", text(8));
    assert!(data(8)["scenario"].get("records").is_none() && data(8)["more"].is_string(), "{}", data(8));
    assert!(data(9)["scenario"]["records"]["Order"].is_array() && data(9).get("more").is_none(), "{}", data(9));
    assert!(text(10).contains(" to create, 0 to update, 0 to delete") && text(10).contains("create table orders"), "{}", text(10));

    // The pages need a starter kit, and this folder has none.
    assert_eq!(r[11]["isError"], false);
    assert!(data(11)["notes"][0].as_str().unwrap().starts_with("There is no starter kit here"), "{}", r[11]);

    // The entry reference, one topic at a time, and as resources.
    assert!(text(12).starts_with("## policy"), "{}", text(12));
    assert_eq!(r[13]["isError"], true);
    assert!(text(13).contains("did you mean `policy`?"), "{}", text(13));
    let uris: Vec<&str> = r[14]["resources"].as_array().unwrap().iter().filter_map(|x| x["uri"].as_str()).collect();
    for uri in ["highlevel://reference", "highlevel://reference/model", "highlevel://project/models/Order.json"] {
        assert!(uris.contains(&uri), "no {uri} in {uris:?}");
    }
    assert!(r[15]["contents"][0]["text"].as_str().unwrap().contains("\"kind\": \"model\""), "{}", r[15]);
    assert!(r[16]["contents"][0]["text"].as_str().unwrap().contains("find"), "{}", r[16]);

    // A refusal names the tool's own arguments, not the command line's flags.
    assert_eq!(r[17]["isError"], true);
    assert!(text(17).contains(r#"Or run `apply {"no_app": true}` to write the code here all the same"#) && !text(17).contains("--"), "{}", text(17));
    // `doctor` answers with what is still to do; that is no failure.
    assert_eq!(r[18]["isError"], false, "{}", r[18]);
    assert!(text(18).starts_with("php: ") && text(18).contains("✗ A Laravel app in this folder"), "{}", text(18));
    assert_eq!(data(18)["languages"][0]["lang"], "php");
    // `target` adds a language, and says what to call for it.
    assert_eq!(r[19]["isError"], false, "{}", r[19]);
    assert!(fs::read_to_string(dir.join("highlevel/app.json")).unwrap().contains("\"go\""));
    assert!(text(19).contains(r#"`doctor {"lang": "go"}`"#) && text(19).contains(r#"`apply {"lang": "go"}`"#), "{}", text(19));

    // A client older than structured content reads the data in the text.
    let old = over_mcp(&dir, "2025-03-26", &[("status", json!({}))]);
    assert!(old[1].get("structuredContent").is_none());
    let said = old[1]["content"][0]["text"].as_str().unwrap();
    assert!(said.starts_with("demo (php, go): 1 model,") && said.contains("\"generated_files\""), "{said}");
}

#[test]
fn an_agent_is_told_what_is_for_the_person_and_sees_a_files_difference() {
    use serde_json::json;
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("mcp-go-no-app");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    for args in [
        vec!["init", "--name", "demo", "--lang", "go"],
        vec!["add", "model", "Order", "number:text:unique", "total:money"],
        vec!["add", "policy", "Order", "list,show,create,update,delete=authenticated"],
        vec!["add", "resource", "Order"],
        vec!["add", "ui"],
    ] {
        let ran = highlevel(&dir, &args);
        assert_eq!(ran.code, 0, "{args:?}: {}", ran.err);
    }
    let r = over_mcp(
        &dir,
        "2025-06-18",
        &[
            ("apply", json!({ "no_app": true })),
            ("status", json!({})),
            ("target", json!({ "do": "remove", "lang": "go" })),
            ("doctor", json!({ "lang": "php" })),
        ],
    );
    let text = |r: &[serde_json::Value], i: usize| r[i]["content"][0]["text"].as_str().unwrap_or_default().to_string();

    // With no app here, nothing is said of an app: no conformance to run against it, no edit to its stylesheet.
    assert_eq!(r[1]["isError"], false, "{}", r[1]);
    let next: Vec<&str> = r[1]["structuredContent"]["next"].as_array().unwrap().iter().filter_map(|n| n.as_str()).collect();
    assert!(!next.iter().any(|n| n.contains("conform") || n.contains("highlevel.css")), "{next:?}");
    // What only the person can do, the agent is told to ask them to do.
    assert!(text(&r, 1).contains("This folder holds no app for the generated code to run in. Ask the person to run `highlevel "), "{}", text(&r, 1));
    assert!(!text(&r, 1).contains("person to ask the person"), "{}", text(&r, 1));
    // `status` says what is pending as the command line does.
    assert!(text(&r, 2).contains("\nPending: nothing. The generated code matches the app's entries."), "{}", text(&r, 2));
    assert!(!text(&r, 2).contains("unchanged"), "{}", text(&r, 2));
    // The last target: the way on is the tool call.
    assert_eq!(r[3]["isError"], true);
    assert!(text(&r, 3).contains(r#"Add another first: `target {"do": "add", "lang": "<lang>"}`."#), "{}", text(&r, 3));
    // A language the app is not generated in: said so, with the call that adds it.
    assert_eq!(r[4]["isError"], false, "{}", r[4]);
    assert!(text(&r, 4).contains(r#"php is not one of the app's languages: it is generated in go only. Run `target {"do": "add", "lang": "php"}`"#), "{}", text(&r, 4));
    assert!(!text(&r, 4).contains("Copy highlevel/"), "{}", text(&r, 4));
    assert_eq!(r[4]["structuredContent"]["languages"][0]["items"][0]["key"], "php.target");

    // A generated file edited by hand: overwriting it is for the person, and the difference is in the text.
    let file = "handlers/api/v1/orders/orders_gen.go";
    let written = fs::read_to_string(dir.join(file)).unwrap();
    assert!(written.contains("run `highlevel apply`"), "{written}");
    fs::write(dir.join(file), written.replacen("package orders\n", "package orders\n// mine\n", 1)).unwrap();
    let r = over_mcp(&dir, "2025-06-18", &[("apply", json!({})), ("diff", json!({ "file": file }))]);
    assert_eq!(r[1]["isError"], true);
    assert!(text(&r, 1).contains("  - overwrite the change with what Highlevel writes: ask the person to run `highlevel apply --force`."), "{}", text(&r, 1));
    assert!(text(&r, 1).contains(&format!("`diff {{\"file\": \"{file}\"}}` shows the change by hand")), "{}", text(&r, 1));
    let said = text(&r, 2);
    assert!(said.starts_with(&format!("{file} is not as Highlevel last wrote it: the difference is below")), "{said}");
    assert!(said.contains("\n package orders\n+// mine\n"), "{said}");
    // The file's own lines are kept as they are, in the text and in the data: a change
    // under its first lines shows them, and they tell the person to run `highlevel apply`.
    fs::write(dir.join(file), written.replacen("run `highlevel apply`.\n", "run `highlevel apply`.\n// mine\n", 1)).unwrap();
    let r = over_mcp(&dir, "2025-06-18", &[("diff", json!({ "file": file }))]);
    let said = text(&r, 1);
    assert!(said.contains("\n // Change the entries in highlevel/ and run `highlevel apply`.\n+// mine\n"), "{said}");
    let hunks: Vec<&str> = r[1]["structuredContent"]["diff"].as_array().unwrap().iter().filter_map(|l| l.as_str()).collect();
    assert!(hunks.contains(&"+// mine") && hunks.iter().any(|l| l.contains("run `highlevel apply`")), "{hunks:?}");
}

#[test]
fn functions_are_tested_and_called() {
    let dir = project("fn");
    let before = fs::read_dir(&dir).unwrap().count();

    // The example's actions carry their tests, and they pass.
    let all = highlevel(&dir, &["fn", "test"]);
    assert_eq!(all.code, 0, "{}{}", all.out, all.err);
    for said in ["PayOrder", "✓ a draft with a line is paid", "✓ an order stops at 10000, and the line is not kept", "10 passed."] {
        assert!(all.out.contains(said), "no `{said}` in:\n{}", all.out);
    }
    let v = json(&highlevel(&dir, &["--json", "fn", "test", "Revenue"]));
    assert_eq!((v["ok"].as_bool(), v["passed"].as_u64(), v["failed"].as_u64()), (Some(true), Some(2), Some(0)));
    assert_eq!(v["functions"][0]["tests"][0]["outcome"]["value"], "50.50");

    // A test is added from the command line, checked like any entry, and replaced by its name.
    let added = highlevel(&dir, &["add", "test", "PayOrder", "a shipped order is refused", "--given", r#"{"order": 1}"#, "--records", r#"{"Order": [{"id": 1, "status": "shipped", "number": "A-7"}]}"#, "--fails", "Order A-7 is not a draft.", "--status", "409", "--tells", "none"]);
    assert_eq!(added.code, 0, "{}", added.err);
    assert_eq!(json(&highlevel(&dir, &["--json", "fn", "test", "PayOrder"]))["passed"], 4);
    for (args, said) in [
        (vec!["add", "test", "PayOrder", "x", "--given", r#"{"amount": 1}"#], "unknown parameter `amount`"),
        (vec!["add", "test", "PayOrder", "x", "--returns", "1", "--fails", "no"], "not both"),
        (vec!["add", "test", "PayOrder", "x", "--status", "409"], "`status` goes with `fails`"),
        (vec!["add", "test", "PayOrder", "x", "--tells", "Nope"], "unknown notification `Nope`"),
        (vec!["add", "test", "PayOrder", "x", "--leaves", r#"{"Order": [{"status": "paid"}]}"#], "found by its `id`"),
        (vec!["add", "test", "PayOrder", "x", "--records", r#"{"Order": [{"colour": "red"}]}"#], "unknown field `colour`"),
        (vec!["add", "test", "Nope", "x"], "no action `Nope`"),
    ] {
        let run = highlevel(&dir, &args);
        assert_eq!(run.code, 1, "{args:?}");
        assert!(run.err.contains(said), "{args:?}: no `{said}` in:\n{}", run.err);
    }

    // When the steps stop doing what a test expects, the test says what happened instead, and the run fails.
    let file = dir.join("highlevel/domains/sales/actions/PayOrder.json");
    fs::write(&file, fs::read_to_string(&file).unwrap().replace(r#"{"dispatch": "SendReceipt", "args": ["$order"]},"#, "")).unwrap();
    let broken = highlevel(&dir, &["fn", "test", "PayOrder"]);
    assert_eq!(broken.code, 1);
    assert!(broken.out.contains("✗ a draft with a line is paid") && broken.out.contains("it started none, where SendReceipt was expected") && broken.out.contains("3 passed, 1 failed."), "{}", broken.out);
    let wrong = highlevel(&dir, &["add", "test", "PayOrder", "a draft with a line is paid", "--given", r#"{"order": 1}"#, "--records", r#"{"Order": [{"id": 1, "status": "draft"}], "OrderItem": [{"order": 1}]}"#, "--returns", r#"{"status": "paid"}"#, "--starts", "none"]);
    assert_eq!(wrong.code, 0, "{}", wrong.err);
    assert!(wrong.out.contains("replaces"), "{}", wrong.out);
    assert_eq!(highlevel(&dir, &["fn", "test"]).code, 0);

    // A test follows a rename, and goes with `remove test`.
    assert_eq!(highlevel(&dir, &["rename", "field", "Order", "status", "state"]).code, 0);
    assert_eq!(highlevel(&dir, &["rename", "notification", "OrderShipped", "OrderSent"]).code, 0);
    let renamed = fs::read_to_string(dir.join("highlevel/domains/sales/actions/ShipPaidOrders.json")).unwrap();
    assert!(renamed.contains(r#"{"id": 1, "state": "shipped"}"#) && renamed.contains(r#""tells": ["OrderSent", "OrderSent"]"#), "{renamed}");
    assert_eq!(highlevel(&dir, &["fn", "test"]).code, 0);
    assert_eq!(highlevel(&dir, &["remove", "test", "PayOrder", "nothing like it"]).code, 1);
    assert_eq!(highlevel(&dir, &["remove", "test", "PayOrder", "a shipped order is refused"]).code, 0);
    assert_eq!(json(&highlevel(&dir, &["--json", "fn", "test", "PayOrder"]))["passed"], 3);
    let none = highlevel(&dir, &["fn", "test", "str.upper"]);
    assert_eq!(none.code, 1);
    assert!(none.err.contains("is not an action"), "{}", none.err);

    // Any function is called by itself: a standard one, a native one, an action.
    assert_eq!(highlevel(&dir, &["fn", "call", "str.slug", "Hello World"]).out, "hello-world\n");
    assert_eq!(highlevel(&dir, &["fn", "call", "num.add", "1", "2.5"]).out, "3.5\n");
    assert_eq!(highlevel(&dir, &["fn", "call", "date.add_days", "2026-03-14", "3"]).out, "2026-03-17 00:00:00\n");
    let native = highlevel(&dir, &["fn", "call", "prune_drafts", "30", "--pretend", r#"{"prune_drafts": 7}"#]);
    assert!(native.out.starts_with("7\n") && native.out.contains("prune_drafts is not run here"), "{}", native.out);
    let revenue = json(&highlevel(&dir, &["--json", "fn", "call", "Revenue", "--records", r#"{"Order": [{"state": "paid", "total": 40}, {"state": "draft", "total": 7}]}"#]));
    assert_eq!(revenue["outcome"]["value"], "40.00");
    assert_eq!(revenue["entry"]["kind"], "action");
    for (args, said) in [(vec!["fn", "call", "tax", "1"], "no function `tax`"), (vec!["fn", "call", "str.upper", "a", "b"], "takes 1 argument, and 2 were given"), (vec!["fn", "call", "Revenue", "--data", r#"{"until": 1}"#], "takes no `until`")] {
        let run = highlevel(&dir, &args);
        assert_eq!(run.code, 1, "{args:?}");
        assert!(run.err.contains(said), "{args:?}: {}", run.err);
    }
    assert_eq!(fs::read_dir(&dir).unwrap().count(), before);
}

#[test]
fn an_entry_point_is_dry_run() {
    let dir = project("try");
    let before = fs::read_dir(&dir).unwrap().count();

    // An endpoint, from the token to the answer, with what it sets off.
    let paid = highlevel(&dir, &["try", "POST", "/api/v1/orders/1/pay", "--now", "2026-03-14 09:30"]);
    assert_eq!(paid.code, 0, "{}", paid.err);
    for said in ["POST /api/v1/orders/1/pay", "as Ada Lovelace (admin)", "Signed in", "Finds the order", "Answers 200", "OrderPaid", "SendReceipt", "A dry run"] {
        assert!(paid.out.contains(said), "no `{said}` in:\n{}", paid.out);
    }

    // The same as JSON: the outcome, the trace by place, the effects, what stood in.
    let run = highlevel(&dir, &["--json", "try", "POST /api/v1/orders/1/pay", "--as", "admin"]);
    let v = json(&run);
    assert_eq!(v["ok"], true);
    assert_eq!(v["entry"]["address"], "/api/v1/orders/1/pay");
    assert_eq!(v["outcome"]["status"], 200);
    assert_eq!(v["outcome"]["body"]["data"]["status"], "paid");
    let states = |v: &serde_json::Value, key: &str| v["trace"].as_array().unwrap().iter().filter(|e| e["at"] == key).map(|e| e["state"].as_str().unwrap().to_string()).collect::<Vec<_>>().join(",");
    assert_eq!(states(&v, "allow"), "done");
    assert_eq!(states(&v, "PayOrder"), "entered,done");
    assert_eq!(states(&v, "PayOrder:1"), "skipped");
    assert_eq!(v["effects"]["writes"][0]["changes"]["status"], serde_json::json!(["draft", "paid"]));
    assert_eq!(v["effects"]["told"][0]["state"], "sent");
    assert_eq!(v["effects"]["jobs"][0]["job"], "SendReceipt");
    assert_eq!(v["pretended"][0]["function"], "send_receipt");

    // Who calls, which record and what is sent can all be said. A refusal is a result, not a failure.
    let guest = json(&highlevel(&dir, &["--json", "try", "POST", "/api/v1/orders/1/pay", "--as", "guest"]));
    assert_eq!(guest["outcome"]["status"], 401);
    assert_eq!(states(&guest, "auth"), "refused");
    let refused = highlevel(&dir, &["--json", "try", "POST", "/api/v1/orders/2/pay"]);
    assert_eq!(refused.code, 0);
    assert_eq!(json(&refused)["outcome"]["status"], 409);
    assert_eq!(states(&json(&refused), "PayOrder"), "entered,undone");
    fs::write(dir.join("scene.json"), r#"{"Order": [{"id": 7, "number": "Z-7", "status": "draft", "total": 10, "customer": 1, "owner": 2}], "OrderItem": []}"#).unwrap();
    let scene = dir.join("scene.json");
    let empty = json(&highlevel(&dir, &["--json", "try", "POST", "/api/v1/orders/7/pay", "--as", "2", "--records", &format!("@{}", scene.display())]));
    assert_eq!(empty["outcome"]["status"], 422, "{empty}");
    assert_eq!(empty["outcome"]["body"]["message"], "An order with nothing on it cannot be paid.");
    let sent = json(&highlevel(&dir, &["--json", "try", "POST", "/api/v1/orders/1/add-item", "--data", r#"{"description": "Lamp", "unit_price": "a lot"}"#]));
    assert_eq!(sent["outcome"]["status"], 422);
    assert!(sent["outcome"]["body"]["errors"]["quantity"][0].as_str().unwrap().contains("required"), "{sent}");
    assert!(sent["outcome"]["body"]["errors"]["unit_price"].is_array(), "{sent}");
    assert_eq!(states(&sent, "input"), "refused");

    // Jobs and events are entry points too.
    let pruned = json(&highlevel(&dir, &["--json", "try", "job", "PruneDrafts", "--pretend", r#"{"prune_drafts": 4}"#]));
    assert_eq!(pruned["outcome"]["kind"], "done");
    assert_eq!(pruned["effects"]["logs"][0]["message"], "Draft orders removed: 4");
    let made = json(&highlevel(&dir, &["--json", "try", "event", "OrderCreated", "2"]));
    assert_eq!(states(&made, "SendReceipt"), "queued,entered,done");

    // What cannot be played says why, and a dry run leaves nothing behind.
    let lost = highlevel(&dir, &["try", "GET", "/api/v1/nothing"]);
    assert_eq!(lost.code, 1);
    assert!(lost.err.contains("no endpoint answers GET /api/v1/nothing"), "{}", lost.err);
    assert_eq!(highlevel(&dir, &["try", "job", "Nope"]).code, 1);
    assert_eq!(highlevel(&dir, &["try", "job", "PruneDrafts", "--data", "{"]).code, 1);
    assert_eq!(fs::read_dir(&dir).unwrap().count(), before + 1);
    assert!(!dir.join("app").exists());
}

#[test]
fn state_is_checked_and_can_be_rebuilt() {
    let dir = project("state");
    assert_eq!(highlevel(&dir, &["apply", "--no-app"]).code, 0);
    assert_eq!(highlevel(&dir, &["add", "field", "Order", "shipped_at:datetime?"]).code, 0);
    assert_eq!(highlevel(&dir, &["apply", "--no-app"]).code, 0);
    let healthy = json(&highlevel(&dir, &["state", "--json"]));
    assert_eq!((healthy["ok"].as_bool(), healthy["batches"].as_u64()), (Some(true), Some(2)));

    // A schema file that no longer agrees with the batch records is not trusted.
    let schema = dir.join("highlevel/state/schema.json");
    let good = fs::read_to_string(&schema).unwrap();
    fs::write(&schema, good.replace("\"shipped_at\"", "\"sent_at\"")).unwrap();
    let plan = highlevel(&dir, &["plan"]);
    assert_eq!(plan.code, 1);
    assert!(plan.err.contains("cannot be trusted"), "{}", plan.err);
    assert_eq!(highlevel(&dir, &["apply", "--no-app", "--force"]).code, 1);
    assert_eq!(highlevel(&dir, &["state"]).code, 1);

    // The batch records are the source of truth, so the file can be rebuilt from them.
    let repair = highlevel(&dir, &["state", "--repair"]);
    assert_eq!(repair.code, 0, "{}{}", repair.out, repair.err);
    assert_eq!(fs::read_to_string(&schema).unwrap(), good);
    let plan = json(&highlevel(&dir, &["plan", "--json"]));
    assert_eq!(plan["summary"]["update"], 0);
    assert_eq!(plan["summary"]["conflict"], 0);

    // So is a missing one.
    fs::remove_file(&schema).unwrap();
    assert_eq!(highlevel(&dir, &["plan"]).code, 1);
    assert_eq!(highlevel(&dir, &["state", "--repair"]).code, 0);
    assert_eq!(fs::read_to_string(&schema).unwrap(), good);

    // The state records its format beside the version that wrote it.
    let this = env!("CARGO_PKG_VERSION");
    let files = dir.join("highlevel/state/files.json");
    let ours = fs::read_to_string(&files).unwrap();
    let version = format!("\"tool_version\": \"{this}\"");
    assert!(ours.contains(&format!("{version},\n  \"state_format\": 1,\n")), "{ours}");

    // A newer Highlevel's state in a format this one reads: commands that only read run, and say so in a line.
    let newer = ours.replace(&version, "\"tool_version\": \"99.0.0\"");
    fs::write(&files, &newer).unwrap();
    let entries = fs::read_to_string(dir.join("highlevel/app.json")).unwrap();
    let warning = format!(
        "warning: highlevel/state was written by Highlevel 99.0.0, and this is Highlevel {this}: this one reads it, and leaves writing to Highlevel 99.0.0 or later.\n"
    );
    for args in [&["plan"][..], &["status"], &["check"], &["doctor"], &["routes"], &["eject", "--all"], &["ui", "brand"]] {
        let read = highlevel(&dir, args);
        assert!(read.err.starts_with(&warning) && !read.err.contains("error: highlevel/state"), "{args:?}: {}", read.err);
    }
    assert_eq!(highlevel(&dir, &["plan"]).code, 0);
    assert!(json(&highlevel(&dir, &["status", "--json"])).is_object());
    // An agent is told too, beside the answer of each tool that reads.
    let told = over_mcp(&dir, "2025-06-18", &[("doctor", serde_json::json!({})), ("status", serde_json::json!({}))]);
    for r in &told[1..] {
        assert!(r["content"][0]["text"].as_str().unwrap().contains(warning.trim_end()), "{r}");
    }
    // Commands that write are refused, naming both versions and how to get the newer one.
    for (args, command) in [
        (&["apply", "--no-app", "--force"][..], "apply"),
        (&["add", "field", "Order", "late:text?"], "add"),
        (&["remove", "field", "Order", "shipped_at"], "remove"),
        (&["state", "--repair"], "state --repair"),
        (&["ui", "brand", "--name", "Shop"], "ui brand"),
    ] {
        let refused = highlevel(&dir, args);
        assert_eq!(refused.code, 1, "{args:?}: {}", refused.out);
        let said = format!(
            "error: highlevel/state was written by Highlevel 99.0.0, and this is Highlevel {this}: an older Highlevel does not write over what a newer one wrote, \
             so `highlevel {command}` is left to Highlevel 99.0.0 or later. Install Highlevel 99.0.0: a release's binary, or built from its source, as README.md's Install says. \
             Commands that only read, such as `status`, `check` and `plan`, still run here. Nothing was changed.\n"
        );
        assert_eq!(refused.err, said, "{args:?}");
    }
    let refused = json(&highlevel(&dir, &["--json", "add", "field", "Order", "late:text?"]));
    assert_eq!(refused["ok"], false);
    assert!(refused.to_string().contains("README.md's Install"), "{refused}");
    assert_eq!(fs::read_to_string(&files).unwrap(), newer);
    assert_eq!(fs::read_to_string(dir.join("highlevel/app.json")).unwrap(), entries);
    let order = fs::read_to_string(dir.join("highlevel/domains/sales/models/Order.json")).unwrap();
    assert!(!order.contains("late") && order.contains("shipped_at"));

    // A state in a format this Highlevel cannot read is refused by every command that reads it.
    fs::write(&files, newer.replace("\"state_format\": 1", "\"state_format\": 2")).unwrap();
    for args in [&["plan"][..], &["status"], &["check"], &["doctor"], &["apply", "--no-app"], &["add", "field", "Order", "late:text?"]] {
        let refused = highlevel(&dir, args);
        assert_eq!(refused.code, 1, "{args:?}: {}", refused.out);
        let said = format!(
            "error: highlevel/state was written by Highlevel 99.0.0 in state format 2, and this is Highlevel {this}, which reads state format 1 and older: \
             it cannot tell what that state holds. Use Highlevel 99.0.0 or later in this project. Install Highlevel 99.0.0: a release's binary, or built from its source, \
             as README.md's Install says. Nothing was changed.\n"
        );
        assert_eq!(refused.err, said, "{args:?}");
    }
    assert_eq!(fs::read_to_string(dir.join("highlevel/app.json")).unwrap(), entries);

    // An older one is read, and the apply that rewrites it says so, once.
    let older = ours.replace(&version, "\"tool_version\": \"0.0.9\"").replace("\n  \"state_format\": 1,", "");
    fs::write(&files, &older).unwrap();
    let applied = highlevel(&dir, &["apply", "--no-app"]);
    assert_eq!(applied.code, 0, "{}", applied.err);
    let note = format!(
        "Note: shop was last applied with Highlevel 0.0.9: this apply also wrote what Highlevel {this} writes differently from the same entries, \
         and rewrote highlevel/state in this version's format. Next time you move to a newer Highlevel, `highlevel upgrade` shows that first, on its own.\n"
    );
    assert!(applied.out.contains(&note), "{}", applied.out);
    assert!(fs::read_to_string(&files).unwrap().contains(&format!("{version},\n  \"state_format\": 1,\n")));
    assert!(!highlevel(&dir, &["apply", "--no-app"]).out.contains("last applied with"));
}

#[test]
fn a_project_is_pinned_to_a_minor_version_of_highlevel() {
    let this = env!("CARGO_PKG_VERSION");
    let minor = this.rsplit_once('.').unwrap().0;
    let at = "(`highlevel` in highlevel/app.json)";
    let reads = "Commands that only read, such as `status`, `check` and `plan`, still run here. Nothing was changed.";

    // `init` pins the project it makes, after its name.
    let made = Path::new(env!("CARGO_TARGET_TMPDIR")).join("pin-init");
    let _ = fs::remove_dir_all(&made);
    fs::create_dir_all(&made).unwrap();
    let init = highlevel(&made, &["init", "--name", "made"]);
    assert_eq!(init.code, 0, "{}", init.err);
    assert!(init.out.contains(&format!("connections and primitives, pinned to Highlevel {minor}\n")), "{}", init.out);
    let entry = fs::read_to_string(made.join("highlevel/app.json")).unwrap();
    assert!(entry.starts_with(&format!("{{\n  \"kind\": \"app\",\n  \"name\": \"made\",\n  \"highlevel\": \"{minor}\",\n")), "{entry}");
    let _ = fs::remove_dir_all(&made);

    // A project from before there were pins is pinned by the first command that writes to it, once it has written, and says so.
    let dir = project("pin");
    let entry = dir.join("highlevel/app.json");
    let pinned = fs::read_to_string(&entry).unwrap();
    let pin = format!("  \"highlevel\": \"{minor}\",\n");
    assert!(pinned.contains(&format!("  \"name\": \"shop\",\n{pin}")), "{pinned}");
    let unpinned = pinned.replace(&pin, "");
    fs::write(&entry, &unpinned).unwrap();
    let status = highlevel(&dir, &["status"]);
    assert!(status.out.contains(&format!("\n  pinned     not yet (the next command that writes to the project pins it to Highlevel {minor})\n")), "{}", status.out);
    assert_eq!(highlevel(&dir, &["add", "field", "Nobody", "late:text?"]).code, 1);
    assert_eq!(fs::read_to_string(&entry).unwrap(), unpinned);
    let applied = highlevel(&dir, &["apply", "--no-app"]);
    assert_eq!(applied.code, 0, "{}", applied.err);
    let said = format!("Pinned this project to Highlevel {minor} {at}.\n");
    assert!(applied.out.ends_with(&said), "{}", applied.out);
    assert_eq!(fs::read_to_string(&entry).unwrap(), pinned);
    assert!(!highlevel(&dir, &["apply", "--no-app"]).out.contains("Pinned"));
    // Beside an answer in JSON, the line is on standard error.
    fs::write(&entry, &unpinned).unwrap();
    let added = highlevel(&dir, &["--json", "add", "field", "Order", "late:text?"]);
    assert_eq!((json(&added)["ok"].as_bool(), added.err.as_str()), (Some(true), said.as_str()));
    assert_eq!(fs::read_to_string(&entry).unwrap(), pinned);
    assert_eq!(highlevel(&dir, &["apply", "--no-app"]).code, 0);

    // `status` and `doctor` show it.
    assert!(highlevel(&dir, &["status"]).out.contains(&format!("\n  pinned     Highlevel {minor} {at}\n")));
    assert_eq!(json(&highlevel(&dir, &["status", "--json"]))["pin"], minor);
    let doctor = highlevel(&dir, &["doctor"]);
    assert!(doctor.out.starts_with(&format!("Highlevel {this}; pinned: Highlevel {minor} {at}.\n\n")), "{}", doctor.out);
    assert_eq!(json(&highlevel(&dir, &["doctor", "--json"]))["pin"], minor);

    // Pinned to an older Highlevel: read after a warning line, and written to only by `upgrade --apply`, which moves the pin.
    let older = pinned.replace(&pin, "  \"highlevel\": \"0.0\",\n");
    fs::write(&entry, &older).unwrap();
    let warning = format!(
        "warning: this project is pinned to Highlevel 0.0 {at}, and this is Highlevel {this}: this one reads it, and leaves writing to Highlevel 0.0 until `highlevel upgrade --apply` moves the pin to {minor}.\n"
    );
    for args in [&["status"][..], &["plan"], &["check"], &["doctor"], &["upgrade"]] {
        let read = highlevel(&dir, args);
        assert!(read.err.starts_with(&warning), "{args:?}: {}", read.err);
    }
    for (args, command) in [(&["apply", "--no-app"][..], "apply"), (&["add", "field", "Order", "later:text?"], "add"), (&["ui", "brand", "--name", "Shop"], "ui brand")] {
        let refused = highlevel(&dir, args);
        assert_eq!(refused.code, 1, "{args:?}: {}", refused.out);
        let said = format!(
            "error: this project is pinned to Highlevel 0.0 {at}, and this is Highlevel {this}: a newer Highlevel does not write to a project pinned to an older one until the pin is moved, \
             so `highlevel {command}` is left to Highlevel 0.0. Run `highlevel upgrade` to see what Highlevel {this} writes differently, then `highlevel upgrade --apply` to write it and move the pin to {minor}; \
             or work on this project with Highlevel 0.0: a release's binary, or built from its source, as README.md's Install says. {reads}\n"
        );
        assert_eq!(refused.err, said, "{args:?}");
    }
    assert_eq!(fs::read_to_string(&entry).unwrap(), older);
    // With nothing in the code to upgrade, `upgrade` says it would move the pin, and `--apply` moves it.
    let shown = highlevel(&dir, &["upgrade"]);
    assert_eq!(shown.code, 0, "{}", shown.err);
    assert_eq!(
        shown.out,
        format!("Nothing to upgrade in the code: shop was last applied with Highlevel {this}, this version. The project is pinned to Highlevel 0.0 {at}: run `highlevel upgrade --apply` to pin it to Highlevel {minor}.\n")
    );
    let moved = highlevel(&dir, &["upgrade", "--apply"]);
    assert_eq!((moved.code, moved.err.as_str()), (0, ""));
    assert_eq!(moved.out, format!("Pinned this project to Highlevel {minor}, from 0.0 {at}.\n"));
    assert_eq!(fs::read_to_string(&entry).unwrap(), pinned);
    // Beside an older state, the pin moves with it.
    let files = dir.join("highlevel/state/files.json");
    let state = fs::read_to_string(&files).unwrap();
    fs::write(&files, state.replace(&format!("\"tool_version\": \"{this}\""), "\"tool_version\": \"0.0.2\"")).unwrap();
    fs::write(&entry, &older).unwrap();
    let shown = highlevel(&dir, &["upgrade"]);
    assert!(
        shown.out.ends_with(&format!(
            "Run `highlevel upgrade --apply` to record Highlevel {this} in highlevel/state/files.json and move the pin in highlevel/app.json from Highlevel 0.0 to {minor}.\n"
        )),
        "{}",
        shown.out
    );
    let upgrade = json(&highlevel(&dir, &["--json", "upgrade"]))["upgrade"].clone();
    assert_eq!((upgrade["from"].as_str(), upgrade["pin"].clone()), (Some("0.0.2"), serde_json::json!({ "from": "0.0", "to": minor })));
    let moved = highlevel(&dir, &["upgrade", "--apply"]);
    assert_eq!(moved.code, 0, "{}", moved.err);
    assert!(moved.out.contains(&format!("Upgraded shop from Highlevel 0.0.2 to {this}.\nPinned this project to Highlevel {minor}, from 0.0 {at}.\n")), "{}", moved.out);
    assert_eq!(fs::read_to_string(&entry).unwrap(), pinned);
    assert_eq!(fs::read_to_string(&files).unwrap(), state);

    // Pinned to a newer Highlevel: read after a warning line; every write is refused, `upgrade --apply` and the console too.
    let newer = pinned.replace(&pin, "  \"highlevel\": \"99.0\",\n");
    fs::write(&entry, &newer).unwrap();
    let warning = format!("warning: this project is pinned to Highlevel 99.0 {at}, and this is Highlevel {this}: this one reads it, and leaves writing to Highlevel 99.0 or later.\n");
    for args in [&["status"][..], &["plan"], &["check"], &["doctor"]] {
        let read = highlevel(&dir, args);
        assert!(read.err.starts_with(&warning), "{args:?}: {}", read.err);
    }
    for (args, command) in [(&["apply", "--no-app"][..], "apply"), (&["add", "field", "Order", "later:text?"], "add"), (&["upgrade", "--apply"], "upgrade --apply"), (&["console"], "console")] {
        let refused = highlevel(&dir, args);
        assert_eq!(refused.code, 1, "{args:?}: {}", refused.out);
        let said = format!(
            "error: this project is pinned to Highlevel 99.0 {at}, and this is Highlevel {this}: an older Highlevel does not write to a project pinned to a newer one, \
             so `highlevel {command}` is left to Highlevel 99.0 or later. Install Highlevel 99.0: a release's binary, or built from its source, as README.md's Install says. {reads}\n"
        );
        assert_eq!(refused.err, said, "{args:?}");
    }
    // An agent is told the same: beside the answer of a tool that reads, and as the refusal of one that writes.
    let told = over_mcp(
        &dir,
        "2025-06-18",
        &[
            ("status", serde_json::json!({})),
            ("doctor", serde_json::json!({})),
            ("add_field", serde_json::json!({ "model": "Order", "field": "later:text?" })),
            ("apply", serde_json::json!({ "no_app": true })),
        ],
    );
    for r in &told[1..3] {
        assert_eq!(r["isError"], false, "{r}");
        assert!(r["content"][0]["text"].as_str().unwrap().contains(warning.trim_end()), "{r}");
    }
    for r in &told[3..] {
        let text = r["content"][0]["text"].as_str().unwrap();
        assert_eq!(r["isError"], true, "{r}");
        assert!(text.contains(&format!("this project is pinned to Highlevel 99.0 {at}, and this is Highlevel {this}")) && text.contains("Nothing was changed."), "{text}");
    }
    assert_eq!(fs::read_to_string(&entry).unwrap(), newer);
    let order = fs::read_to_string(dir.join("highlevel/domains/sales/models/Order.json")).unwrap();
    assert!(!order.contains("later"));

    // A pin that is not a minor version is refused by `check`, which says what it should be.
    for (value, said) in [
        ("\"zero\"", "`zero` is not a minor version of Highlevel".to_string()),
        ("0.1", "`0.1` is not a string: the minor version of Highlevel is written in quotes".to_string()),
    ] {
        fs::write(&entry, pinned.replace(&pin, &format!("  \"highlevel\": {value},\n"))).unwrap();
        let checked = json(&highlevel(&dir, &["--json", "check"]));
        assert_eq!(checked["ok"], false);
        let problem = &checked["diagnostics"][0];
        assert_eq!((problem["message"].as_str(), problem["at"].as_str()), (Some(said.as_str()), Some("highlevel")), "{checked}");
        let help = format!("`highlevel` is the minor version of Highlevel the project is pinned to, its two first numbers as a string: `\"highlevel\": \"{minor}\"` for this one");
        assert_eq!(problem["help"].as_str(), Some(help.as_str()));
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_model_others_refer_to_names_them_when_it_is_removed() {
    let dir = project("remove-model");
    let models = dir.join("highlevel/domains/sales/models");
    let customer = fs::read_to_string(models.join("Customer.json")).unwrap();
    let removed = highlevel(&dir, &["remove", "model", "Customer"]);
    assert_eq!(removed.code, 1);
    assert_eq!(
        removed.err,
        "error: `Customer` cannot be removed yet: these entries still refer to it.\n  \
         - PageView.customer, a relation to it: `highlevel remove field PageView customer`\n  \
         - Order.customer, a relation to it: `highlevel remove field Order customer`\n  \
         - the notification OrderPaid, sent to a Customer: send it to another model (`to` in highlevel/domains/sales/notifications/OrderPaid.json), \
         or `highlevel remove notification OrderPaid`\n\
         Remove or change them first (a relation's field goes from the resources, requests and pages with it), then run `highlevel remove model Customer` again. \
         Nothing was changed.\n"
    );
    assert_eq!(fs::read_to_string(models.join("Customer.json")).unwrap(), customer);
    assert!(dir.join("highlevel/domains/sales/policies/CustomerPolicy.json").exists());
    let answer = json(&highlevel(&dir, &["--json", "remove", "model", "Customer"]));
    assert_eq!(answer["ok"], false);
    assert!(answer["error"].as_str().unwrap().contains("`highlevel remove field Order customer`"), "{answer}");

    // A step or a test that names it: each entry once, with its places and the way to take it out.
    let item = highlevel(&dir, &["remove", "model", "OrderItem"]);
    assert_eq!(item.code, 1);
    assert!(
        item.err.contains("\n  - AddItem, at returns, steps.2, tests.1.records.OrderItem and tests.3.records.OrderItem in highlevel/domains/sales/actions/AddItem.json: change it there, or `highlevel remove action AddItem`\n"),
        "{}",
        item.err
    );
    assert_eq!(item.err.matches("AddItem, at").count(), 1, "{}", item.err);

    // Each one taken out is off the list.
    let done = highlevel(&dir, &["remove", "field", "PageView", "customer"]);
    assert_eq!(done.code, 0, "{}", done.err);
    let again = highlevel(&dir, &["remove", "model", "Customer"]);
    assert_eq!(again.code, 1);
    assert!(!again.err.contains("PageView") && again.err.contains("Order.customer"), "{}", again.err);
    assert_eq!(fs::read_to_string(models.join("Customer.json")).unwrap(), customer);
}

#[test]
fn a_schedule_is_added_with_its_cadence_and_job_in_either_order() {
    let dir = project("schedule-order");
    let added = highlevel(&dir, &["add", "schedule", "every 5 minutes", "PruneDrafts"]);
    assert_eq!(added.code, 0, "{}", added.err);
    let schedules = dir.join("highlevel/schedules.json");
    let one = fs::read_to_string(&schedules).unwrap();
    assert!(one.contains("\"job\": \"PruneDrafts\"") && one.contains("every 5 minutes"), "{one}");
    assert_eq!(highlevel(&dir, &["remove", "schedule", "PruneDrafts", "every 5 minutes"]).code, 0);

    // The job first is read the same.
    let swapped = highlevel(&dir, &["add", "schedule", "PruneDrafts", "every 5 minutes"]);
    assert_eq!(swapped.code, 0, "{}", swapped.err);
    assert_eq!(fs::read_to_string(&schedules).unwrap(), one);

    // Neither a job: the job is what is missing, not the cadence.
    let unknown = highlevel(&dir, &["add", "schedule", "Nightly", "daily"]);
    assert_eq!(unknown.code, 1);
    assert!(unknown.err.contains("unknown job `Nightly`") && !unknown.err.contains("cadence"), "{}", unknown.err);
    // A cadence that cannot be read is named as such, in either order.
    for args in [["add", "schedule", "every fortnight", "PruneDrafts"], ["add", "schedule", "PruneDrafts", "every fortnight"]] {
        let bad = highlevel(&dir, &args);
        assert_eq!(bad.code, 1);
        assert!(bad.err.contains("every fortnight") && !bad.err.contains("unknown job"), "{args:?}: {}", bad.err);
    }
    assert_eq!(fs::read_to_string(&schedules).unwrap(), one);
}

#[test]
fn a_folder_with_no_project_is_pointed_to_new_or_init() {
    let empty = Path::new(env!("CARGO_TARGET_TMPDIR")).join("no-project");
    let _ = fs::remove_dir_all(&empty);
    fs::create_dir_all(&empty).unwrap();
    for command in ["status", "plan", "check", "apply"] {
        let none = highlevel(&empty, &[command]);
        assert_eq!(none.code, 1, "{command}");
        let new = format!("Run `highlevel -C {} new`: it makes an app from the php-react kit in that folder, with its entries.", empty.canonicalize().unwrap().display());
        assert!(
            none.err.contains(&format!("has no highlevel/ folder. It holds no app either. {new}")) && none.err.contains("run `highlevel init` in its folder instead."),
            "{command}: {}",
            none.err
        );
    }
    // Run in it, the command is plain; a folder that holds other files is pointed to a folder of its own.
    let here = Command::new(env!("CARGO_BIN_EXE_highlevel")).current_dir(&empty).arg("status").output().unwrap();
    assert!(String::from_utf8_lossy(&here.stderr).contains("Run `highlevel new`: it makes an app from the php-react kit in this folder, with its entries."), "{}", String::from_utf8_lossy(&here.stderr));
    fs::write(empty.join("notes.txt"), "").unwrap();
    let other = highlevel(&empty, &["status"]);
    assert!(other.err.contains("Run `highlevel new <name>`: it makes ./<name>, an app from the php-react kit with its entries."), "{}", other.err);
    fs::remove_file(empty.join("notes.txt")).unwrap();
    // A folder holding an app is pointed to `init`, naming the app.
    fs::write(empty.join("artisan"), "").unwrap();
    let app = highlevel(&empty, &["status"]);
    assert!(app.err.contains("has no highlevel/ folder. It holds a Laravel app: run `highlevel init` in it to add Highlevel's entries to that app."), "{}", app.err);
    let _ = fs::remove_dir_all(&empty);
}

/// A project as Highlevel 0.0.9 left it: that version in files.json, with
/// no state format, and a
/// generated file written differently with its hash recorded to match, so
/// that it is what that version wrote, not a hand edit.
fn as_an_older_highlevel_left_it(dir: &Path, path: &str) {
    use sha2::{Digest, Sha256};
    let files = dir.join("highlevel/state/files.json");
    let mut state: serde_json::Value = serde_json::from_str(&fs::read_to_string(&files).unwrap()).unwrap();
    state["tool_version"] = "0.0.9".into();
    // 0.0.9 recorded no state format.
    state.as_object_mut().unwrap().remove("state_format");
    let written = fs::read_to_string(dir.join(path)).unwrap().replacen("{\n", "{\n    // as Highlevel 0.0.9 wrote it\n", 1);
    fs::write(dir.join(path), &written).unwrap();
    state["files"][path]["hash"] = Sha256::digest(written.as_bytes()).iter().map(|b| format!("{b:02x}")).collect::<String>().into();
    fs::write(&files, serde_json::to_string_pretty(&state).unwrap() + "\n").unwrap();
}

#[test]
fn upgrade_shows_what_this_highlevel_writes_differently_then_writes_it() {
    let version = env!("CARGO_PKG_VERSION");
    let dir = project("upgrade");
    write_bodies(&dir);

    // Nothing applied yet: there is nothing to upgrade, and `apply` is what to run.
    let none = highlevel(&dir, &["upgrade"]);
    assert_eq!(none.code, 0, "{}", none.err);
    assert_eq!(
        none.out,
        format!("Nothing to upgrade: nothing has been applied in this project yet. `highlevel plan` shows what Highlevel {version} would write, and `highlevel apply` writes it.\n")
    );
    assert_eq!(json(&highlevel(&dir, &["--json", "upgrade"]))["upgrade"], serde_json::json!({ "from": null, "to": version, "needed": false }));
    assert!(!dir.join("highlevel/state").exists());

    // Applied by this version: nothing to upgrade either.
    assert_eq!(highlevel(&dir, &["apply", "--no-app"]).code, 0);
    let current = highlevel(&dir, &["upgrade", "--apply"]);
    assert_eq!((current.code, current.out), (0, format!("Nothing to upgrade: shop was last applied with Highlevel {version}, this version.\n")));

    // Highlevel 0.0.9 wrote the model's base differently. That is not a hand edit.
    let model = "app/Highlevel/Generated/Domains/Sales/Models/Order.php";
    as_an_older_highlevel_left_it(&dir, model);
    let files = dir.join("highlevel/state/files.json");
    let (older, state) = (fs::read_to_string(dir.join(model)).unwrap(), fs::read_to_string(&files).unwrap());
    assert_eq!(json(&highlevel(&dir, &["status", "--json"]))["escaped"], serde_json::json!([]));

    // The two versions, what arrived between them a headline to a change, and the plan as `plan` shows it.
    let shown = highlevel(&dir, &["upgrade"]);
    assert_eq!(shown.code, 0, "{}", shown.err);
    let out = &shown.out;
    assert!(out.starts_with(&format!("shop was last applied with Highlevel 0.0.9, and this is Highlevel {version}.\n\nWhat arrived after Highlevel 0.0.9:\n")), "{out}");
    // A headline is a bold lead written as a title, or else the whole first sentence: never a bare name.
    assert!(out.contains("\n  0.1.0 (8 December 2026): The first release.\n    - The entries and the command line\n    - `highlevel new` makes the app from its language's starter kit\n    - Go and Rust\n    - `highlevel conform` plays the dry runs against the running app\n"), "{out}");
    assert!(out.contains("\n    - Versions\n") && out.contains("\n  (`highlevel upgrade --verbose` gives each in full.)\n"), "{out}");
    assert!(!out.contains("\n    - `highlevel upgrade`\n") && !out.contains("\n    - `status`\n"), "{out}");
    assert!(!out.contains("555 cases") && !out.contains("Planned"), "{out}");
    let plan = format!(
        "\nWhat Highlevel {version} writes differently from the same entries:\n\nPlan for shop (php)\n\n  ~ {model}\n\n0 to create, 1 to update, 0 to delete, "
    );
    assert!(out.contains(&plan), "{out}");
    assert!(out.contains(&format!("\nNote: highlevel/state was written by Highlevel 0.0.9; applying rewrites it in the format of Highlevel {version}.\n")), "{out}");
    assert!(out.ends_with(&format!("\nRun `highlevel upgrade --apply` to write it and record Highlevel {version} in highlevel/state/files.json.\n")), "{out}");
    let verbose = highlevel(&dir, &["upgrade", "--verbose"]).out;
    assert!(verbose.contains("\n    - `highlevel conform` plays the dry runs against the running app. In any of the three languages, over HTTP: 555 cases,"), "{verbose}");
    assert!(!verbose.contains("gives each in full"), "{verbose}");
    // `plan` says what its plan holds, and names `upgrade`.
    let planned = highlevel(&dir, &["plan"]).out;
    let note = format!(
        "\nNote: shop was last applied with Highlevel 0.0.9, so this plan holds what Highlevel {version} writes differently from the same entries, beside any changes to them; \
         applying rewrites highlevel/state in this version's format. To see what Highlevel {version} writes differently on its own first, run `highlevel upgrade`.\n"
    );
    assert!(planned.ends_with(&note), "{planned}");
    assert_eq!(json(&highlevel(&dir, &["plan", "--json"]))["applied_with"].as_str(), Some("0.0.9"));
    // In JSON, the plan as `plan` gives it, and the upgrade beside it.
    let answer = json(&highlevel(&dir, &["--json", "upgrade"]));
    assert_eq!((answer["summary"]["update"].as_u64(), answer["files"][0]["path"].as_str(), answer["state_from"].as_str()), (Some(1), Some(model), Some("0.0.9")));
    assert_eq!(answer["applied_with"].as_str(), Some("0.0.9"));
    let upgrade = &answer["upgrade"];
    assert_eq!((upgrade["from"].as_str(), upgrade["to"].as_str(), upgrade["needed"].as_bool()), (Some("0.0.9"), Some(version), Some(true)));
    // Newest first, as the changelog lists them.
    assert_eq!(upgrade["changelog"][0]["version"].as_str(), Some(version));
    let first = upgrade["changelog"].as_array().unwrap().iter().find(|s| s["version"] == "0.1.0").expect("the first release's notes");
    assert_eq!(first["items"][0]["headline"].as_str(), Some("The entries and the command line"));
    assert!(first["items"][3]["text"].as_str().unwrap().contains("555 cases"), "{upgrade}");
    assert_eq!(upgrade["entries_changed"], serde_json::json!([]));
    // None of it changed anything.
    assert_eq!((fs::read_to_string(dir.join(model)).unwrap(), fs::read_to_string(&files).unwrap()), (older.clone(), state.clone()));

    // A change to the entries since the last apply would be planned beside Highlevel's own: refused, naming each.
    let glossary = dir.join("highlevel/glossary.json");
    let terms = fs::read_to_string(&glossary).unwrap();
    assert_eq!(highlevel(&dir, &["add", "term", "Order.total", "What the customer pays, tax included"]).code, 0);
    let refused = highlevel(&dir, &["upgrade", "--apply"]);
    assert_eq!(refused.code, 1);
    let said = format!(
        "error: 4 entries changed since the last apply stand in the way: the plan would mix their changes with what Highlevel {version} writes differently.\n  \
         ~ pages/Customer.record  (blocks)\n  ~ pages/Order.create  (blocks)\n  ~ pages/Order.record  (blocks)\n  ~ glossary/Order.total\n\
         To go on, one of:\n  \
         - set the changes aside (with `git stash`, say), upgrade, then bring them back and apply them;\n  \
         - upgrade with both, shown together in one plan: `highlevel upgrade --with-entries`;\n  \
         - if Highlevel 0.0.9, which applied the entries last, is still installed: apply the changes with it first, then run `highlevel upgrade` again; its plan then holds what Highlevel {version} writes differently, alone.\n\
         Nothing was changed.\n"
    );
    assert_eq!(refused.err, said);
    assert_eq!((fs::read_to_string(dir.join(model)).unwrap(), fs::read_to_string(&files).unwrap()), (older.clone(), state.clone()));
    let refused = json(&highlevel(&dir, &["--json", "upgrade"]));
    assert_eq!((refused["ok"].as_bool(), refused["upgrade"]["from"].as_str()), (Some(false), Some("0.0.9")));
    assert_eq!(refused["upgrade"]["entries_changed"][3], serde_json::json!({ "change": "changed", "registry": "glossary", "name": "Order.total" }));
    assert_eq!(refused["help"].as_str(), Some(said.trim_end()));
    // Asked for, both are planned together, and said so.
    let both = highlevel(&dir, &["upgrade", "--with-entries"]);
    assert_eq!(both.code, 0, "{}", both.err);
    assert!(both.out.contains(&format!("\nThe entries have changed since the last apply too, so the plan holds their changes beside what Highlevel {version} writes differently:\n  ~ pages/Customer.record  (blocks)\n")), "{}", both.out);
    assert!(both.out.contains(&format!("\n  ~ {model}\n")) && both.out.contains("\n  ~ resources/js/pages/highlevel/orders/show.tsx\n"), "{}", both.out);
    assert!(both.out.ends_with(&format!("Run `highlevel upgrade --apply --with-entries` to write it and record Highlevel {version} in highlevel/state/files.json.\n")), "{}", both.out);
    fs::write(&glossary, &terms).unwrap();

    // Written, under apply's consents: a hand edit stops it, as it stops `apply`.
    let routes = "routes/highlevel/api_v1.php";
    let edited = format!("{}\n// a hand edit\n", fs::read_to_string(dir.join(routes)).unwrap());
    fs::write(dir.join(routes), &edited).unwrap();
    let stopped = highlevel(&dir, &["upgrade", "--apply"]);
    assert_eq!(stopped.code, 1);
    assert!(stopped.err.contains(&format!("  ! {routes}   (escaped: edited by hand since it was generated)")) && stopped.err.ends_with("Nothing was changed.\n(`highlevel plan` shows the whole plan.)\n"), "{}", stopped.err);
    // Its ways on are upgrade's own command, which takes the same flags.
    assert!(stopped.err.contains("`highlevel upgrade --apply --force`") && !stopped.err.contains("`highlevel apply --"), "{}", stopped.err);
    let stopped = json(&highlevel(&dir, &["--json", "upgrade", "--apply"]));
    assert_eq!((stopped["error"].as_str(), stopped["upgrade"]["from"].as_str()), (Some("escaped files"), Some("0.0.9")));
    assert!(stopped["help"].as_str().unwrap().contains("`highlevel upgrade --apply --force`"), "{stopped}");
    assert_eq!((fs::read_to_string(dir.join(model)).unwrap(), fs::read_to_string(&files).unwrap()), (older.clone(), state.clone()));
    let applied = highlevel(&dir, &["upgrade", "--apply", "--force"]);
    assert_eq!(applied.code, 0, "{}", applied.err);
    assert!(applied.out.starts_with("Applied for shop (php): 2 files updated, "), "{}", applied.out);
    assert!(applied.out.contains(&format!("\nUpgraded shop from Highlevel 0.0.9 to {version}, and rewrote highlevel/state in this version's format.\n")), "{}", applied.out);
    assert!(!applied.out.contains("--verbose"), "{}", applied.out);
    // What this version writes, and this version recorded.
    assert!(!fs::read_to_string(dir.join(model)).unwrap().contains("0.0.9"));
    assert_ne!(fs::read_to_string(dir.join(routes)).unwrap(), edited);
    assert!(fs::read_to_string(&files).unwrap().contains(&format!("\"tool_version\": \"{version}\"")));
    assert!(highlevel(&dir, &["upgrade"]).out.starts_with("Nothing to upgrade"));
    assert_eq!(json(&highlevel(&dir, &["plan", "--json"]))["summary"]["update"], 0);

    // Applied by a newer Highlevel: nothing to upgrade to, and nothing written.
    let ours = fs::read_to_string(&files).unwrap();
    fs::write(&files, ours.replace(&format!("\"tool_version\": \"{version}\""), "\"tool_version\": \"99.0.0\"")).unwrap();
    let newer = highlevel(&dir, &["upgrade"]);
    assert_eq!(newer.code, 0, "{}", newer.err);
    assert_eq!(newer.out, "Nothing to upgrade: shop was last applied with Highlevel 99.0.0, which is newer than this one.\n");
    assert!(newer.err.starts_with("warning: highlevel/state was written by Highlevel 99.0.0"), "{}", newer.err);
    assert_eq!(json(&highlevel(&dir, &["--json", "upgrade"]))["upgrade"]["needed"], false);
    let refused = highlevel(&dir, &["upgrade", "--apply"]);
    assert_eq!(refused.code, 1);
    assert!(refused.err.contains("so `highlevel upgrade --apply` is left to Highlevel 99.0.0 or later"), "{}", refused.err);
}

#[test]
fn a_token_api_can_be_signed_in_to() {
    let dir = project("auth");
    assert_eq!(highlevel(&dir, &["apply", "--no-app"]).code, 0);
    let controller = fs::read_to_string(dir.join("app/Http/Controllers/Api/V1/AuthController.php")).unwrap();
    assert!(controller.contains("public function login") && controller.contains("public function register"));
    // Signing up sends no email: with the kit's user, Laravel's Registered event
    // would send one to confirm the address, which Go and Rust apps do not.
    assert!(!controller.contains("event(new Registered") && !controller.contains("Events\\Registered"), "{controller}");
    let routes = fs::read_to_string(dir.join("routes/highlevel/api_v1.php")).unwrap();
    assert!(routes.contains("Route::post('auth/login', [AuthController::class, 'login'])->middleware('throttle:6,1')->name('auth.login');"), "{routes}");
    assert!(routes.contains("Route::get('auth/me', [AuthController::class, 'me'])->middleware('auth:sanctum')->name('auth.me');"), "{routes}");

    // Closing registration takes an endpoint away, which a client may rely on.
    assert_eq!(highlevel(&dir, &["add", "api", "v1", "--no-register"]).code, 0);
    assert_eq!(highlevel(&dir, &["apply", "--no-app"]).code, 1);
    assert_eq!(highlevel(&dir, &["apply", "--no-app", "--allow-breaking"]).code, 0);
    let controller = fs::read_to_string(dir.join("app/Http/Controllers/Api/V1/AuthController.php")).unwrap();
    assert!(!controller.contains("public function register"));

    // Opening it again adds an endpoint and breaks nothing.
    let opened = highlevel(&dir, &["add", "api", "v1", "--register"]);
    assert_eq!(opened.code, 0, "{}", opened.err);
    let plan = json(&highlevel(&dir, &["plan", "--json"]));
    assert!(plan.to_string().contains("add POST /api/v1/auth/register"), "{plan}");
    assert_eq!(highlevel(&dir, &["apply", "--no-app"]).code, 0);

    // An API with no callers has nothing to sign in to.
    let none = highlevel(&dir, &["add", "api", "v2", "--auth", "none", "--register"]);
    assert_eq!(none.code, 1);
    assert!(none.err.contains("register"), "{}", none.err);
    assert_eq!(highlevel(&dir, &["add", "api", "v2", "--auth", "none"]).code, 0);
    assert!(!json(&highlevel(&dir, &["--json", "routes"])).to_string().contains("/api/v2/auth"));

    // A version goes with everything in it.
    let gone = highlevel(&dir, &["remove", "api", "v1"]);
    assert_eq!(gone.code, 0, "{}", gone.err);
    assert!(!dir.join("highlevel/domains/sales/controllers/v1/OrderController.json").exists());
    assert_eq!(json(&highlevel(&dir, &["--json", "routes"]))["routes"].as_array().unwrap().len(), 0);
}

#[test]
fn a_model_can_be_searched() {
    let dir = project("search");
    assert_eq!(highlevel(&dir, &["apply", "--no-app"]).code, 0);
    let model = fs::read_to_string(dir.join("app/Highlevel/Generated/Domains/Sales/Models/Customer.php")).unwrap();
    assert!(model.contains("use HasFactory, Notifiable, Searchable;") && model.contains("public function toSearchableArray(): array"), "{model}");
    let controller = fs::read_to_string(dir.join("app/Domains/Sales/Http/Controllers/Api/V1/CustomerController.php")).unwrap();
    assert!(controller.contains("Customer::search((string) $request->query('search'))"), "{controller}");
    // Meilisearch is told what each index is searched, filtered and sorted by.
    let config = fs::read_to_string(dir.join("config/highlevel.php")).unwrap();
    assert!(config.contains("'filterableAttributes' => ['status', 'customer_id']"), "{config}");
    let list = |dir: &Path| {
        let routes = json(&highlevel(dir, &["--json", "routes"]));
        routes["routes"].as_array().unwrap().iter().find(|r| r["path"] == "/api/v1/order-items" && r["method"] == "GET").unwrap().clone()
    };
    assert!(list(&dir).get("search").is_none());

    // A search looks in text, and only in fields the model has.
    let number = highlevel(&dir, &["add", "search", "OrderItem", "quantity"]);
    assert_eq!(number.code, 1);
    assert!(number.err.contains("a search looks in text"), "{}", number.err);
    assert_eq!(highlevel(&dir, &["add", "search", "OrderItem", "description"]).code, 0);
    assert_eq!(list(&dir)["search"], true);
    assert_eq!(highlevel(&dir, &["apply", "--no-app"]).code, 0);

    // Taking search away again is something a client may rely on.
    assert_eq!(highlevel(&dir, &["remove", "search", "OrderItem"]).code, 0);
    let refused = highlevel(&dir, &["apply", "--no-app"]);
    assert_eq!(refused.code, 1);
    assert!(refused.err.contains("GET /api/v1/order-items: remove `search`"), "{}", refused.err);

    // Without a declared engine there is nothing to search with.
    let app = dir.join("highlevel/app.json");
    let declared = fs::read_to_string(&app).unwrap();
    fs::write(&app, declared.replace("\"search\": \"meilisearch\",", "")).unwrap();
    let check = highlevel(&dir, &["check"]);
    assert_eq!(check.code, 1);
    assert!(check.err.contains("the app does not declare `search`"), "{}", check.err);
    fs::write(&app, &declared).unwrap();

    // The first search added to an app declares the database engine, which needs nothing else.
    assert_eq!(highlevel(&dir, &["remove", "search", "Customer"]).code, 0);
    assert_eq!(highlevel(&dir, &["remove", "search", "Order", "note"]).code, 0);
    assert_eq!(highlevel(&dir, &["remove", "search", "Order"]).code, 0);
    fs::write(&app, declared.replace("\"search\": \"meilisearch\",", "")).unwrap();
    assert_eq!(highlevel(&dir, &["add", "search", "Customer", "name"]).code, 0);
    assert!(fs::read_to_string(&app).unwrap().contains("\"search\": \"database\""));
    assert_eq!(highlevel(&dir, &["apply", "--no-app", "--allow-breaking"]).code, 0);
    assert!(!fs::read_to_string(dir.join("config/highlevel.php")).unwrap().contains("'search'"));
}

#[test]
fn each_api_version_has_an_openapi_document() {
    let dir = project("openapi");
    assert_eq!(highlevel(&dir, &["apply", "--no-app"]).code, 0);
    let written: serde_json::Value = serde_json::from_str(&fs::read_to_string(dir.join("openapi/v1.json")).unwrap()).unwrap();
    assert_eq!(written["openapi"], "3.1.0");
    assert_eq!(written["paths"]["/api/v1/orders/{id}"]["patch"]["operationId"], "updateOrder");
    // The command prints the document the entries define now, applied or not.
    let printed = highlevel(&dir, &["openapi"]);
    assert_eq!(printed.code, 0, "{}", printed.err);
    assert_eq!(json(&printed), written);
    // An endpoint that answers with order items needs their resource; it goes first.
    let needed = highlevel(&dir, &["remove", "resource", "OrderItem"]);
    assert_eq!(needed.code, 1);
    assert!(needed.err.contains("`AddItem` returns a `OrderItem`, which has no resource in v1 to shape it"), "{}", needed.err);
    assert_eq!(highlevel(&dir, &["remove", "endpoint", "Order", "add_item"]).code, 0);
    assert_eq!(highlevel(&dir, &["remove", "resource", "OrderItem"]).code, 0);
    assert!(json(&highlevel(&dir, &["openapi", "--api", "v1"]))["paths"].get("/api/v1/order-items").is_none());
    let unknown = highlevel(&dir, &["openapi", "--api", "v9"]);
    assert_eq!(unknown.code, 1);
    assert!(unknown.err.contains("There is no API version `v9`"), "{}", unknown.err);
    // The document is a generated file like any other.
    let listed = json(&highlevel(&dir, &["--json", "registry", "routes"]));
    assert!(listed.to_string().contains("openapi/v1.json"), "{listed}");
}

#[test]
fn models_get_factories_and_endpoints_get_tests() {
    let dir = project("tests");
    assert_eq!(highlevel(&dir, &["apply", "--no-app"]).code, 0);
    // A factory makes values that pass the field's own rules.
    let factory = fs::read_to_string(dir.join("database/factories/Domains/Sales/OrderItemFactory.php")).unwrap();
    assert!(factory.contains("'quantity' => fake()->numberBetween(1, 1001),"), "{factory}");
    assert!(factory.contains("use App\\Domains\\Sales\\Models\\Order;\n"), "{factory}");
    assert!(factory.contains("'order_id' => Order::factory(),"), "{factory}");
    let model = fs::read_to_string(dir.join("app/Highlevel/Generated/Domains/Sales/Models/OrderItem.php")).unwrap();
    assert!(model.contains("return OrderItemFactory::new();"), "{model}");

    // The tests say who is let in, from the policy.
    let test = fs::read_to_string(dir.join("tests/Feature/Highlevel/Api/V1/OrderTest.php")).unwrap();
    for name in [
        "test_list_needs_a_token",
        "test_list_is_filtered",
        "test_list_is_sorted",
        "test_list_is_searched",
        "test_show_is_refused_to_a_user_the_policy_does_not_name",
        "test_show_is_allowed_to_the_owner_of_the_record",
        "test_create_checks_what_is_sent",
        "test_delete_removes_the_record",
    ] {
        assert!(test.contains(&format!("public function {name}(): void")), "{name}: {test}");
    }
    assert!(test.contains("Sanctum::actingAs($this->user('admin'));"), "{test}");
    // A public endpoint needs no token, so nothing tests that it does.
    let guest = fs::read_to_string(dir.join("tests/Feature/Highlevel/Api/V1/PageViewTest.php")).unwrap();
    assert!(!guest.contains("test_create_needs_a_token") && guest.contains("test_list_needs_a_token"), "{guest}");
    assert!(guest.contains("$this->assertDatabaseCount('page_views', 1, 'analytics');"), "{guest}");
    assert!(dir.join("tests/Feature/Highlevel/Api/V1/AuthTest.php").exists());

    // The tests are generated files: they go when what they test goes.
    assert_eq!(highlevel(&dir, &["remove", "endpoint", "Order", "add_item"]).code, 0);
    assert_eq!(highlevel(&dir, &["remove", "resource", "OrderItem"]).code, 0);
    assert_eq!(highlevel(&dir, &["apply", "--no-app", "--allow-breaking"]).code, 0);
    assert!(!dir.join("tests/Feature/Highlevel/Api/V1/OrderItemTest.php").exists());
    assert!(dir.join("database/factories/Domains/Sales/OrderItemFactory.php").exists());
}

#[test]
fn tests_written_on_actions_are_generated_as_phpunit_tests() {
    let dir = project("action-tests");
    assert_eq!(highlevel(&dir, &["apply", "--no-app"]).code, 0);
    let tests = dir.join("tests/Feature/Highlevel");
    // One base for every generated test; the API's and the actions' own on top of it.
    let base = fs::read_to_string(tests.join("HighlevelTestCase.php")).unwrap();
    assert!(base.contains("abstract class HighlevelTestCase extends TestCase") && base.contains("use RefreshDatabase;"), "{base}");
    // A named connection is emptied only once it is not the database .env gives it.
    assert!(base.contains("'analytics' => [['driver' => 'sqlite', 'url' => $env['DB_ANALYTICS_URL'] ?? null, 'database' => $env['DB_ANALYTICS_DATABASE'] ?? database_path('analytics.sqlite')], 'DB_ANALYTICS', ':memory:'],"), "{base}");
    let guard = base.find("$this->keepOutOfTheDatabasesInEnv();").expect("the guard is called");
    assert!(guard < base.find("Artisan::call('db:wipe'").unwrap(), "{base}");
    let api =fs::read_to_string(tests.join("ApiTestCase.php")).unwrap();
    assert!(api.contains("abstract class ApiTestCase extends HighlevelTestCase"), "{api}");
    let dry = fs::read_to_string(tests.join("DryRunTestCase.php")).unwrap();
    assert!(dry.contains("abstract class DryRunTestCase extends HighlevelTestCase"), "{dry}");
    // The records the dry run starts from, at the moment tests are played.
    assert!(dry.contains("private const SAMPLE = [\n        User::class => [\n"), "{dry}");
    assert!(dry.contains("'email_verified_at' => '2026-01-15 09:00:00'"), "{dry}");
    let actions = fs::read_to_string(tests.join("ActionTestCase.php")).unwrap();
    assert!(actions.contains("abstract class ActionTestCase extends DryRunTestCase"), "{actions}");
    assert!(actions.contains("SendReceipt::class => 'SendReceipt',") && actions.contains("Native::forget();"), "{actions}");

    // A test starts from what it gives, and the same stand-ins as its dry run.
    let pay = fs::read_to_string(tests.join("Actions/PayOrderTest.php")).unwrap();
    for line in [
        "class PayOrderTest extends ActionTestCase",
        "public function test_a_draft_with_a_line_is_paid(): void",
        "$this->startFrom('2026-01-15 09:00:00', [\n            Order::class => [\n",
        "Native::pretend('send_receipt', null);",
        "$result = app(PayOrder::class)->handle(Order::query()->findOrFail(1));",
        "$this->assertFits(['status' => 'paid'], $result);",
        "$this->assertRecord(Order::class, 1, ['status' => 'paid']);",
        "$this->assertTold(['OrderPaid']);",
        "$this->assertStarted(['SendReceipt']);",
        "$this->assertRefused('Order A-1 is not a draft.', 409, fn () => app(PayOrder::class)->handle(Order::query()->findOrFail(1)));",
    ] {
        assert!(pay.contains(line), "{line}: {pay}");
    }
    // A test played at another moment starts from the records of that moment.
    let revenue = fs::read_to_string(tests.join("Actions/RevenueTest.php")).unwrap();
    assert!(revenue.contains("$this->startFrom('2026-03-14 09:00:00', [") && revenue.contains("handle(Carbon::parse('2026-03-01'))"), "{revenue}");

    // They are generated files: they go when their tests go.
    let entry = dir.join("highlevel/domains/sales/actions/PayOrder.json");
    let mut pay_order: serde_json::Value = serde_json::from_str(&fs::read_to_string(&entry).unwrap()).unwrap();
    pay_order.as_object_mut().unwrap().remove("tests");
    fs::write(&entry, serde_json::to_string_pretty(&pay_order).unwrap()).unwrap();
    assert_eq!(highlevel(&dir, &["apply", "--no-app"]).code, 0);
    assert!(!tests.join("Actions/PayOrderTest.php").exists());
    assert!(tests.join("Actions/RevenueTest.php").exists());
}

#[test]
fn pages_are_generated_as_phpunit_tests_held_to_their_dry_runs() {
    let dir = project("page-tests");
    assert_eq!(highlevel(&dir, &["apply", "--no-app"]).code, 0);
    let tests = dir.join("tests/Feature/Highlevel");
    let base = fs::read_to_string(tests.join("PageTestCase.php")).unwrap();
    assert!(base.contains("abstract class PageTestCase extends DryRunTestCase"), "{base}");
    // More records than an action's tests start from, made over the past year.
    assert!(base.contains("protected const RECORDS = [\n        PageView::class => [\n"), "{base}");
    assert!(base.contains("\n        Customer::class => [\n"), "{base}");
    // The users are the ones every test starts from.
    assert!(!base.contains("User::class => ["), "{base}");
    // A repeated value of a unique field is told apart.
    assert!(base.contains("'ada+7@example.com'"), "{base}");

    // Who may open a page, and what each block reads for each user it opens for.
    let list = fs::read_to_string(tests.join("Pages/OrderListTest.php")).unwrap();
    for line in [
        "class OrderListTest extends PageTestCase",
        "$this->startFrom('2026-01-15 09:00:00', self::RECORDS);",
        "$this->getJson('/orders')->assertUnauthorized();",
        "$this->getJson('/orders/data/records')->assertUnauthorized();",
        "'highlevel/orders/index',",
        "public function test_what_ada_lovelace_admin_sees(): void",
        "$this->actingAs(User::query()->findOrFail(1));",
        "$this->assertReads('/orders/data/drafts', ['value' => ",
        "$this->assertReads('/orders/data/records', [",
    ] {
        assert!(list.contains(line), "{line}: {list}");
    }
    // A block the user may not see reads nothing; a record's page shows its record.
    let overview = fs::read_to_string(tests.join("Pages/OverviewTest.php")).unwrap();
    assert!(overview.contains("public function test_what_grace_hopper_staff_sees(): void"), "{overview}");
    assert!(overview.contains("$this->assertHidden('/overview/data/visits');"), "{overview}");
    let record = fs::read_to_string(tests.join("Pages/OrderRecordTest.php")).unwrap();
    assert!(record.contains("$this->assertShows('/orders/1', ["), "{record}");
    // Each table is read each way it can be, held to the records the dry run holds, in its order.
    for line in [
        "public function test_how_the_records_table_reads(): void",
        "$this->assertRows('/orders/data/records?records[sort]=-total', 16, [",
        "        // Searched for grace, a customer's.\n",
        "$this->assertRows('/orders/data/records?records[filter][status][]=paid', 7, [",
        "$this->assertRows('/orders/data/records?records[group]=status', 16, [",
        "$this->assertRows('/orders/data/records?records[per_page]=10&records[page]=2', 16, [",
    ] {
        assert!(list.contains(line), "{line}: {list}");
    }
    let base_rows = "protected function assertRows(string $url, int $total, array $ids, array $also = []): void";
    assert!(base.contains(base_rows), "{base}");
    // A page with nothing to read is tested for who may open it alone.
    let create = fs::read_to_string(tests.join("Pages/OrderCreateTest.php")).unwrap();
    assert!(create.contains("test_who_may_open_it") && !create.contains("assertReads"), "{create}");

    // They are generated files: they go with their page.
    assert_eq!(highlevel(&dir, &["remove", "page", "Overview"]).code, 0);
    assert_eq!(highlevel(&dir, &["apply", "--no-app"]).code, 0);
    assert!(!tests.join("Pages/OverviewTest.php").exists());
    assert!(tests.join("Pages/OrderListTest.php").exists());
}

#[test]
fn the_conformance_host_is_generated_beside_the_tests() {
    let dir = project("conform");
    // Before the app is written there is no host to start.
    let before = highlevel(&dir, &["conform"]);
    assert_ne!(before.code, 0);
    assert!(before.err.contains("run `highlevel apply` first"), "{}", before.err);

    assert_eq!(highlevel(&dir, &["apply", "--no-app"]).code, 0);
    let host = fs::read_to_string(dir.join("tests/Highlevel/host.php")).unwrap();
    for line in [
        "'/__highlevel/start' => start($asked, $connections, $state, $told),",
        "'/__highlevel/told' => told($told),",
        "use App\\Models\\User;",
        "Carbon::setTestNow(Carbon::parse($now));",
        // The app's own events and jobs, heard by their classes.
        "OrderCreated::class => 'OrderCreated',",
        "SendReceipt::class => 'SendReceipt',",
    ] {
        assert!(host.contains(line), "{line}: {host}");
    }
    // A record that is not there is named as the entries name it, in PHP as in every language.
    let provider = fs::read_to_string(dir.join("app/Providers/HighlevelServiceProvider.php")).unwrap();
    assert!(provider.contains("setModel(class_basename($e->getModel()), $e->getIds())"), "{provider}");
    // A password is refused past the 72 bytes bcrypt reads, as in every language.
    assert!(provider.contains("strlen($value) > 72") && provider.contains("Password::defaults("), "{provider}");
    // A moment is taken as ISO 8601 and kept as it is in UTC, as in every language.
    assert!(dir.join("app/Highlevel/Moment.php").exists());
    // A sum of money is written at its places on every database, as in every language.
    let revenue = fs::read_to_string(dir.join("app/Domains/Sales/Actions/Revenue.php")).unwrap();
    assert!(revenue.contains("$total = Decimal::at($total, 2);") && revenue.contains("use App\\Highlevel\\Decimal;"), "{revenue}");
    // A link to a page keeps what was asked, and a tie after a sort is broken by id, in a search too.
    let orders = fs::read_to_string(dir.join("app/Domains/Sales/Http/Controllers/Api/V1/OrderController.php")).unwrap();
    for line in ["$query->paginate($perPage)->appends('query', null)->withQueryString()", "if ($sorted || ! $search) {"] {
        assert!(orders.contains(line), "{line}: {orders}");
    }
    // A write inside a transaction is announced, and sent to the search engine, once it is kept.
    let observer = fs::read_to_string(dir.join("app/Domains/Sales/Observers/OrderObserver.php")).unwrap();
    assert!(observer.contains("class OrderObserver implements ShouldHandleEventsAfterCommit"), "{observer}");
    assert!(provider.contains("config(['scout.after_commit' => true]);"), "{provider}");
    let config = fs::read_to_string(dir.join("config/highlevel.php")).unwrap();
    assert!(config.contains("'sortableAttributes' => ['total', 'created_at', 'id'],"), "{config}");
    let request = fs::read_to_string(dir.join("app/Highlevel/Generated/Domains/Analytics/Http/Requests/Api/V1/StorePageViewRequest.php")).unwrap();
    for line in ["$this->merge(Moment::kept($this->all(), ['seen_at' => 'datetime']));", "'seen_at' => ['required', new Moment],"] {
        assert!(request.contains(line), "{line}: {request}");
    }

    // An app that is not answering is said to be so.
    let away = highlevel(&dir, &["conform", "--host", "127.0.0.1:1"]);
    assert_ne!(away.code, 0);
    assert!(away.err.contains("127.0.0.1:1 did not answer"), "{}", away.err);
}

#[test]
fn go_is_written_with_its_conformance_host() {
    let dir = project("go");
    let entries = dir.join("highlevel/app.json");
    let app = fs::read_to_string(&entries).unwrap().replace(r#""targets": ["php"]"#, r#""targets": ["php", "go"]"#);
    fs::write(&entries, app).unwrap();
    // Before the app is written there is no host to start.
    let before = highlevel(&dir, &["conform", "--lang", "go"]);
    assert_ne!(before.code, 0);
    assert!(before.err.contains("run `highlevel apply --lang go` first"), "{}", before.err);
    let other = highlevel(&dir, &["conform", "--lang", "rust"]);
    assert!(other.err.contains("`rust` is not one of this app's targets"), "{}", other.err);

    // A Go stub as Highlevel wrote it before Go was generated is written again; a body that was written is not.
    let native = dir.join("highlevel/native");
    fs::create_dir_all(&native).unwrap();
    let legacy = "package native\n\n// Native function `prune_drafts`, Go body. Declared in highlevel/ as:\n//   native fn prune_drafts(older_than_days: integer) -> integer\n// Replace the stub line below with the real implementation.\n// The Go emitter is not part of v0.1, so this signature may still change.\n\nfunc PruneDrafts(older_than_days int64) (int64, error) {\n\tvar zero int64\n\treturn zero, highlevel.NotWritten(\"prune_drafts\")\n}\n";
    fs::write(native.join("prune_drafts.go"), legacy).unwrap();
    let written = "package native\n\nimport (\n\t\"context\"\n\n\t\"app/models\"\n)\n\nfunc SendReceipt(ctx context.Context, order *models.Order) error {\n\treturn nil\n}\n";
    fs::write(native.join("send_receipt.go"), written).unwrap();

    let applied = highlevel(&dir, &["apply", "--no-app", "--lang", "go", "--allow-stubs"]);
    assert_eq!(applied.code, 0, "{}{}", applied.out, applied.err);
    let prune = fs::read_to_string(native.join("prune_drafts.go")).unwrap();
    assert!(prune.contains("func PruneDrafts(ctx context.Context, olderThanDays int64) (int64, error) {\n\treturn 0, highlevel.NotWritten(\"prune_drafts\")\n}"), "{prune}");
    assert!(prune.contains("\t\"app/internal/highlevel\"\n"), "{prune}");
    assert_eq!(fs::read_to_string(native.join("send_receipt.go")).unwrap(), written);
    assert!(dir.join("internal/highlevel/native.go").exists());
    let host = fs::read_to_string(dir.join("tests/highlevel/host_test.go")).unwrap();
    for line in ["//go:build conformance", "case \"/__highlevel/start\":", "h.client.TravelTo(at)", "if err := db.Table(table.Name).Truncate(ctx); err != nil {"] {
        assert!(host.contains(line), "{line}: {host}");
    }
    // A new record starts with no tags and no pairs, rather than nothing, as in every language.
    let products = fs::read_to_string(dir.join("handlers/api/v1/products/products_gen.go")).unwrap();
    assert!(products.contains("record := models.Product{Labels: highlevel.Tags{}, Specs: highlevel.Pairs{}}"), "{products}");
    // The logic is one package: actions behind endpoints, jobs, notifications,
    // what announces a write and what answers it, commands and the schedule.
    let orders = fs::read_to_string(dir.join("handlers/api/v1/orders/orders_gen.go")).unwrap();
    assert!(orders.contains("result, err := logic.PayOrder(r, &record)\n\tif err != nil {\n\t\treturn highlevel.Failure(r, err)\n\t}"), "{orders}");
    let logic = |file: &str| fs::read_to_string(dir.join("logic").join(file)).unwrap();
    assert!(logic("order_observer_gen.go").contains("func OrderObserverCreated(ctx context.Context, e model.Created[models.Order]) error {\n\treturn event.Dispatch(ctx, OrderCreatedEvent{Record: &e.Model})\n}"));
    assert!(logic("send_receipt_on_order_created_gen.go").contains("queue.Dispatch(ctx, SendReceiptJob{Order: e.Record})"));
    assert!(logic("run_prune_drafts_gen.go").contains("func (*RunPruneDrafts) Name() string { return \"job:prune-drafts\" }"));
    let schedule = logic("schedule_gen.go");
    // One task after another, in the order written, as PHP runs them.
    assert!(schedule.contains(".Cron(\"0 2 * * *\").WithoutOverlapping().OnOneRunner().Blocking()"), "{schedule}");
    assert!(schedule.contains("Cron(highlevel.CronUTC(\"0 9 * * 1\", \"Europe/London\")).When(highlevel.CronIn(\"0 9 * * 1\", \"Europe/London\"))"), "{schedule}");
    let wiring = fs::read_to_string(dir.join("bootstrap/highlevel_gen.go")).unwrap();
    for line in ["options.Jobs = append(options.Jobs, logic.Jobs...)", "options.Listeners = append(options.Listeners, logic.Listeners...)", "options.Commands = append(options.Commands, logic.Commands...)", "logic.Schedule(ctx, s)", "options.NotificationChannels = append(options.NotificationChannels, highlevel.Notices)"] {
        assert!(wiring.contains(line), "{line}: {wiring}");
    }
    // Files: a form is read as PHP reads it, the files sent are kept before the
    // record is written, a file replaced or left behind is forgotten, and a
    // kept file is linked by a signed address the app serves.
    for line in ["laravel.Listen(highlevel.ForgetReplaced[models.Product]),", "laravel.Listen(highlevel.ForgetHeld[models.Product]),", "route.Get(\"/highlevel/files/{path...}\", highlevel.ServeFile).Name(\"highlevel.files\")"] {
        assert!(wiring.contains(line), "{line}: {wiring}");
    }
    assert_eq!(products.matches("if err := highlevel.KeepFiles(r, \"products\", passed); err != nil {").count(), 2, "{products}");
    let routes = fs::read_to_string(dir.join("routes/highlevel_gen.go")).unwrap();
    assert!(routes.contains("v1 := route.Prefix(\"/v1\").Middleware(highlevel.KeepForm{})"), "{routes}");
    let model = fs::read_to_string(dir.join("models/product_gen.go")).unwrap();
    assert!(model.contains("func (m Product) Files() highlevel.Files {\n\treturn highlevel.Files{\"manual\": m.Manual, \"photo\": m.Photo}\n}"), "{model}");
    let resource = fs::read_to_string(dir.join("handlers/api/v1/resources/product_resource_gen.go")).unwrap();
    assert!(resource.contains("{Key: \"photo\", Value: highlevel.FileLink(r, record.Photo)},"), "{resource}");
    assert!(dir.join("internal/highlevel/ascii.tsv").exists() && dir.join("internal/highlevel/files.go").exists());
    // Orders hold no files, so nothing about them is forgotten.
    assert!(!wiring.contains("ForgetHeld[models.Order]"), "{wiring}");
    // A named connection is defined by the kit, which leaves it to the test
    // database while the app runs its tests; its migration runs on it either way.
    assert!(wiring.contains("highlevel.Connect(cfg, env, \"analytics\", \"DB_ANALYTICS_URL\", \"sqlite:database/analytics.sqlite\")"), "{wiring}");
    let analytics = fs::read_to_string(dir.join("database/migrations/highlevel_batch_1_analytics.go")).unwrap();
    assert!(analytics.contains("\tctx = highlevel.On(ctx, \"analytics\")\n\treturn db.Transaction(ctx, func(ctx context.Context) error {"), "{analytics}");
    assert!(analytics.contains("\t\"app/internal/highlevel\"\n"), "{analytics}");

    // The pages: a handler package per model and per custom page, their routes
    // beside the kit's, for verified users, under `highlevel.` names.
    assert!(wiring.contains("routes.HighlevelWeb(route)"), "{wiring}");
    let web = fs::read_to_string(dir.join("routes/highlevel_web_gen.go")).unwrap();
    assert!(web.contains("pages := route.Middleware(auth.Authenticate{}, auth.RequireVerifiedEmail{}, highlevel.KeepForm{})"), "{web}");
    // A page open to anyone is served with no middleware before it, and opens for whoever asks.
    assert!(
        web.contains("\t// The pages open to anyone, signed in or not.\n\tanyone := route\n\tanyone.Get(\"/catalog\", catalogpage.Show).Name(\"highlevel.pages.catalog\")\n"),
        "{web}"
    );
    assert!(!web.contains("pages.Get(\"/catalog\""), "{web}");
    let open = fs::read_to_string(dir.join("policies/pages_gen.go")).unwrap();
    assert!(open.contains("func OpenCatalog(_ *models.User) bool {\n\treturn true\n}"), "{open}");
    for line in [
        "pages.Get(\"/orders/data/{block}\", orders.IndexData).Name(\"highlevel.orders.index.data\")",
        "pages.Post(\"/orders/act/{block}\", orders.IndexAct).Name(\"highlevel.orders.index.act\")",
        "pages.Get(\"/orders/export/{block}\", orders.IndexExport).Name(\"highlevel.orders.index.export\")",
        "pages.Post(\"/orders/import/{block}\", orders.IndexImport).Name(\"highlevel.orders.index.import\")",
    ] {
        assert!(web.contains(line), "{line}: {web}");
    }
    // Go's router refuses two patterns that could match one path, so an order's
    // own endpoints (`pay`, `add-item`) share one route that hands each on.
    assert!(web.contains("pages.Post(\"/orders/{record}/{endpoint}\", orders.Endpoint)"), "{web}");
    assert!(!web.contains("\"/orders/{record}/pay\""), "{web}");
    let pages = fs::read_to_string(dir.join("handlers/web/orders/orders_gen.go")).unwrap();
    assert!(pages.contains("\tswitch r.PathValue(\"endpoint\") {\n\tcase \"pay\":\n\t\treturn Pay(r)\n"), "{pages}");
    assert!(dir.join("handlers/web/pages/overview/overview_gen.go").exists());
    assert!(fs::read_to_string(dir.join("policies/pages_gen.go")).unwrap().contains("func OpenOverview(user *models.User) bool {"));
    for kit in ["blocks.go", "table.go", "table_act.go", "sheet.go", "screens.go"] {
        assert!(dir.join("internal/highlevel").join(kit).exists(), "{kit}");
    }
}

#[test]
fn rust_is_played_by_its_conformance_host() {
    let dir = project("rust-host");
    let entries = dir.join("highlevel/app.json");
    let app = fs::read_to_string(&entries).unwrap().replace(r#""targets": ["php"]"#, r#""targets": ["php", "rust"]"#);
    fs::write(&entries, app).unwrap();
    // Before the app is written there is no host to build or start.
    let before = highlevel(&dir, &["conform", "--lang", "rust"]);
    assert_ne!(before.code, 0);
    assert!(before.err.contains("tests/highlevel/main.rs is missing"), "{}", before.err);
    assert!(before.err.contains("run `highlevel apply --lang rust` first"), "{}", before.err);
    let other = highlevel(&dir, &["conform", "--lang", "go"]);
    assert!(other.err.contains("`go` is not one of this app's targets"), "{}", other.err);
}

/// A file of the app's, as it is now.
fn read_kit(dir: &Path, path: &str) -> String {
    fs::read_to_string(dir.join(path)).unwrap_or_default()
}

/// The files of the rust-react starter kit that applying Rust edits, as the kit has them.
fn rust_kit(dir: &Path) {
    let files = [
        ("Cargo.toml", "[package]\nname = \"laravel-rust-skeleton\"\nedition = \"2024\"\n\n[lib]\nname = \"app\"\n\n[dependencies]\nlaravel-rust = { version = \"0.2\", features = [\"database-postgres\", \"redis\", \"sqs\"] }\nmimalloc = \"0.1\"\nserde = { version = \"1\", features = [\"derive\"] }\nserde_json = \"1\"\n\n[profile.dev]\ndebug = \"line-tables-only\"\n"),
        ("src/lib.rs", "mod app;\npub mod config;\nmod console;\npub mod events;\npub mod http;\npub mod listeners;\npub mod models;\npub mod routes;\n#[path = \"../database/seeders/mod.rs\"]\npub mod seeders;\npub mod testing;\n\npub use app::{configure, create};\n"),
        ("src/app.rs", "use laravel::foundation::ApplicationBuilder;\nuse laravel::{Application, inertia, model};\n\npub fn configure() -> ApplicationBuilder {\n    Application::configure()\n        .with_migrations(migrations())\n        .with_middleware(|middleware, _| {\n            middleware.web(|web| {\n                web.append(inertia::middleware(HandleInertiaRequests));\n            });\n        })\n}\n"),
        ("src/models/mod.rs", "mod user;\n\npub use user::{User, UserFactory};\n"),
        ("src/models/user.rs", "#[model]\n#[derive(Authenticatable)]\npub struct User {\n    pub id: u64,\n    pub name: String,\n    pub email: String,\n    pub email_verified_at: Option<Timestamp>,\n}\n"),
        ("src/routes/mod.rs", "pub mod api;\npub mod channels;\npub mod web;\n"),
        ("src/http/handlers/mod.rs", "pub mod welcome;\n"),
    ];
    for (path, text) in files {
        let path = dir.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

#[test]
fn rust_is_written_onto_the_kit_and_declared_in_it() {
    let dir = project("rust");
    let entries = dir.join("highlevel/app.json");
    let app = fs::read_to_string(&entries).unwrap().replace(r#""targets": ["php"]"#, r#""targets": ["php", "rust"]"#);
    fs::write(&entries, app).unwrap();
    rust_kit(&dir);
    // A Rust stub as Highlevel wrote it before Rust was generated is written again; a body that was written is not.
    let native = dir.join("highlevel/native");
    let legacy = "// Native function `prune_drafts`, Rust body. Declared in highlevel/ as:\n//   native fn prune_drafts(older_than_days: integer) -> integer\n// Replace the stub line below with the real implementation.\n// The Rust emitter is not part of v0.1, so this signature may still change.\n\npub fn prune_drafts(older_than_days: i64) -> highlevel::Result<i64> {\n    highlevel::not_written(\"prune_drafts\")\n}\n";
    fs::write(native.join("prune_drafts.rs"), legacy).unwrap();
    let written = "use crate::models::Order;\n\npub async fn send_receipt(order: &Order) -> laravel::Result<()> {\n    let _ = order;\n    Ok(())\n}\n";
    fs::write(native.join("send_receipt.rs"), written).unwrap();
    // The plan names each of the kit's files apply edits, and why, before it does.
    let planned = highlevel(&dir, &["plan", "--lang", "rust"]);
    assert_eq!(planned.code, 0, "{}{}", planned.out, planned.err);
    for line in [
        "  ≈ src/lib.rs   (declare the modules Highlevel writes the app's Rust in)\n",
        "  ≈ src/models/user.rs   (add the role to User)\n",
        "  ≈ Cargo.toml   (build laravel-rust with the app's database drivers, and the bridges with what they need)\n",
    ] {
        assert!(planned.out.contains(line), "{line}{}", planned.out);
    }
    assert!(planned.out.contains("  ≈ src/app.rs   (pass the kit's application through what the app's entries add to it"), "{}", planned.out);
    assert!(!read_kit(&dir, "src/lib.rs").contains("pub mod highlevel;"));
    let applied = highlevel(&dir, &["apply", "--no-app", "--lang", "rust", "--allow-stubs"]);
    assert_eq!(applied.code, 0, "{}{}", applied.out, applied.err);
    assert!(applied.out.contains("\nEdited in place, in files of yours (≈):\n  ≈ src/lib.rs   (declared the modules Highlevel writes the app's Rust in)\n"), "{}", applied.out);
    let edited = json(&highlevel(&dir, &["--json", "plan", "--lang", "rust"]));
    assert_eq!(edited["summary"]["own"], 0, "{edited}");
    let read = |path: &str| fs::read_to_string(dir.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"));
    assert_eq!(read("highlevel/native/send_receipt.rs"), written);

    // One module holds the bridges, the app's boot and named routes, and the shell of its pages.
    let module = read("src/highlevel/mod.rs");
    for line in ["pub mod boot;\n", "pub mod named;\n", "pub mod sheet;\npub mod shell;\n", "pub mod list;\n", "pub mod records;\n", "pub mod table;\npub mod table_act;\n"] {
        assert_eq!(module.matches(line).count(), 1, "{line}: {module}");
    }
    assert!(!dir.join("src/highlevel.rs").exists());
    assert!(read("src/highlevel/shell.rs").contains("pub fn routes(route: &mut Router)"));
    // The conformance host is the test target `highlevel`, and the toolchain is the kit's.
    assert!(read("tests/highlevel/main.rs").contains("fn serve()"));
    assert!(!dir.join("tests/highlevel.rs").exists());
    assert!(read("rust-toolchain.toml").contains("[toolchain]\nchannel = \"1.99\"\n"));

    // The models: generated beside the half that is yours.
    let order = read("src/models/order_gen.rs");
    assert!(order.starts_with("// Generated by Highlevel. Do not edit this file.\n"), "{order}");
    for line in ["#[model(table = \"orders\")]\npub struct Order {\n    pub id: u64,\n    pub number: String,", "    pub total: Money,\n", "    pub note: Option<String>,\n", "    pub customer_id: u64,\n", "        create = create.status(\"draft\");\n", "                \"total\" => update.total(Money::of(value)),\n"] {
        assert!(order.contains(line), "{line}: {order}");
    }
    assert!(read("src/models/order.rs").contains("use super::Order;\n\nimpl Order {}\n"));
    assert!(read("src/models/product_gen.rs").contains("        create = create.labels(Tags::of(&json!([])));\n"));
    assert!(read("src/models/highlevel.rs").contains("#[path = \"order_gen.rs\"]\nmod order_gen;\n"));
    let user = read("src/models/user_gen.rs");
    assert!(user.contains("\"role\": self.role,"), "{user}");
    // A user is sent notifications: kept under the class Laravel names a user by, as the bell reads them.
    assert!(user.contains("impl Notifiable for User {\n") && user.contains("Recipient::new(\"App\\\\Models\\\\User\", self.id)"), "{user}");

    // Who may do what, read from the record where an operation is on one.
    let policy = read("src/policies/order.rs");
    assert!(policy.contains("pub fn show_order(user: Option<&User>, record: &Order) -> bool {\n    user.is_some_and(|user| record.owner_id == user.id) || has_role(user, \"admin\")\n}"), "{policy}");
    assert!(read("src/policies/mod.rs").contains("pub fn has_role(user: Option<&crate::models::User>, role: &str) -> bool {"));

    // The handlers: the record by the key the path names, the caller allowed, what was sent checked.
    let orders = read("src/http/handlers/api/v1/orders.rs");
    for line in [
        "    let Some(record) = Order::query().find(key).await? else {\n        return Ok(missing(\"Order\", &asked));\n    };\n",
        "    let (passed, wrong) = check(&Database, &update_rules(record.id), &sent).await?;\n",
        "    Order::changed(record.update(), &passed.values).await?;\n",
        "        unique: Some(Unique::on(Table::named(\"orders\"), \"number\", except)),\n",
        "    Ok(answer(200, &paginate(&url, raw_query, page, per_page, total, shaped)))\n",
    ] {
        assert!(orders.contains(line), "{line}: {orders}");
    }
    // A model on a named connection is read and kept there; a guest may record a page view.
    let views = read("src/http/handlers/api/v1/page_views.rs");
    assert!(views.contains("    let create = on(PageView::query(), \"analytics\").create();\n"), "{views}");
    assert!(views.contains("    let user = token_user(&request).await?;\n"), "{views}");
    let resource = read("src/http/handlers/api/v1/resources/order_resource.rs");
    assert!(resource.contains("\"name\": customer_by_id.get(&record.customer_id).map(|related| json!(related.name)),"), "{resource}");
    let signing = read("src/http/handlers/api/v1/signing.rs");
    assert!(signing.contains("wrong.add(\"email\", \"These credentials do not match our records.\");"), "{signing}");

    // The routes: by the path PHP serves, the record named `{record}`, the endpoints of actions among them.
    let routes = read("src/routes/highlevel.rs");
    for line in [
        "        route.middleware(Throttle { max: 6, seconds: 60 }).group(|route| {\n            route.post(\"/auth/register\", v1::signing::register);\n",
        "        route.post(\"/page-views\", v1::page_views::store);\n",
        "        route.middleware(Authenticate::via::<Tokens>()).group(|route| {\n",
        "            route.patch(\"/orders/{record}\", v1::orders::update);\n",
    ] {
        assert!(routes.contains(line), "{line}: {routes}");
    }
    // A path of its own is matched before one that names a record, so `ship-paid` is not an order's key.
    assert!(routes.contains("            route.post(\"/orders/ship-paid\", v1::orders::ship_paid);\n"), "{routes}");
    assert!(routes.contains("            route.post(\"/orders/{record}/pay\", v1::orders::pay);\n"), "{routes}");
    // An endpoint an action serves: the record found, the caller allowed, the input checked, the action's failure answered.
    for line in [
        "    let result = match logic::pay_order(&mut record).await {\n        Ok(result) => result,\n        Err(error) => return Ok(failure(error)),\n    };\n",
        "    let unit_price = as_fixed(given(&passed.values, \"unit_price\"));\n",
        "    let (passed, wrong) = check(&Database, &ADD_ITEM_RULES, &sent).await?;\n",
    ] {
        assert!(orders.contains(line), "{line}: {orders}");
    }

    // The logic: an action a file, written from its steps, its writes in one transaction.
    let pay = read("src/logic/pay_order.rs");
    for line in [
        "pub async fn pay_order(order: &mut Order) -> laravel::Result<Order> {\n    db::transaction(async move |_| {\n",
        "            return Err(fail(409, format!(\"Order {} is not a draft.\", order.number)));\n",
        "        let lines = count_of(OrderItem::query().filter(col(\"order_id\").eq(order.id))).await?;\n",
        "        order.update().status(\"paid\").await?;\n",
        "        if let Some(customer) = &customer {\n            OrderPaidNotification { order: order.clone() }.send(customer).await?;\n        }\n",
        "        SendReceiptJob { order: order.clone() }.dispatch().await?;\n        Ok(order.clone())\n    })\n    .await\n}\n",
    ] {
        assert!(pay.contains(line), "{line}: {pay}");
    }
    let ship = read("src/logic/ship_paid_orders.rs");
    assert!(ship.contains("        for order in &mut orders {\n            order.update().status(\"shipped\").await?;\n"), "{ship}");
    let revenue = read("src/logic/revenue.rs");
    assert!(revenue.contains("    let total: Money = sum_at(Order::query().filter(col(\"status\").is_in([\"paid\", \"shipped\"])), \"total\").await?;\n    Ok(as_fixed(&total))\n"), "{revenue}");
    let logic = read("src/logic/mod.rs");
    assert!(logic.contains("pub mod native;\n") && logic.contains("pub use pay_order::pay_order;\n"), "{logic}");
    assert!(logic.contains("impl Plain for Order {\n    fn plain(&self) -> Held {\n        Held::Record(\"Order\", self.id)\n    }\n}\n"), "{logic}");
    // A job is queued by the name it has in highlevel/, tried as PHP tries it, and fails when its record is gone;
    // it tells the conformance host it started, then its steps call the native functions.
    let job = read("src/logic/send_receipt_job.rs");
    for line in [
        "#[derive(Queueable)]\npub struct SendReceiptJob {\n    pub order: Order,\n}\n",
        "#[job(name = \"SendReceipt\", tries = 4, timeout = 30.seconds(), fail_when_missing_models)]\nimpl SendReceiptJob {\n    async fn handle(self) -> laravel::Result<()> {\n        job_started(\"SendReceipt\", json!([self.order.id]));\n",
        "        native::send_receipt(&self.order).await?;\n",
    ] {
        assert!(job.contains(line), "{line}: {job}");
    }
    assert!(read("src/logic/prune_drafts_job.rs").contains("#[job(name = \"PruneDrafts\", tries = 1, timeout = 60.seconds())]\n"));
    // The kit tells the conformance host the jobs and events, where `HIGHLEVEL_TOLD` names a file, and a
    // notification's email carries what it says, as the host reads them.
    let told = read("src/highlevel/told.rs");
    assert!(told.contains("pub fn job_started(job: &str, args: Value) {") && told.contains("const TOLD: &str = \"HIGHLEVEL_TOLD\";"), "{told}");
    assert!(read("src/highlevel/notices.rs").contains(".with(self.wrote()))"));
    // The native functions are modules of the logic, their bodies in highlevel/native/.
    assert!(read("src/logic/native.rs").contains("#[path = \"../../highlevel/native/send_receipt.rs\"]\nmod send_receipt;\n"));
    let stub = read("highlevel/native/prune_drafts.rs");
    assert!(stub.contains("pub async fn prune_drafts(older_than_days: i64) -> laravel::Result<i64> {\n    let _ = older_than_days;\n    Err(not_written(\"prune_drafts\"))\n}\n"), "{stub}");
    assert!(stub.contains("use crate::highlevel::steps::not_written;\n"), "{stub}");
    assert!(applied.out.contains("Warning: generated with stubs for: prune_drafts."), "{}", applied.out);
    // A notification reads what it says once the work it is sent from is kept, and sends it on laravel-rust's
    // notifications: an email, and a notice kept for the bell under the class PHP gives it.
    let paid = read("src/logic/order_paid_notification.rs");
    for line in [
        "    pub async fn send(self, to: &Customer) -> laravel::Result<()> {\n        let to = to.clone();\n        db::after_commit(move || async move {\n            let messages = self.messages(&to).await?;\n            notification::to(&to).send(messages).await\n        })\n        .await\n    }\n",
        "        let letter = Letter::new(format!(\"Order {} is paid\", self.order.number))\n            .line(format!(\"Hello {},\", recipient.name))\n",
        "#[notification]\nimpl OrderPaidMessages {\n    fn mail(&self, _: &Customer) -> Letter {\n        self.letter.clone()\n    }\n}\n",
    ] {
        assert!(paid.contains(line), "{line}: {paid}");
    }
    let shipped = read("src/logic/order_shipped_notification.rs");
    for line in [
        "            notification::to(&to).queue(messages).await\n",
        "        let notice = Notice::new(\n            \"App\\\\Domains\\\\Sales\\\\Notifications\\\\OrderShipped\",\n            json!({\n                \"order_id\": self.order.id,\n",
        "                    \"url\": format!(\"/orders/{}\", self.order.id),\n                    \"tone\": \"success\",\n",
        "    #[via(Notices)]\n    fn database(&self, _: &User) -> Notice {\n",
    ] {
        assert!(shipped.contains(line), "{line}: {shipped}");
    }
    // Who is sent one is emailed at its email, and keeps what is kept for it.
    let customer = read("src/models/customer_gen.rs");
    assert!(customer.contains("impl ReceivesMail for Customer {\n") && customer.contains("Recipient::new(\"App\\\\Domains\\\\Sales\\\\Models\\\\Customer\", self.id)"), "{customer}");
    assert!(user.contains("impl Receives<Notices> for User {\n") && user.contains("impl ReceivesMail for User {\n"), "{user}");
    // A write is announced once it is kept: laravel-rust's model event, observed, announces the app's event (told to
    // the conformance host first), whose listener starts its job.
    assert!(read("src/logic/order_created_event.rs").contains("#[derive(Event)]\npub struct OrderCreatedEvent {\n    pub record: Order,\n}\n"));
    let observer = read("src/logic/order_observer.rs");
    assert!(observer.contains("#[listener]\npub async fn order_observer_created(event: Event<Created<Order>>) -> laravel::Result<()> {\n    event_announced(\"OrderCreated\", event.model.id);\n    OrderCreatedEvent {\n        record: event.model.clone(),\n    }\n    .dispatch()\n    .await\n}\n"), "{observer}");
    let listener = read("src/logic/send_receipt_on_order_created.rs");
    assert!(listener.contains("pub async fn send_receipt_on_order_created(event: Event<OrderCreatedEvent>) -> laravel::Result<()> {\n    SendReceiptJob {\n        order: event.record.clone(),\n    }\n    .dispatch()\n    .await?;\n"), "{listener}");
    // A command by the name PHP's artisan gives it; the schedule's tasks named as PHP names them, one kept in a zone
    // asking its clock.
    let command = read("src/logic/run_prune_drafts.rs");
    for line in [
        "/// Run the PruneDrafts job\n#[command(\"job:prune-drafts\")]\npub async fn run_prune_drafts(\n    /// Hand the job to the queue workers instead of running it here\n    #[arg(long)]\n    queue: bool,\n",
        "    in_place(PruneDraftsJob.dispatch_sync()).await?;\n    console.line(\"PruneDrafts ran.\");\n",
    ] {
        assert!(command.contains(line), "{line}: {command}");
    }
    let schedule = read("src/logic/schedule.rs");
    for line in [
        "#[schedule::tasks]\nfn schedule(schedule: &mut Schedule) {\n    // daily at 02:00\n    schedule\n        .call(|| in_place(PruneDraftsJob.dispatch_sync()))\n        .name(\"highlevel:PruneDrafts:1\")\n        .cron(\"0 2 * * *\")\n",
        "        .job(PruneDraftsJob)\n        .name(\"highlevel:PruneDrafts:2\")\n        .cron(cron_utc(\"0 9 * * 1\", \"Europe/London\"))\n        .when(cron_in(\"0 9 * * 1\", \"Europe/London\"))\n",
        // One task after another, in the order written, as PHP runs them.
        "        .on_one_runner()\n        .blocking();\n",
    ] {
        assert!(schedule.contains(line), "{line}: {schedule}");
    }
    assert!(logic.contains("mod schedule;\n") && logic.contains("pub use order_observer::order_observer_created;\n"), "{logic}");
    assert!(!applied.out.contains("Not done in Rust yet"), "{}", applied.out);
    assert!(!applied.out.contains("Not served in Rust yet"), "{}", applied.out);
    let named = read("src/highlevel/named.rs");
    assert!(named.contains("    Named {\n        name: \"highlevel.api.v1.orders.update\",\n        path: \"/api/v1/orders/{record}\",\n    },\n"), "{named}");
    // The bell in the header: its routes served for a verified user, named as PHP names them, which its count links to.
    for (name, path) in [("index", "/_notifications"), ("read", "/_notifications"), ("update", "/_notifications/{notification}"), ("destroy", "/_notifications/{notification}")] {
        assert!(named.contains(&format!("    Named {{\n        name: \"highlevel.notifications.{name}\",\n        path: \"{path}\",\n    }},\n")), "{name}: {named}");
    }
    let shell = read("src/highlevel/shell.rs");
    for line in [
        "    route\n        .middleware(Authenticate)\n        .middleware(RequireVerifiedEmail)\n        .group(|route| {\n            route.get(\"/_notifications\", notifications);\n",
        "            route.patch(\"/_notifications/{notification}\", mark_notification);\n",
        "pub async fn mark_notification(mut request: Request) -> laravel::Result<Response> {\n",
        "    bell_forget(&to, &notification(&request)).await\n",
    ] {
        assert!(shell.contains(line), "{line}: {shell}");
    }
    let boot = read("src/highlevel/boot.rs");
    for line in ["            connect(config, env, \"analytics\", \"sqlite\");\n", "        .with_errors(|errors, config| answer_errors(errors, config.app.debug))\n", "            routing.api(crate::routes::highlevel::api);\n", "            middleware.append(MethodNotAllowed);\n"] {
        assert!(boot.contains(line), "{line}: {boot}");
    }
    // The pages: by the paths PHP serves them at, behind the user signed in with a verified email; a form with files
    // read as it was sent, a file to import included. A table's rows acted on, downloaded and made from a file, and a
    // board's card moved, each by the block it is asked for.
    let pages = read("src/routes/highlevel_web.rs");
    for line in [
        "        .middleware(Authenticate)\n        .middleware(RequireVerifiedEmail)\n        .middleware(KeepForm)\n",
        "            route.get(\"/orders\", orders::index);\n",
        "            route.get(\"/orders/data/{block}\", orders::index_data);\n",
        "            route.patch(\"/orders/{record}\", orders::update);\n",
        "            route.get(\"/orders/{record}/data/{block}\", orders::show_data);\n",
        "            route.get(\"/overview/data/{block}\", pages::overview::data);\n",
        "            route.get(\"/_options/{model}\", web::options);\n",
    ] {
        assert!(pages.contains(line), "{line}: {pages}");
    }
    for line in [
        "            route.post(\"/orders/act/{block}\", orders::index_act);\n",
        "            route.post(\"/orders/import/{block}\", orders::index_import);\n",
        "            route.get(\"/orders/export/{block}\", orders::index_export);\n",
        "            route.post(\"/orders/{record}/act/{block}\", orders::show_act);\n",
        "            route.patch(\"/overview/move/{block}\", pages::overview::r#move);\n",
    ] {
        assert!(pages.contains(line), "{line}: {pages}");
    }
    assert!(!pages.contains("/orders/{record}/import/"), "{pages}");
    // A model's endpoints, each run by its action, where PHP serves them.
    assert!(pages.contains("            route.post(\"/orders/{record}/pay\", orders::pay);\n"), "{pages}");
    let web = read("src/http/handlers/web/orders.rs");
    for line in [
        "    if !policies::list_orders(user.as_ref()) {\n        return Ok(forbidden());\n    }\n",
        "        \"drafts.data\": route_link(\"highlevel.orders.index.data\", &[(\"block\", \"drafts\")]),\n",
        "    let data = inertia::defer(move || async move { index_blocks(&asked, user.as_ref()).await });\n",
        "        \"to_ship\" => index_to_ship(asked, user).await,\n",
        "    Ok(inertia::render(\"highlevel/orders/index\", props).into_response())\n",
    ] {
        assert!(web.contains(line), "{line}: {web}");
    }
    assert!(read("src/policies/pages.rs").contains("pub fn open_overview(user: Option<&User>) -> bool {\n    user.is_some()\n}"));
    assert!(named.contains("        name: \"highlevel.orders.index.data\",\n        path: \"/orders/data/{block}\",\n"), "{named}");
    assert!(named.contains("        name: \"highlevel.orders.index.act\",\n        path: \"/orders/act/{block}\",\n"), "{named}");
    assert!(named.contains("        name: \"highlevel.pages.overview.move\",\n        path: \"/overview/move/{block}\",\n"), "{named}");
    // What the tables do, on the kit's own: rows acted on, downloaded and made from a file, a card moved.
    for line in [
        "        .edits(&INDEX_RECORDS_EDITS, may(user, policies::update_order), change_order);\n",
        "    act_on_rows(request, query, &INDEX_RECORDS, &index_records_views, &acts).await\n",
        "static INDEX_RECORDS_EXPORT: Export<Order> = Export {\n",
        "    import_rows(request, &INDEX_RECORDS_IMPORT, allowed, &[]).await\n",
    ] {
        assert!(web.contains(line), "{line}: {web}");
    }
    assert!(read("src/http/handlers/web/pages/overview.rs").contains("    move_card(\n        request,\n        Order::query(),\n"));
    let acts = read("src/highlevel/table_act.rs");
    for line in ["pub async fn act_on_rows<M: Row + 'static>(", "pub async fn export_rows<M: Row + 'static>(", "pub async fn import_rows(", "pub async fn move_card<M: Row + 'static>("] {
        assert!(acts.contains(line), "{line}");
    }

    // The tables of Laravel's packages, and the schema, in migrations of their own.
    assert!(dir.join("database/migrations/0001_01_01_000003_create_personal_access_tokens_table.rs").exists());
    assert!(dir.join("database/migrations/2026_01_01_000001_highlevel_batch_1_analytics.rs").exists());

    // The kit's own files: each told of what is written, a line apiece.
    let lib = read("src/lib.rs");
    assert!(lib.contains("pub mod events;\npub mod highlevel;\npub mod http;\n") && lib.contains("pub mod logic;\npub mod models;\npub mod policies;\npub mod routes;\n"), "{lib}");
    assert_eq!(read("src/models/mod.rs"), "mod highlevel;\nmod user;\n\npub use highlevel::*;\npub use user::{User, UserFactory};\n");
    assert_eq!(read("src/routes/mod.rs"), "pub mod api;\npub mod channels;\npub mod highlevel;\npub mod highlevel_web;\npub mod web;\n");
    assert_eq!(read("src/http/handlers/mod.rs"), "pub mod api;\npub mod web;\npub mod welcome;\n");
    assert!(read("src/app.rs").contains("    crate::highlevel::boot::with_highlevel(Application::configure())\n        .with_migrations(migrations())\n"));
    assert!(read("src/models/user.rs").contains("    pub email: String,\n    pub role: Option<String>,\n"));
    let cargo = read("Cargo.toml");
    assert!(cargo.contains("[features]\ndefault = [\"database-sqlite\", \"database-postgres\"]\ndatabase-sqlite = [\"laravel-rust/database-sqlite\"]\n"), "{cargo}");
    assert!(cargo.contains("mimalloc = \"0.1\"\nminiz_oxide = \"0.9\"\nserde = "), "{cargo}");

    // Applied again, nothing in the kit's files changes.
    let before: Vec<String> = ["src/lib.rs", "src/models/mod.rs", "src/app.rs", "src/models/user.rs", "Cargo.toml"].iter().map(|p| read(p)).collect();
    let again = highlevel(&dir, &["apply", "--no-app", "--lang", "rust", "--allow-stubs"]);
    assert_eq!(again.code, 0, "{}{}", again.out, again.err);
    assert!(!again.out.contains("Declared the modules"), "{}", again.out);
    let after: Vec<String> = ["src/lib.rs", "src/models/mod.rs", "src/app.rs", "src/models/user.rs", "Cargo.toml"].iter().map(|p| read(p)).collect();
    assert_eq!(before, after);
}

#[test]
fn pages_are_drawn_on_the_kit_with_their_tokens() {
    let dir = project("pages");
    write_bodies(&dir);
    // The parts of the shadcn starter kit (php-react) that the pages are wired into.
    fs::create_dir_all(dir.join("resources/css")).unwrap();
    fs::create_dir_all(dir.join("resources/js/components")).unwrap();
    fs::write(dir.join("resources/css/app.css"), "@import 'tailwindcss';\n@import 'tw-animate-css';\n\n:root {\n    --primary: oklch(0.205 0 0);\n}\n").unwrap();
    let sidebar = "import { NavFooter } from '@/components/nav-footer';\nimport { NavMain } from '@/components/nav-main';\n\nexport function AppSidebar() {\n    return (\n        <Sidebar collapsible=\"icon\" variant=\"inset\">\n            <NavMain items={mainNavItems} />\n        </Sidebar>\n    );\n}\n";
    fs::write(dir.join("resources/js/components/app-sidebar.tsx"), sidebar).unwrap();
    // Until the kit's start and its UI SDK are there, `doctor` says the components are missing.
    let doctor = json(&highlevel(&dir, &["--json", "doctor"]));
    let items = doctor["languages"][0]["items"].as_array().unwrap();
    assert_eq!(items[0]["key"], "php.app");
    assert_eq!(items[0]["state"], "todo");
    fs::write(dir.join("artisan"), "").unwrap();
    fs::write(dir.join("resources/js/app.tsx"), "initializeTheme();\n").unwrap();
    let doctor = json(&highlevel(&dir, &["--json", "doctor"]));
    let kit = doctor["languages"][0]["items"].as_array().unwrap().iter().find(|i| i["key"] == "php.kit").cloned().unwrap();
    assert_eq!(kit["state"], "todo");
    assert!(kit["fix"].as_str().unwrap().contains("npx shadcn add shadcn/laravel-starter-kits/php-react"), "{kit}");
    fs::write(dir.join("package.json"), "{\"dependencies\": {\"@ui-sdk/react\": \"^0.1.0\"}}").unwrap();

    let shown = json(&highlevel(&dir, &["--json", "ui", "show"]));
    let screens = shown["ui"]["screens"].as_array().unwrap();
    assert_eq!(screens.len(), 5);
    let order = screens.iter().find(|s| s["model"] == "Order").unwrap();
    assert_eq!(order["path"], "/orders");
    assert!(order["endpoints"].as_array().unwrap().iter().any(|e| e["name"] == "pay" && e["on"] == "record"));
    assert_eq!(shown["ui"]["effective"]["light"]["primary"]["set"], true);
    assert_eq!(shown["ui"]["effective"]["dark"]["card"]["set"], false);

    // Tokens: set, given back, refused when they could break out of the stylesheet.
    assert_eq!(highlevel(&dir, &["ui", "token", "background", "#0b1020", "--mode", "dark"]).code, 0);
    assert_eq!(highlevel(&dir, &["ui", "token", "radius", "--reset"]).code, 0);
    let refused = highlevel(&dir, &["ui", "token", "primary", "red; } body { color: red"]);
    assert_ne!(refused.code, 0);
    assert!(refused.err.contains("may not hold"), "{}", refused.err);
    assert_ne!(highlevel(&dir, &["ui", "icon", "Nothing", "Receipt"]).code, 0);
    let entry: serde_json::Value = serde_json::from_str(&fs::read_to_string(dir.join("highlevel/ui.json")).unwrap()).unwrap();
    assert_eq!(entry["tokens"]["dark"]["background"], "#0b1020");
    assert!(entry["tokens"]["light"].get("radius").is_none());

    // A theme made for shadcn comes in as it is; what says the same as the kit is left out.
    let theme = r#"{"name":"slate","type":"registry:theme","cssVars":{"light":{"primary":"222.2 47.4% 11.2%","card":"oklch(1 0 0)"}}}"#;
    let imported = highlevel(&dir, &["ui", "import", "--theme", theme, "--merge"]);
    assert_eq!(imported.code, 0, "{}", imported.err);
    assert!(imported.out.contains("1 token that differs"), "{}", imported.out);
    let exported = json(&highlevel(&dir, &["ui", "export"]));
    assert_eq!(exported["type"], "registry:theme");
    assert_eq!(exported["cssVars"]["light"]["primary"], "hsl(222.2 47.4% 11.2%)");
    assert_eq!(exported["cssVars"]["dark"]["background"], "#0b1020");
    assert_eq!(exported["cssVars"]["light"]["card"], "oklch(1 0 0)");

    // A path the kit serves is not taken.
    let taken = highlevel(&dir, &["add", "ui", "--prefix", "settings"]);
    assert_ne!(taken.code, 0);
    assert!(fs::read_to_string(dir.join("highlevel/ui.json")).unwrap().find("prefix").is_none());

    let applied = highlevel(&dir, &["apply", "--no-app"]);
    assert_eq!(applied.code, 0, "{}{}", applied.out, applied.err);
    let css = fs::read_to_string(dir.join("resources/css/highlevel.css")).unwrap();
    assert!(css.contains("html:root {") && css.contains("--primary: hsl(222.2 47.4% 11.2%);"), "{css}");
    assert!(css.contains("html.dark {") && css.contains("--background: #0b1020;"), "{css}");
    // A light token keeps the kit's dark value in dark mode.
    assert!(css.contains("--primary: oklch(0.707 0.165 254.624);"), "{css}");
    for file in [
        "routes/highlevel/web.php",
        "app/Domains/Sales/Http/Controllers/Web/OrderController.php",
        "resources/js/pages/highlevel/orders/index.tsx",
        "resources/js/pages/highlevel/orders/create.tsx",
        "resources/js/pages/highlevel/orders/show.tsx",
        "resources/js/components/highlevel/nav.tsx",
    ] {
        assert!(dir.join(file).exists(), "{file} is written");
    }
    let app_css = fs::read_to_string(dir.join("resources/css/app.css")).unwrap();
    assert!(app_css.contains("@import 'tw-animate-css';\n@import './highlevel.css';\n"), "{app_css}");
    let wired = fs::read_to_string(dir.join("resources/js/components/app-sidebar.tsx")).unwrap();
    assert!(wired.contains("import { HighlevelNav } from '@/components/highlevel/nav';\nimport { NavFooter } from '@/components/nav-footer';\n"), "{wired}");
    assert!(wired.contains("            <NavMain items={mainNavItems} />\n            <HighlevelNav />\n"));
    // Wired once: applying again changes nothing.
    assert_eq!(highlevel(&dir, &["apply", "--no-app"]).code, 0);
    assert_eq!(fs::read_to_string(dir.join("resources/css/app.css")).unwrap(), app_css);
    assert_eq!(fs::read_to_string(dir.join("resources/js/components/app-sidebar.tsx")).unwrap(), wired);
    let status = json(&highlevel(&dir, &["--json", "status"]));
    assert_eq!(status["pages"]["screens"], 5);
    assert_eq!(status["pages"]["kit_found"], true);

    // The navigation and light and dark: set by name, written into the kit's layout and the provider.
    fs::create_dir_all(dir.join("resources/js/layouts")).unwrap();
    let layout = "import AppLayoutTemplate from '@/layouts/app/app-sidebar-layout';\nimport type { AppLayoutProps } from '@/types';\n";
    fs::write(dir.join("resources/js/layouts/app-layout.tsx"), layout).unwrap();
    let nav = highlevel(&dir, &["ui", "nav", "header", "--variant", "floating", "--no-groups"]);
    assert_eq!(nav.code, 0, "{}", nav.err);
    assert!(nav.out.contains("a header across the top, a link for each page; kept for the sidebar layout: floating"), "{}", nav.out);
    let dark_start = highlevel(&dir, &["ui", "appearance", "--default", "dark", "--no-dark"]);
    assert_ne!(dark_start.code, 0);
    assert!(dark_start.err.contains("cannot start dark without a dark mode"), "{}", dark_start.err);
    let look = json(&highlevel(&dir, &["--json", "ui", "appearance", "--no-dark"]));
    assert_eq!(look["set"], "light and dark: light only");
    let entry: serde_json::Value = serde_json::from_str(&fs::read_to_string(dir.join("highlevel/ui.json")).unwrap()).unwrap();
    assert_eq!(entry["nav"], serde_json::json!({"layout": "header", "variant": "floating", "groups": false}));
    assert_eq!(entry["appearance"], serde_json::json!({"dark": false}));
    let menu = json(&highlevel(&dir, &["--json", "ui", "show"]))["ui"]["menu"].clone();
    assert!(menu.as_array().unwrap().iter().any(|m| m["page"] == "Order.list" && m["url"] == "/orders"), "{menu}");
    let applied = highlevel(&dir, &["apply", "--no-app"]);
    assert_eq!(applied.code, 0, "{}{}", applied.out, applied.err);
    let drawn = fs::read_to_string(dir.join("resources/js/layouts/app-layout.tsx")).unwrap();
    assert!(drawn.starts_with("import AppLayoutTemplate from '@/layouts/app/app-header-layout';\n"), "{drawn}");
    let sidebar = fs::read_to_string(dir.join("resources/js/components/app-sidebar.tsx")).unwrap();
    assert!(sidebar.contains("<Sidebar collapsible=\"icon\" variant=\"floating\">"), "{sidebar}");
    let provider = fs::read_to_string(dir.join("app/Providers/HighlevelServiceProvider.php")).unwrap();
    assert!(provider.contains("in_array($appearance, ['light'], true) ? $appearance : 'light'"), "{provider}");
    let modes = fs::read_to_string(dir.join("resources/js/components/highlevel/modes.ts")).unwrap();
    assert!(modes.contains("modes: ['light'],\n    start: 'light',\n    toggle: false,"), "{modes}");
    for file in ["resources/js/components/highlevel/header-nav.tsx", "resources/js/components/highlevel/appearance.tsx"] {
        assert!(dir.join(file).exists(), "{file} is written");
    }
    // Back to the kit's: the entry says nothing, and the provider leaves the mode alone.
    assert_eq!(highlevel(&dir, &["ui", "nav", "sidebar", "--variant", "inset", "--groups"]).code, 0);
    assert_eq!(highlevel(&dir, &["ui", "appearance", "--dark"]).code, 0);
    let entry: serde_json::Value = serde_json::from_str(&fs::read_to_string(dir.join("highlevel/ui.json")).unwrap()).unwrap();
    assert!(entry.get("nav").is_none() && entry.get("appearance").is_none(), "{entry}");
    assert_eq!(highlevel(&dir, &["apply", "--no-app"]).code, 0);
    assert_eq!(fs::read_to_string(dir.join("resources/js/layouts/app-layout.tsx")).unwrap(), layout);
    assert!(!fs::read_to_string(dir.join("app/Providers/HighlevelServiceProvider.php")).unwrap().contains("View::composer"));

    // Turned off, the pages go at the next apply.
    assert_eq!(highlevel(&dir, &["remove", "ui"]).code, 0);
    assert!(!dir.join("highlevel/ui.json").exists());
    assert_eq!(highlevel(&dir, &["apply", "--no-app"]).code, 0);
    assert!(!dir.join("resources/js/pages/highlevel/orders/index.tsx").exists());
    assert!(!dir.join("routes/highlevel/web.php").exists());
}

#[test]
fn links_move_to_the_foot_of_the_sidebar_and_back() {
    let dir = project("foot");
    let entry = || -> serde_json::Value { serde_json::from_str(&fs::read_to_string(dir.join("highlevel/ui.json")).unwrap()).unwrap() };
    let bottom = || -> Vec<String> {
        let places = json(&highlevel(&dir, &["--json", "ui", "nav"]))["places"].clone();
        places.as_array().unwrap().iter().filter(|p| p["place"] == "bottom").map(|p| p["key"].as_str().unwrap().to_string()).collect()
    };
    // Alone, it lists where each link is and the name that moves it.
    let listed = highlevel(&dir, &["ui", "nav"]);
    assert_eq!(listed.code, 0, "{}", listed.err);
    assert!(listed.out.contains("  top     Page views   PageView   domain:Analytics\n"), "{}", listed.out);
    assert!(bottom().is_empty());

    // A domain goes down with its pages, a page by itself, in the order named.
    let moved = highlevel(&dir, &["ui", "nav", "--bottom", "domain:Analytics", "--bottom", "Overview"]);
    assert_eq!(moved.code, 0, "{}", moved.err);
    assert!(moved.out.contains("at the foot: `domain:Analytics`, `Overview`"), "{}", moved.out);
    assert_eq!(entry()["nav"], serde_json::json!({"bottom": ["domain:Analytics", "Overview"]}));
    assert_eq!(bottom(), ["PageView", "Overview"]);
    assert!(highlevel(&dir, &["ui", "show"]).out.contains("at the foot: `domain:Analytics`, `Overview`."));
    // What is there already stays as it is; a page of a domain at the foot comes up with it.
    let again = highlevel(&dir, &["ui", "nav", "--bottom", "PageView"]);
    assert_eq!(again.code, 0, "{}", again.err);
    assert!(again.out.contains("at the foot already, with the rest of `domain:Analytics`"), "{}", again.out);
    let alone = highlevel(&dir, &["ui", "nav", "--top", "PageView"]);
    assert_ne!(alone.code, 0);
    assert!(alone.err.contains("`--top domain:Analytics`"), "{}", alone.err);
    // A name that is not in the navigation is refused, with the one meant.
    let typo = highlevel(&dir, &["ui", "nav", "--bottom", "Overveiw"]);
    assert_ne!(typo.code, 0);
    assert!(typo.err.contains("`Overveiw` names no link in the navigation. Did you mean `Overview`?"), "{}", typo.err);
    let mut hand = entry();
    hand["nav"]["bottom"] = serde_json::json!(["domain:Analytcs"]);
    fs::write(dir.join("highlevel/ui.json"), serde_json::to_string_pretty(&hand).unwrap()).unwrap();
    let check = highlevel(&dir, &["check"]);
    assert_ne!(check.code, 0);
    let said = format!("{}{}", check.out, check.err);
    assert!(said.contains("nav.bottom[0]") && said.contains("did you mean `domain:Analytics`?"), "{said}");
    hand["nav"]["bottom"] = serde_json::json!(["domain:Analytics", "Overview", "Customer"]);
    fs::write(dir.join("highlevel/ui.json"), serde_json::to_string_pretty(&hand).unwrap()).unwrap();

    // Renamed, a model or a domain is named so at the foot; removed, it goes from there.
    assert_eq!(highlevel(&dir, &["rename", "domain", "Analytics", "Insights"]).code, 0);
    assert_eq!(highlevel(&dir, &["rename", "model", "Customer", "Client"]).code, 0);
    assert_eq!(entry()["nav"]["bottom"], serde_json::json!(["domain:Insights", "Overview", "Client"]));
    let removed = highlevel(&dir, &["remove", "page", "Overview"]);
    assert_eq!(removed.code, 0, "{}", removed.err);
    assert!(removed.out.contains("`Overview` goes from the foot of the sidebar too"), "{}", removed.out);
    assert_eq!(entry()["nav"]["bottom"], serde_json::json!(["domain:Insights", "Client"]));
    let check = highlevel(&dir, &["check"]);
    assert_eq!(check.code, 0, "{}{}", check.out, check.err);

    // Back to the top, the entry says nothing of it.
    assert_eq!(highlevel(&dir, &["ui", "nav", "--top", "domain:Insights", "--top", "Client"]).code, 0);
    assert!(entry().get("nav").is_none(), "{}", entry());
}

#[test]
fn pages_are_composed_block_by_block_and_read_from_samples() {
    let dir = project("composed");
    write_bodies(&dir);
    let listed = json(&highlevel(&dir, &["--json", "page", "list"]));
    let names: Vec<&str> = listed["pages"].as_array().unwrap().iter().filter_map(|p| p["name"].as_str()).collect();
    assert!(names.contains(&"Overview") && names.contains(&"Order.list") && names.contains(&"Order.record"), "{names:?}");

    // A record's page: named by its name, the form, and beside it only what
    // the form does not ask; its orders without the column back to it.
    let customer = json(&highlevel(&dir, &["--json", "page", "show", "Customer.record"]));
    assert_eq!(customer["page"]["title"], "{name}");
    let blocks = customer["page"]["blocks"].as_array().unwrap();
    let main: Vec<&str> = blocks[1]["blocks"].as_array().unwrap().iter().filter_map(|b| b["type"].as_str()).collect();
    assert_eq!(main, ["form", "details"]);
    let keys = |b: &serde_json::Value| -> Vec<String> { b["columns"].as_array().unwrap().iter().filter_map(|c| c["key"].as_str().map(String::from)).collect() };
    assert_eq!(keys(&blocks[1]["blocks"][1]), ["created_at"]);
    assert!(!keys(&blocks[2]).iter().any(|k| k.starts_with("customer")), "{:?}", keys(&blocks[2]));
    assert_eq!(json(&highlevel(&dir, &["--json", "page", "show", "Order.record"]))["page"]["title"], "Order {number}");

    // A custom page, then its blocks: into a grid, before another, from JSON.
    for args in [
        vec!["add", "page", "Sales", "--icon", "ChartLine", "--range", "90d"],
        vec!["add", "block", "Sales", "grid", "id=stats", "columns=3"],
        vec!["add", "block", "Sales", "stat", "model=Order", "measure=sum:total", "label=Revenue", "range=page", "compare=true", "--into", "stats"],
        vec!["add", "block", "Sales", r#"{"type": "chart", "model": "Order", "title": "Orders by day", "x": "created_at", "series": "status", "range": "page"}"#],
        vec!["add", "block", "Sales", "callout", "title=In dollars", "--before", "stats"],
        vec!["change", "block", "Sales", "orders_by_day", "kind=line"],
        vec!["change", "block", "Sales", "in_dollars", "--into", "stats"],
        vec!["change", "block", "Sales", "stats", "--last"],
    ] {
        let run = highlevel(&dir, &args);
        assert_eq!(run.code, 0, "{args:?}: {}{}", run.out, run.err);
    }
    let page = json(&highlevel(&dir, &["--json", "page", "show", "Sales"]));
    assert_eq!(page["url"], "/sales");
    let blocks = page["page"]["blocks"].as_array().unwrap();
    let ids: Vec<&str> = blocks.iter().filter_map(|b| b["id"].as_str()).collect();
    assert_eq!(ids, ["header", "orders_by_day", "stats"]);
    let inside: Vec<&str> = blocks[2]["blocks"].as_array().unwrap().iter().filter_map(|b| b["id"].as_str()).collect();
    assert_eq!(inside, ["revenue", "in_dollars"]);
    assert_eq!(blocks[1]["kind"], "line");

    // What is wrong is refused, and nothing is written.
    let before = fs::read_to_string(dir.join("highlevel/pages/Sales.json")).unwrap();
    for args in [
        vec!["add", "block", "Sales", "stat", "model=Nope", "label=X"],
        vec!["add", "block", "Sales", "nothing"],
        vec!["add", "block", "Sales", "stat", "model=Order", "label=X", "--into", "missing"],
        vec!["change", "block", "Sales", "stats", "--into", "revenue"],
        vec!["add", "page", "Sales"],
    ] {
        assert_ne!(highlevel(&dir, &args).code, 0, "{args:?}");
    }
    assert_eq!(fs::read_to_string(dir.join("highlevel/pages/Sales.json")).unwrap(), before);

    // What the blocks would read, as the page receives it.
    let data = json(&highlevel(&dir, &["--json", "page", "data", "Sales", "--now", "2026-03-14 09:30"]));
    assert_eq!(data["opens"], true);
    assert_eq!(data["range"], "90d");
    assert_eq!(data["blocks"]["revenue"]["data"]["range"], "90d");
    assert!(data["blocks"]["revenue"]["data"]["value"].is_number());
    assert_eq!(data["blocks"]["orders_by_day"]["data"]["unit"], "week");
    let guest = json(&highlevel(&dir, &["--json", "page", "data", "Sales", "--as", "guest"]));
    assert_eq!(guest["opens"], false);

    // A model's page is written out from its defaults when a block changes, and goes back to them.
    let changed = highlevel(&dir, &["change", "block", "Order.record", "items", "title=Lines"]);
    assert_eq!(changed.code, 0, "{}", changed.err);
    assert!(dir.join("highlevel/domains/sales/pages/Order.record.json").exists());
    assert_eq!(json(&highlevel(&dir, &["--json", "page", "show", "Order.record"]))["page"]["written"], true);
    assert_eq!(highlevel(&dir, &["remove", "page", "Order.record"]).code, 0);
    assert!(!dir.join("highlevel/domains/sales/pages/Order.record.json").exists());
    assert_eq!(highlevel(&dir, &["remove", "block", "Sales", "stats"]).code, 0);
    assert_eq!(highlevel(&dir, &["check"]).code, 0);
    assert_eq!(json(&highlevel(&dir, &["--json", "format"]))["formatted"], serde_json::json!([]));
    assert_eq!(highlevel(&dir, &["remove", "page", "Sales"]).code, 0);
    assert!(!dir.join("highlevel/pages/Sales.json").exists());
}

#[test]
fn the_brand_takes_the_place_of_the_kits_logo_and_icons() {
    let dir = project("brand");
    write_bodies(&dir);
    // Where the shadcn starter kit (php-react) draws its logo and links its icons.
    let put = |path: &str, text: &str| {
        let file = dir.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    };
    let sidebar = "import { Link } from '@inertiajs/react';\nimport AppLogo from '@/components/app-logo';\nimport { NavMain } from '@/components/nav-main';\n\nexport function AppSidebar() {\n    return <AppLogo />;\n}\n";
    let header = "import AppLogo from '@/components/app-logo';\nimport AppLogoIcon from '@/components/app-logo-icon';\nimport { Breadcrumbs } from '@/components/breadcrumbs';\n\nexport function AppHeader() {\n    return <AppLogo />;\n}\n";
    let auth = "import { Link } from '@inertiajs/react';\nimport AppLogoIcon from '@/components/app-logo-icon';\n\nexport default function AuthSimpleLayout() {\n    return <AppLogoIcon className=\"size-9\" />;\n}\n";
    let blade = "<head>\n        <link rel=\"icon\" href=\"/favicon.ico\" sizes=\"any\">\n        <link rel=\"icon\" href=\"/favicon.svg\" type=\"image/svg+xml\">\n        <link rel=\"apple-touch-icon\" href=\"/apple-touch-icon.png\">\n</head>\n";
    put("resources/js/components/app-sidebar.tsx", sidebar);
    put("resources/js/components/app-header.tsx", header);
    put("resources/js/layouts/auth/auth-simple-layout.tsx", auth);
    put("resources/views/app.blade.php", blade);
    let read = |path: &str| fs::read_to_string(dir.join(path)).unwrap_or_default();

    // Alone, it says what the brand is: the kit's, to begin with.
    let said = highlevel(&dir, &["ui", "brand"]);
    assert!(said.out.contains("Brand: the kit's mark on a tile, beside the app's name."), "{}", said.out);

    // Letters, with a name of their own.
    let set = highlevel(&dir, &["ui", "brand", "--letters", "Sh", "--name", "Shop & Co"]);
    assert_eq!(set.code, 0, "{}", set.err);
    assert!(set.out.contains("the letters “Sh” on a tile, beside “Shop & Co”; the browser's icon drawn from it"), "{}", set.out);
    // The plan names the kit's files apply goes on to edit, each with why,
    // and leaves them as they are.
    let planned = highlevel(&dir, &["plan"]);
    assert!(planned.out.contains("\nFiles of yours that apply edits in place (≈):\n"), "{}", planned.out);
    for path in ["resources/js/components/app-sidebar.tsx", "resources/js/components/app-header.tsx", "resources/js/layouts/auth/auth-simple-layout.tsx"] {
        assert!(planned.out.contains(&format!("  ≈ {path}   (draw the app's mark where the kit draws its logo)\n")), "{}", planned.out);
    }
    assert!(planned.out.contains("  ≈ resources/views/app.blade.php   (link the app's icon in the page head)\n"), "{}", planned.out);
    assert!(planned.out.contains("; 4 files of yours to edit in place."), "{}", planned.out);
    assert_eq!(read("resources/js/components/app-header.tsx"), header);
    let v = json(&highlevel(&dir, &["--json", "plan"]));
    assert_eq!(v["summary"]["own"], 4, "{v}");
    assert_eq!(v["own_files"][3]["path"], "resources/views/app.blade.php", "{v}");
    let applied = highlevel(&dir, &["apply", "--no-app"]);
    assert_eq!(applied.code, 0, "{}{}", applied.out, applied.err);
    assert!(read("resources/js/components/app-sidebar.tsx").contains("import AppLogo from '@/components/highlevel/brand';"));
    let header_now = read("resources/js/components/app-header.tsx");
    assert!(header_now.contains("import AppLogoIcon from '@/components/highlevel/brand-mark';"), "{header_now}");
    assert!(read("resources/js/layouts/auth/auth-simple-layout.tsx").contains("@/components/highlevel/brand-mark"));
    assert_eq!(applied.out.matches("≈ resources/js/components/app-header.tsx   (drew the app's mark where the kit draws its logo)\n").count(), 1, "{}", applied.out);
    let logo = read("resources/js/components/highlevel/brand.tsx");
    assert!(logo.contains("{'Shop & Co'}") && !logo.contains("usePage"), "{logo}");
    let mark = read("resources/js/components/highlevel/brand-mark.tsx");
    assert!(mark.contains(">\n                Sh\n            </text>") && mark.contains("className=\"fill-sidebar-primary\""), "{mark}");
    assert!(read("public/highlevel/favicon.svg").contains(">Sh</text>"));
    let blade_now = read("resources/views/app.blade.php");
    assert!(blade_now.contains("        @include('highlevel.icons')\n") && !blade_now.contains("favicon.ico"), "{blade_now}");
    assert!(read("resources/views/highlevel/icons.blade.php").contains("/highlevel/favicon.svg?v="));

    // An image, light and dark, from data: URLs; one that could run is refused.
    let svg = |fill: &str| format!("data:image/svg+xml,%3Csvg xmlns=%22http://www.w3.org/2000/svg%22 viewBox=%220 0 40 10%22%3E%3Crect width=%2240%22 height=%2210%22 fill=%22{fill}%22/%3E%3C/svg%3E");
    let bad = highlevel(&dir, &["ui", "brand", "--image-data", "data:image/svg+xml,%3Csvg xmlns=%22http://www.w3.org/2000/svg%22%3E%3Cscript%3Ealert(1)%3C/script%3E%3C/svg%3E"]);
    assert_ne!(bad.code, 0);
    assert!(bad.err.contains("holds a script"), "{}", bad.err);
    assert_ne!(highlevel(&dir, &["ui", "brand", "--letters", "A B"]).code, 0);
    let image = highlevel(&dir, &["ui", "brand", "--image-data", &svg("black"), "--image-dark-data", &svg("white"), "--no-tile", "--no-name"]);
    assert_eq!(image.code, 0, "{}", image.err);
    assert!(read("highlevel/brand/mark.svg").contains("fill=\"black\"") && read("highlevel/brand/mark-dark.svg").contains("fill=\"white\""));
    let entry: serde_json::Value = serde_json::from_str(&read("highlevel/ui.json")).unwrap();
    assert_eq!(entry["brand"], serde_json::json!({ "name": "", "image": "mark.svg", "image_dark": "mark-dark.svg", "tile": false }));
    assert_eq!(highlevel(&dir, &["apply", "--no-app"]).code, 0);
    let mark = read("resources/js/components/highlevel/brand-mark.tsx");
    assert!(mark.contains("src=\"/highlevel/brand/mark.svg?v=") && mark.contains("className=\"hidden h-full w-auto max-w-none object-contain dark:block\""), "{mark}");
    assert!(read("resources/js/components/highlevel/brand.tsx").contains("    return <AppLogoIcon className=\"size-8\" />;\n"));
    assert!(read("public/highlevel/brand/mark-dark.svg").contains("white"));
    let shown = json(&highlevel(&dir, &["--json", "ui", "show"]));
    assert_eq!(shown["ui"]["brand"]["image"], "mark.svg");
    assert_eq!(shown["ui"]["favicon"], true);

    // Back to the kit: its logo, its icons, and nothing of the brand's left.
    assert_eq!(highlevel(&dir, &["ui", "brand", "--reset"]).code, 0);
    assert_eq!(highlevel(&dir, &["apply", "--no-app"]).code, 0);
    assert_eq!(read("resources/js/components/app-sidebar.tsx"), sidebar);
    assert_eq!(read("resources/js/components/app-header.tsx"), header);
    assert_eq!(read("resources/js/layouts/auth/auth-simple-layout.tsx"), auth);
    assert_eq!(read("resources/views/app.blade.php"), blade);
    assert!(!dir.join("public/highlevel/favicon.svg").exists() && !dir.join("resources/js/components/highlevel/brand.tsx").exists());
}

#[test]
fn the_shape_is_corners_spacing_and_shadows() {
    let dir = project("shape");
    write_bodies(&dir);
    let tokens = |dir: &Path| -> serde_json::Value { serde_json::from_str::<serde_json::Value>(&fs::read_to_string(dir.join("highlevel/ui.json")).unwrap()).unwrap()["tokens"].clone() };
    let said = highlevel(&dir, &["ui", "shape"]);
    assert!(said.out.contains("Shape: corners of 0.5rem, the kit's spacing, the kit's shadows."), "{}", said.out);

    let set = highlevel(&dir, &["ui", "shape", "--radius", "4px", "--density", "compact", "--shadows", "raised"]);
    assert_eq!(set.code, 0, "{}", set.err);
    assert!(set.out.contains("Set the shape: corners of 0.25rem, compact spacing (90%), raised shadows"), "{}", set.out);
    let t = tokens(&dir);
    assert_eq!(t["light"]["radius"], "0.25rem");
    assert_eq!(t["theme"]["spacing"], "0.225rem");
    assert_eq!(t["dark"]["shadow-lg"], "0 8px 16px -4px rgb(0 0 0 / 0.45), 0 20px 40px -8px rgb(0 0 0 / 0.5)");
    let shown = json(&highlevel(&dir, &["--json", "ui", "shape"]));
    assert_eq!(shown["shape"]["density"], 0.9);
    assert_eq!(shown["shape"]["shadows"], "raised");

    // The kit's again, and nothing of it is left in the entry.
    assert_eq!(highlevel(&dir, &["ui", "shape", "--radius", "0.625rem", "--density", "default", "--shadows", "kit"]).code, 0);
    let t = tokens(&dir);
    assert!(t["light"].get("radius").is_none() && t["theme"].get("spacing").is_none() && t.get("dark").is_none_or(|d| d.get("shadow-lg").is_none()), "{t}");

    // What cannot be is refused, and nothing is written.
    for args in [["--radius", "huge"], ["--density", "2"], ["--shadows", "deep"]] {
        let refused = highlevel(&dir, &[&["ui", "shape"][..], &args[..]].concat());
        assert_ne!(refused.code, 0, "{args:?}");
    }
    assert_eq!(highlevel(&dir, &["ui", "shape", "--shadows", "flat"]).code, 0);
    assert_eq!(highlevel(&dir, &["apply", "--no-app"]).code, 0);
    let css = fs::read_to_string(dir.join("resources/css/highlevel.css")).unwrap();
    assert!(css.contains("@theme inline {\n    --shadow-2xs: var(--shadow-2xs);") && css.contains("--shadow-sm: 0 0 #0000;"), "{css}");
}

#[test]
fn icons_mark_every_slot_and_follow_what_they_mark() {
    use serde_json::json;
    let dir = project("icons");
    write_bodies(&dir);
    let read = |path: &str| fs::read_to_string(dir.join(path)).unwrap_or_default();
    let icons = || -> serde_json::Value { serde_json::from_str::<serde_json::Value>(&read("highlevel/ui.json")).unwrap()["icons"].clone() };
    let listed = |args: &[&str]| -> Vec<serde_json::Value> { json(&highlevel(&dir, &[&["--json", "ui", "icon"][..], args].concat()))["icons"].as_array().unwrap().clone() };
    let slot = |all: &[serde_json::Value], key: &str| all.iter().find(|s| s["slot"] == key).cloned().unwrap_or_default();

    // Every slot, with the icon set for it or the one the words of its name give.
    let all = listed(&[]);
    assert_eq!(slot(&all, "Order"), json!({ "slot": "Order", "kind": "model", "icon": "Receipt", "own": false, "set": true }));
    assert_eq!(slot(&all, "Product")["icon"], "Package");
    assert_eq!(slot(&all, "Order.pay"), json!({ "slot": "Order.pay", "kind": "endpoint", "icon": "CreditCard", "own": false, "set": false }));
    assert_eq!(slot(&all, "Order.ship_paid")["icon"], "Truck");
    assert_eq!(slot(&all, "Order.status=paid")["icon"], "CircleCheck");
    assert_eq!(slot(&all, "domain:Sales")["icon"], "BadgeDollarSign");
    assert_eq!(slot(&all, "notification:OrderPaid")["icon"], "CircleCheck");
    assert!(listed(&["Order"]).iter().all(|s| s["slot"].as_str().unwrap().starts_with("Order")));
    let text = highlevel(&dir, &["ui", "icon"]);
    assert!(text.out.contains("  Order.pay ") && text.out.contains("CreditCard") && text.out.contains("The standard actions are drawn alike on every model: create Plus"), "{}", text.out);
    assert!(highlevel(&dir, &["ui", "show"]).out.contains("Icons: 4 set, "));

    // A slot that names nothing, a standard action, and an icon lucide does not have are refused, each with the way on.
    let before = read("highlevel/ui.json");
    for (args, said) in [
        (["Order.pya", "Banknote"], "Order has no endpoint `pya`. Did you mean `pay`? Nothing was changed."),
        (["Order.create", "Plus"], "`create` is a standard action, drawn with Plus on every model so that it reads the same everywhere."),
        (["Order.status=payd", "Check"], "Order.status has no value `payd`. Did you mean `paid`?"),
        (["domain:Sale", "Store"], "There is no domain `Sale`. Did you mean `Sales`?"),
        (["Order.pay", "Reciept"], "There is no icon `Reciept`. Did you mean `Receipt`? Nothing was changed."),
    ] {
        let refused = highlevel(&dir, &[&["ui", "icon"][..], &args[..]].concat());
        assert_ne!(refused.code, 0, "{args:?}");
        assert!(refused.err.contains(said), "{}", refused.err);
    }
    assert_eq!(read("highlevel/ui.json"), before);

    // Set, and back to the default.
    let set = highlevel(&dir, &["ui", "icon", "Order.pay", "Banknote"]);
    assert_eq!(set.code, 0, "{}", set.err);
    assert_eq!(icons()["Order.pay"], "Banknote");
    let reset = highlevel(&dir, &["ui", "icon", "Order.pay", "--reset"]);
    assert!(reset.out.contains("Set the icon of Order.pay, back to the default: CreditCard"), "{}", reset.out);
    assert!(icons().get("Order.pay").is_none());

    // An icon of your own: named apart from lucide's, only a picture, drawn in the text's colour.
    let svg = "data:image/svg+xml,%3Csvg xmlns=%22http://www.w3.org/2000/svg%22 viewBox=%220 0 32 16%22%3E%3Cpath d=%22M0 0h32v16z%22 fill=%22%23000%22/%3E%3C/svg%3E";
    let lucides = highlevel(&dir, &["ui", "icon", "--add", "Receipt", "--add-data", svg]);
    assert!(lucides.err.contains("`Receipt` is lucide's") && lucides.err.contains("`ShopReceipt`"), "{}", lucides.err);
    let script = highlevel(&dir, &["ui", "icon", "--add", "Bad", "--add-data", "data:image/svg+xml,%3Csvg xmlns=%22http://www.w3.org/2000/svg%22 viewBox=%220 0 1 1%22%3E%3Cscript%3Ealert(1)%3C/script%3E%3C/svg%3E"]);
    assert!(script.err.contains("holds a script; an icon may only be a picture"), "{}", script.err);
    let added = highlevel(&dir, &["ui", "icon", "--add", "Ledger", "--add-data", svg]);
    assert_eq!(added.code, 0, "{}", added.err);
    assert!(added.out.starts_with("Added the icon Ledger\n  highlevel/icons/Ledger.svg\n"), "{}", added.out);
    assert_eq!(read("highlevel/icons/Ledger.svg"), "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 -8 32 32\" fill=\"currentColor\">\n<path d=\"M0 0h32v16z\" fill=\"currentColor\"/>\n</svg>\n");
    for args in [["Order.status=paid", "Ledger"], ["notification:OrderPaid", "Ledger"]] {
        assert_eq!(highlevel(&dir, &[&["ui", "icon"][..], &args[..]].concat()).code, 0);
    }
    assert_eq!(highlevel(&dir, &["ui", "brand", "--icon", "Ledger"]).code, 0);
    let shown = json(&highlevel(&dir, &["--json", "ui", "show"]));
    assert_eq!(shown["ui"]["icons"]["Order.status=paid"], json!({ "name": "Ledger", "own": true, "set": true }));
    assert_eq!(shown["ui"]["icons"]["Order.pay"], json!({ "name": "CreditCard", "own": false, "set": false }));
    let held = highlevel(&dir, &["ui", "icon", "--remove", "Ledger"]);
    assert!(held.err.contains("The icon Ledger is still drawn: `Order.status=paid`, `notification:OrderPaid` and the brand's mark."), "{}", held.err);
    assert_eq!(highlevel(&dir, &["apply", "--no-app"]).code, 0);
    let own = read("resources/js/components/highlevel/icons.tsx");
    assert!(own.contains("export const Ledger = ownIcon(\n    'Ledger',\n    '0 -8 32 32',\n    { fill: 'currentColor' },"), "{own}");
    assert!(read("resources/js/components/highlevel/brand-mark.tsx").contains("import { Ledger } from './icons';"));
    assert!(read("public/highlevel/favicon.svg").contains("<svg class=\"m\" x=\"6\" y=\"6\" width=\"20\" height=\"20\" viewBox=\"0 -8 32 32\" fill=\"currentColor\">"));
    let nav = read("resources/js/components/highlevel/nav.tsx");
    // Product has no icon set: the word gives it one. A domain's heading has its own.
    assert!(nav.contains("import {\n    BadgeDollarSign,\n    ChartLine,\n    LayoutDashboard,\n    Package,\n    Receipt,\n    Users,\n} from 'lucide-react';") && nav.contains("title: 'Products',\n                href: ProductController.index.url(),\n                icon: Package,"), "{nav}");
    assert!(nav.contains("        label: 'Sales',\n        icon: BadgeDollarSign,\n        items: ["), "{nav}");

    // Renamed with what they mark.
    assert_eq!(highlevel(&dir, &["ui", "icon", "Order.pay", "Banknote"]).code, 0);
    assert_eq!(highlevel(&dir, &["rename", "model", "Order", "Sale"]).code, 0);
    assert_eq!(highlevel(&dir, &["rename", "field", "Sale", "status", "state"]).code, 0);
    assert_eq!(highlevel(&dir, &["rename", "notification", "OrderPaid", "SalePaid"]).code, 0);
    let now = icons();
    for key in ["Sale", "Sale.pay", "Sale.state=paid", "notification:SalePaid"] {
        assert!(now.get(key).is_some(), "{key}: {now}");
    }
    assert!(now.get("Order").is_none() && now.get("Order.status=paid").is_none());

    // Taken out with what they mark, and said.
    let removed = highlevel(&dir, &["remove", "endpoint", "Sale", "pay"]);
    assert!(removed.out.contains("Note: The icon set for `Sale.pay` goes too: it marks nothing now."), "{}", removed.out);
    assert!(icons().get("Sale.pay").is_none());
    assert_eq!(highlevel(&dir, &["add", "field", "Sale", "priority:enum(low,high)=low"]).code, 0);
    assert_eq!(highlevel(&dir, &["ui", "icon", "Sale.priority=high", "Flame"]).code, 0);
    let changed = highlevel(&dir, &["change", "field", "Sale", "priority:enum(low,urgent)=low"]);
    assert!(changed.out.contains("Note: The icon set for `Sale.priority=high` goes too: it marks a value Sale.priority no longer has."), "{}", changed.out);
    assert_eq!(highlevel(&dir, &["ui", "icon", "Sale.priority=urgent", "Flame"]).code, 0);
    let gone = highlevel(&dir, &["remove", "field", "Sale", "priority"]);
    assert!(gone.out.contains("The icon set for `Sale.priority=urgent` goes too"), "{}{}", gone.out, gone.err);

    // The check holds every key to what the app has.
    let mut entry: serde_json::Value = serde_json::from_str(&read("highlevel/ui.json")).unwrap();
    entry["icons"]["Sale.state=payd"] = json!("Check");
    fs::write(dir.join("highlevel/ui.json"), serde_json::to_string_pretty(&entry).unwrap()).unwrap();
    let checked = highlevel(&dir, &["check"]);
    assert!(checked.err.contains("unknown value of Sale.state `payd`") && checked.err.contains("did you mean `paid`?"), "{}", checked.err);
    entry["icons"].as_object_mut().unwrap().remove("Sale.state=payd");
    fs::write(dir.join("highlevel/ui.json"), serde_json::to_string_pretty(&entry).unwrap()).unwrap();

    // Over MCP, the same.
    let r = over_mcp(
        &dir,
        "2025-06-18",
        &[
            ("ui_icon", json!({ "slot": "domain:Sales", "icon": "Store" })),
            ("ui_icon", json!({ "add": "Stall", "data": svg })),
            ("ui_icon", json!({})),
        ],
    );
    assert_eq!(r[1]["isError"], false, "{}", r[1]);
    assert_eq!(r[2]["isError"], false, "{}", r[2]);
    let listed = r[3]["structuredContent"]["icons"].as_array().unwrap();
    assert!(listed.iter().any(|s| s["slot"] == "domain:Sales" && s["icon"] == "Store" && s["set"] == true), "{}", r[3]);
    assert_eq!(icons()["domain:Sales"], "Store");
    assert!(dir.join("highlevel/icons/Stall.svg").exists());

    // Unused, it goes; the file of them with the last.
    for key in ["Sale.state=paid", "notification:SalePaid"] {
        assert_eq!(highlevel(&dir, &["ui", "icon", key, "--reset"]).code, 0);
    }
    assert_eq!(highlevel(&dir, &["ui", "brand", "--letters", "S"]).code, 0);
    for name in ["Ledger", "Stall"] {
        let out = highlevel(&dir, &["ui", "icon", "--remove", name]);
        assert_eq!(out.code, 0, "{}", out.err);
    }
    assert!(!dir.join("highlevel/icons").exists());
    // (The model renamed above moves its endpoints, which clients would notice.)
    let applied = highlevel(&dir, &["apply", "--no-app", "--allow-breaking"]);
    assert_eq!(applied.code, 0, "{}", applied.err);
    assert!(!dir.join("resources/js/components/highlevel/icons.tsx").exists());
}

#[test]
fn your_classes_follow_a_rename_and_older_apps_move_in() {
    let dir = project("yours");
    assert_eq!(highlevel(&dir, &["apply", "--no-app"]).code, 0);
    let read = |path: &str| fs::read_to_string(dir.join(path)).unwrap();

    // A model renamed takes the developer's changes along; a class nobody
    // changed is written again under the new name.
    let yours = read("app/Domains/Sales/Models/Order.php");
    let scope = "    public function scopeRecent($query)\n    {\n        return $query->latest();\n    }\n";
    fs::write(dir.join("app/Domains/Sales/Models/Order.php"), yours.replace("    //\n", scope)).unwrap();
    assert_eq!(highlevel(&dir, &["rename", "model", "Order", "Purchase"]).code, 0);
    let plan = highlevel(&dir, &["plan"]);
    assert!(plan.out.contains("+ app/Domains/Sales/Models/Purchase.php   (yours, carried over from app/Domains/Sales/Models/Order.php with your changes)"), "{}", plan.out);
    assert!(plan.out.contains("- app/Domains/Sales/Models/Order.php   (moved to app/Domains/Sales/Models/Purchase.php, with your changes)"), "{}", plan.out);
    assert!(plan.out.contains("- app/Domains/Sales/Policies/OrderPolicy.php   (yours, but never changed; it goes with its entry)"), "{}", plan.out);
    let applied = highlevel(&dir, &["apply", "--no-app", "--allow-breaking"]);
    assert_eq!(applied.code, 0, "{}", applied.err);
    let purchase = read("app/Domains/Sales/Models/Purchase.php");
    assert!(purchase.contains("use App\\Highlevel\\Generated\\Domains\\Sales\\Models\\Purchase as Generated;"), "{purchase}");
    assert!(purchase.contains("class Purchase extends Generated\n{\n") && purchase.contains(scope), "{purchase}");
    assert!(!dir.join("app/Domains/Sales/Models/Order.php").exists());
    assert!(!dir.join("app/Highlevel/Generated/Domains/Sales/Models/Order.php").exists());
    assert!(read("app/Domains/Sales/Policies/PurchasePolicy.php").contains("class PurchasePolicy extends Generated\n{\n    //\n}"));
    // The carried class is the developer's, changed: the next apply leaves it be.
    assert_eq!(json(&highlevel(&dir, &["status", "--json"]))["escaped"], serde_json::json!([]));
    let again = json(&highlevel(&dir, &["plan", "--json"]));
    assert_eq!(again["summary"]["create"].as_u64().unwrap() + again["summary"]["update"].as_u64().unwrap(), 0, "{again}");

    // An app generated before the split held one class per model, written on
    // every apply. Untouched, it becomes the developer's class; edited by hand,
    // apply stops, since the edit cannot be told apart from what was generated.
    let manifest_path = dir.join("highlevel/state/files.json");
    let mut manifest: serde_json::Value = serde_json::from_str(&fs::read_to_string(&manifest_path).unwrap()).unwrap();
    let base = "app/Highlevel/Generated/Domains/Sales/Models/Customer.php";
    let old = "app/Domains/Sales/Models/Customer.php";
    manifest["files"][old] = serde_json::json!({ "hash": manifest["files"][base]["hash"], "from": "models/Customer" });
    fs::write(&manifest_path, serde_json::to_string_pretty(&manifest).unwrap()).unwrap();
    fs::write(dir.join(old), read(base)).unwrap();
    let plan = highlevel(&dir, &["plan"]);
    assert!(plan.out.contains(&format!("~ {old}   (yours from now on: what is generated moves to a class it extends)")), "{}", plan.out);
    fs::write(dir.join(old), format!("{}// an edit\n", read(base))).unwrap();
    let refused = highlevel(&dir, &["apply", "--no-app"]);
    assert_eq!(refused.code, 1);
    assert!(refused.err.contains(&format!("! {old}   (escaped")), "{}", refused.err);
    fs::write(dir.join(old), read(base)).unwrap();
    assert_eq!(highlevel(&dir, &["apply", "--no-app"]).code, 0);
    assert!(read(old).contains("class Customer extends Generated\n{\n    //\n}"));
    let manifest: serde_json::Value = serde_json::from_str(&fs::read_to_string(&manifest_path).unwrap()).unwrap();
    assert_eq!(manifest["files"][old]["owned"], true);
}

#[test]
fn a_page_draws_a_component_of_your_own() {
    let dir = project("custom-block");
    let page = dir.join("highlevel/pages/Overview.json");
    let mut entry: serde_json::Value = serde_json::from_str(&fs::read_to_string(&page).unwrap()).unwrap();
    let blocks = entry["blocks"].as_array_mut().unwrap();
    blocks.insert(1, serde_json::json!({ "type": "custom", "component": "RevenueMap", "props": { "region": "emea", "zoom": 3 } }));
    blocks.push(serde_json::json!({ "type": "grid", "blocks": [{ "type": "custom", "component": "RevenueMap", "props": { "region": "apac", "legend": true } }] }));
    fs::write(&page, serde_json::to_string_pretty(&entry).unwrap()).unwrap();
    let applied = highlevel(&dir, &["apply", "--no-app"]);
    assert_eq!(applied.code, 0, "{}", applied.err);

    // The page imports it and hands it to the blocks that name it.
    let tsx = fs::read_to_string(dir.join("resources/js/pages/highlevel/pages/overview.tsx")).unwrap();
    assert!(tsx.contains("import RevenueMap from '@/components/custom/RevenueMap';"), "{tsx}");
    assert!(tsx.contains("custom={{ RevenueMap }}"), "{tsx}");
    assert!(tsx.contains("component: 'RevenueMap',\n        props: { region: 'emea', zoom: 3 },"), "{tsx}");

    // The component is written once, typed by every block's props, and is the developer's.
    let path = dir.join("resources/js/components/custom/RevenueMap.tsx");
    let stub = fs::read_to_string(&path).unwrap();
    assert!(stub.starts_with("// Yours. Highlevel wrote this file once and does not write it again."), "{stub}");
    assert!(stub.contains("type Props = {\n    legend?: boolean;\n    region?: string;\n    zoom?: number;\n};"), "{stub}");
    assert!(stub.contains("export default function RevenueMap(props: Props) {"), "{stub}");
    let files: serde_json::Value = serde_json::from_str(&fs::read_to_string(dir.join("highlevel/state/files.json")).unwrap()).unwrap();
    assert_eq!(files["files"]["resources/js/components/custom/RevenueMap.tsx"]["owned"], true);
    let written = "export default function RevenueMap() {\n    return <div>A map</div>;\n}\n";
    fs::write(&path, written).unwrap();
    let mut entry: serde_json::Value = serde_json::from_str(&fs::read_to_string(&page).unwrap()).unwrap();
    entry["blocks"][1]["props"]["zoom"] = serde_json::json!(4);
    fs::write(&page, serde_json::to_string_pretty(&entry).unwrap()).unwrap();
    assert_eq!(highlevel(&dir, &["apply", "--no-app"]).code, 0);
    assert_eq!(fs::read_to_string(&path).unwrap(), written);
    assert_eq!(json(&highlevel(&dir, &["status", "--json"]))["escaped"], serde_json::json!([]));

    // Once no block names it, a component the developer wrote stays until they say.
    let mut entry: serde_json::Value = serde_json::from_str(&fs::read_to_string(&page).unwrap()).unwrap();
    let blocks = entry["blocks"].as_array_mut().unwrap();
    blocks.remove(1);
    blocks.pop();
    fs::write(&page, serde_json::to_string_pretty(&entry).unwrap()).unwrap();
    let kept = highlevel(&dir, &["apply", "--no-app"]);
    assert_eq!(kept.code, 1);
    assert!(kept.err.contains("! resources/js/components/custom/RevenueMap.tsx   (yours and changed, but nothing generated uses it any more"), "{}", kept.err);

    // A component's name is its file's, and cannot be one the page's imports go by.
    let mut entry: serde_json::Value = serde_json::from_str(&fs::read_to_string(&page).unwrap()).unwrap();
    entry["blocks"].as_array_mut().unwrap().push(serde_json::json!({ "type": "custom", "component": "OverviewPage" }));
    entry["blocks"].as_array_mut().unwrap().push(serde_json::json!({ "type": "custom", "component": "revenue-map", "props": ["a"] }));
    fs::write(&page, serde_json::to_string_pretty(&entry).unwrap()).unwrap();
    let checked = highlevel(&dir, &["check"]);
    assert_eq!(checked.code, 1);
    for said in [
        "`OverviewPage` is a name the page's own imports go by",
        "`revenue-map` cannot name a component",
        "`props` takes an object, not a list",
    ] {
        assert!(checked.err.contains(said) || checked.out.contains(said), "{said}: {}{}", checked.out, checked.err);
    }
}

#[test]
fn apply_sums_up_and_a_refusal_names_every_way_on() {
    let dir = project("ways_on");
    write_bodies(&dir);
    let read = |path: &str| fs::read_to_string(dir.join(path)).unwrap();

    // By default apply sums up what it did; --verbose lists every file.
    let first = highlevel(&dir, &["apply", "--no-app"]);
    assert_eq!(first.code, 0, "{}", first.err);
    assert!(first.out.starts_with("Applied for shop (php): ") && first.out.contains(" files created, 0 unchanged.\n"), "{}", first.out);
    assert!(first.out.contains("\nSchema, batch 1: add column users.role; create table customers; ") && first.out.contains("\nAPI: 31 changes.\n"), "{}", first.out);
    assert!(first.out.contains("(`highlevel apply --verbose` lists every file.)\n") && !first.out.contains("  + app/"), "{}", first.out);
    assert_eq!(highlevel(&dir, &["add", "field", "Order", "gift:boolean=false"]).code, 0);
    let verbose = highlevel(&dir, &["apply", "--verbose"]);
    assert_eq!(verbose.code, 0, "{}", verbose.err);
    assert!(verbose.out.starts_with("Plan for shop (php)\n") && verbose.out.contains("  + database/migrations/2026_01_01_000002_highlevel_batch_2.php\n"), "{}", verbose.out);
    assert!(verbose.out.contains("\nSchema, batch 2 (`php artisan migrate` runs it):\n  add column orders.gift\n") && verbose.out.contains("\nApplied.\n"), "{}", verbose.out);
    assert!(highlevel(&dir, &["apply"]).out.starts_with("Nothing to do. The generated code matches the app's entries.\n"));

    // A generated file edited by hand: apply stops, says what is in the way
    // and every way on; `diff <file>` shows the edit.
    let base = "app/Highlevel/Generated/Domains/Sales/Models/Order.php";
    let generated = read(base);
    let edited = generated.replacen("\nabstract class Order extends Model\n{\n", "\nabstract class Order extends Model\n{\n    // mine\n", 1);
    assert_ne!(edited, generated);
    fs::write(dir.join(base), &edited).unwrap();
    let refused = highlevel(&dir, &["apply"]);
    assert_eq!(refused.code, 1);
    let ways = format!(
        "`highlevel diff {base}` shows the change by hand. Then one of:\n  - move the change where Highlevel does not write, into app/Domains/Sales/Models/Order.php, the class of yours over {base}; or into the entries or a native function, and apply again;\n  - eject the file, to keep it as it is and write it yourself from now on: `highlevel eject {base} --base` (a generated base, which then no longer follows the entries);\n  - overwrite the change with what Highlevel writes: `highlevel apply --force`."
    );
    let said = format!(
        "error: 1 file changed by hand stands in the way (marked `!`):\n  ! {base}   (escaped: edited by hand since it was generated)\n{ways}\nNothing was changed.\n(`highlevel plan` shows the whole plan.)\n"
    );
    assert_eq!(refused.err, said);
    // `status` names the same ways on, in the same words, and so does its JSON.
    let status = highlevel(&dir, &["status"]);
    let indented: String = ways.lines().map(|line| format!("  {line}\n")).collect();
    let shown = format!("\nEscaped (edited by hand since they were generated)\n  ! {base}\n  `apply` stops at this file. {}\n", indented.trim());
    assert!(status.out.contains(&shown), "{}", status.out);
    let as_json = json(&highlevel(&dir, &["--json", "status"]));
    assert_eq!(as_json["escaped_help"], format!("`apply` stops at this file. {ways}"), "{as_json}");
    // An agent is told each way on as the tool call that takes it.
    let told = over_mcp(&dir, "2025-06-18", &[("status", serde_json::json!({}))]);
    let help = told[1]["structuredContent"]["escaped_help"].as_str().unwrap_or_default().to_string();
    assert!(help.contains(&format!("`diff {{\"file\": \"{base}\"}}` shows the change by hand")), "{help}");
    assert!(help.contains(&format!("`eject {{\"target\": \"{base}\", \"base\": true}}` (a generated base")), "{help}");
    assert!(help.contains("`highlevel apply --force`") && !help.contains("`highlevel diff") && !help.contains("`highlevel eject"), "{help}");
    let text = told[1]["content"][0]["text"].as_str().unwrap_or_default();
    assert!(text.contains(&format!("Edited by hand since they were generated: {base}.\n{help}")), "{text}");
    let diff = highlevel(&dir, &["diff", base]);
    assert_eq!(diff.code, 0, "{}", diff.err);
    assert!(diff.out.starts_with(&format!("--- {base}   (as Highlevel last wrote it)\n+++ {base}   (as it is)\n@@ -")), "{}", diff.out);
    assert!(diff.out.contains("\n abstract class Order extends Model\n {\n+    // mine\n"), "{}", diff.out);
    assert!(diff.out.contains("\n`apply` stops at this file until one of:\n") && diff.out.contains("`highlevel eject "), "{}", diff.out);
    let as_json = json(&highlevel(&dir, &["--json", "diff", base]));
    assert_eq!((as_json["same"].as_bool(), as_json["escaped"].as_bool()), (Some(false), Some(true)), "{as_json}");
    assert_eq!((as_json["against"].as_str(), as_json["pending"].as_bool()), (Some("last"), Some(false)), "{as_json}");
    assert!(as_json["diff"].as_array().unwrap().iter().any(|l| l == "+    // mine"), "{as_json}");
    let routes = "routes/highlevel/api_v1.php";
    assert_eq!(highlevel(&dir, &["diff", routes]).out, format!("{routes} is as Highlevel last wrote it.\n"));
    // With a change to the entries waiting, the hand edit is still all that is shown;
    // `--next` compares with what the next apply would write, the change included.
    assert_eq!(highlevel(&dir, &["add", "field", "Order", "wrap:boolean=false"]).code, 0);
    let diff = highlevel(&dir, &["diff", base]);
    let hunks: Vec<&str> = diff.out.lines().filter(|l| (l.starts_with('+') || l.starts_with('-')) && !l.starts_with("+++") && !l.starts_with("---")).collect();
    assert_eq!(hunks, ["+    // mine"], "{}", diff.out);
    assert!(diff.out.contains(&format!("\nChanges to the entries not yet applied change {base} too: `highlevel diff {base} --next` compares it with what Highlevel would write now.\n")), "{}", diff.out);
    let next = highlevel(&dir, &["diff", base, "--next"]);
    assert!(next.out.starts_with(&format!("--- {base}   (as Highlevel would write it now, with changes to the entries not yet applied)\n")), "{}", next.out);
    assert!(next.out.contains("+    // mine\n") && next.out.contains("wrap"), "{}", next.out);
    assert_eq!(highlevel(&dir, &["remove", "field", "Order", "wrap"]).code, 0);
    let unknown = highlevel(&dir, &["diff", "app/Nope.php"]);
    assert!(unknown.code == 1 && unknown.err.contains("`app/Nope.php` is not a file Highlevel writes in php"), "{}", unknown.err);
    fs::write(dir.join(base), &generated).unwrap();

    // A change that loses data and breaks clients: each listed on a line of its own.
    assert_eq!(highlevel(&dir, &["remove", "field", "Order", "gift"]).code, 0);
    let losing = highlevel(&dir, &["apply"]);
    assert_eq!(losing.code, 1);
    assert!(losing.err.starts_with("error: this would lose data:\n  drop column orders.gift\nPass --allow-destructive to go ahead.\nerror: this would break clients of the API as it was last applied:\n  "), "{}", losing.err);
    let broken = losing.err.split("as it was last applied:\n").nth(1).unwrap();
    assert!(broken.lines().take_while(|l| l.starts_with("  ")).count() > 1, "{}", losing.err);
    assert!(losing.err.contains("\nPass --allow-breaking to go ahead.\nNothing was changed.\n"), "{}", losing.err);

    // Under `dev`, which a flag cannot reach, it says where to consent.
    let dev = [("HIGHLEVEL_DEV_CONSOLE", "http://127.0.0.1:7878"), ("HIGHLEVEL_DEV_MIGRATES", "1")];
    let under_dev = highlevel_with(&dir, &["apply", "--allow-stubs", "--allow-breaking"], &dev);
    assert_eq!(under_dev.code, 1);
    assert!(
        under_dev.err.contains("error: this would lose data:\n  drop column orders.gift\n`highlevel dev` asks first. To go ahead, in the console's Review (http://127.0.0.1:7878), tick \"Drop the tables and columns listed, and the data in them\" and press Apply, which migrates the database too; or run `highlevel apply --allow-destructive`, then `php artisan migrate`, in another terminal. Or restart dev with --allow-destructive to allow it as you go.\n"),
        "{}",
        under_dev.err
    );
    let applied = highlevel_with(&dir, &["apply", "--allow-stubs", "--allow-breaking", "--allow-destructive"], &dev);
    assert_eq!(applied.code, 0, "{}", applied.err);
    assert!(applied.out.contains("\nSchema, batch 3: drop column orders.gift (loses data).\n") && !applied.out.contains("--verbose"), "{}", applied.out);
}

#[test]
fn page_show_says_each_blocks_props_with_the_defaults_filled_in() {
    let dir = project("page_show");
    let shown = highlevel(&dir, &["page", "show", "Overview"]);
    assert_eq!(shown.code, 0, "{}", shown.err);
    // Under each block, its props as `change block` takes them, the defaults among them.
    let revenue = "    stat       revenue        Revenue of Order  [reads records]\n               format=money  measure=sum:total  range=page  date=created_at  poll=null\n               where='{\"status\":{\"in\":[\"paid\",\"shipped\"]}}'  compare=true  trend=true  up=good\n";
    assert!(shown.out.contains(revenue), "{}", shown.out);
    assert!(shown.out.contains("  header     header         Overview\n             description=\"How the shop is doing: "), "{}", shown.out);
    assert!(shown.out.contains("  grid       grid           \n             columns=4\n    stat "), "{}", shown.out);
}

#[test]
fn ejected_files_are_left_alone_and_leaving_takes_everything() {
    let dir = project("eject");
    assert_eq!(highlevel(&dir, &["apply", "--no-app"]).code, 0);
    let read = |path: &str| fs::read_to_string(dir.join(path)).unwrap();

    // One file: its header goes, and Highlevel stops writing it.
    let routes = "routes/highlevel/api_v1.php";
    let ejected = highlevel(&dir, &["eject", routes]);
    assert_eq!(ejected.code, 0, "{}", ejected.err);
    assert!(read(routes).starts_with("<?php\n\nuse "), "{}", read(routes));
    fs::write(dir.join(routes), format!("{}// mine\n", read(routes))).unwrap();
    assert_eq!(json(&highlevel(&dir, &["status", "--json"]))["escaped"], serde_json::json!([]));

    // An entry: every file written from it. The class of yours over the
    // model is yours already, and the generated base it extends, which keeps
    // it in step with the entries, is taken only when asked for.
    let own = "app/Domains/Sales/Models/Customer.php";
    let base = "app/Highlevel/Generated/Domains/Sales/Models/Customer.php";
    let factory = "database/factories/Domains/Sales/CustomerFactory.php";
    let refused = highlevel(&dir, &["eject", "models/Customer"]);
    assert_eq!(refused.code, 1, "{}", refused.out);
    assert!(refused.err.contains(&format!("error: {own} is yours already: Highlevel wrote it once and never writes it again")), "{}", refused.err);
    assert!(refused.err.contains(&format!("\n{base} is the generated base it extends")), "{}", refused.err);
    assert!(refused.err.ends_with(&format!("Pass --base to eject the base all the same. To eject only the other files, name them: highlevel eject {factory}.\nNothing was changed.\n")), "{}", refused.err);
    assert!(read(base).contains("Generated by Highlevel"));
    let entry = json(&highlevel(&dir, &["--json", "eject", "models/Customer", "--base"]));
    assert_eq!(entry["ejected"], serde_json::json!([base, factory]), "{entry}");
    assert_eq!(entry["yours"], serde_json::json!([own]), "{entry}");
    let mine = highlevel(&dir, &["eject", own]);
    assert_eq!(mine.code, 0, "{}", mine.err);
    assert!(mine.out.contains(&format!("{own} is yours already")) && mine.out.ends_with("Nothing to eject.\n"), "{}", mine.out);
    let before = read(base);

    // A change Highlevel would make to an ejected file is news, once, and nothing is written.
    assert_eq!(highlevel(&dir, &["add", "field", "Customer", "vip:boolean=false"]).code, 0);
    let plan = highlevel(&dir, &["plan"]);
    assert!(plan.out.contains(&format!("· {base}   (ejected; Highlevel would write it differently now, and leaves it as it is)")), "{}", plan.out);
    assert!(!plan.out.contains(&format!("· {routes}")), "{}", plan.out);
    // The table changes under them: said at the end of the plan, and of apply.
    let warning = format!("Warning: the table customers changes, but files of Customer are ejected, so Highlevel leaves them as they are: {base}, {factory}. Change them to match by hand, or the app may reach for a column that is gone.\n");
    assert!(plan.out.ends_with(&warning), "{}", plan.out);
    let applied = highlevel(&dir, &["apply", "--no-app"]);
    assert_eq!(applied.code, 0);
    assert!(applied.out.contains(&warning), "{}", applied.out);
    assert_eq!(read(base), before);
    assert!(read(routes).ends_with("// mine\n"));
    assert!(!highlevel(&dir, &["plan"]).out.contains("·"));
    let status = json(&highlevel(&dir, &["status", "--json"]));
    assert_eq!(status["ejected"].as_array().map(Vec::len), Some(3), "{status}");
    assert!(status["yours"].as_array().unwrap().iter().any(|p| p == own), "{status}");

    // A rename or a removal says which ejected files name what it changes, as it does of native bodies.
    let renamed = highlevel(&dir, &["rename", "field", "Customer", "name", "full_name"]);
    assert_eq!(renamed.code, 0, "{}", renamed.err);
    for path in [base, factory] {
        assert!(renamed.out.contains(&format!("Note: {path} is ejected and names `name`: Highlevel no longer writes it, so this change does not reach it; change it there yourself.\n")), "{}", renamed.out);
    }
    assert!(!renamed.out.contains(routes), "{}", renamed.out);

    // What cannot be ejected says why.
    let migration = highlevel(&dir, &["eject", "database/migrations/2026_01_01_000001_highlevel_batch_1.php"]);
    assert_eq!(migration.code, 1);
    assert!(migration.err.contains("is a migration"), "{}", migration.err);
    let unknown = highlevel(&dir, &["eject", "Customer"]);
    assert!(unknown.err.contains("controllers/v1/CustomerController"), "{}", unknown.err);
    assert!(highlevel(&dir, &["eject", routes]).err.contains("ejected already"));

    // Leaving takes consent, then every header and the state.
    let asked = highlevel(&dir, &["eject", "--all"]);
    assert_eq!(asked.code, 1);
    assert!(asked.err.contains("Pass --yes"), "{}", asked.err);
    assert!(dir.join("highlevel/state").exists());
    let left = highlevel(&dir, &["eject", "--all", "--yes"]);
    assert_eq!(left.code, 0, "{}", left.err);
    assert!(!dir.join("highlevel/state").exists());
    assert!(dir.join("highlevel/native").exists() && dir.join("highlevel/domains").exists());
    let order = read("app/Highlevel/Generated/Domains/Sales/Models/Order.php");
    assert!(!order.contains("Generated by Highlevel") && order.starts_with("<?php\n\nnamespace "), "{order}");
}

/// What `plan` refuses about the applied schema is refused when the change
/// is made, by `check` and by every way of changing the entries, in the words
/// `plan` uses.
#[test]
fn what_plan_would_refuse_is_refused_when_it_is_made() {
    use std::io::Write;
    use std::process::Stdio;
    let dir = project("refused-early");
    write_bodies(&dir);
    assert_eq!(highlevel(&dir, &["apply", "--no-app"]).code, 0);
    let file = "highlevel/domains/analytics/models/PageView.json";
    let applied = fs::read_to_string(dir.join(file)).unwrap();
    let said = "new field `page_views.referrer` is required but has no default, so existing rows would have no value. Make it optional or give it a default.";

    // A field added on the command line, or written whole, is refused and nothing is written.
    let added = highlevel(&dir, &["add", "field", "PageView", "referrer:text"]);
    assert_eq!(added.code, 1);
    assert!(added.err.contains(said), "{}", added.err);
    assert!(added.err.contains(&format!("--> {file}: PageView: fields.referrer")), "{}", added.err);
    // The way on is the same `add` made optional, or given a default: the field is not there to change.
    assert!(added.err.contains("`highlevel add field PageView referrer:text?`") && added.err.contains("`highlevel add field PageView referrer:text=<value>`"), "{}", added.err);
    assert!(!added.err.contains("change field"), "{}", added.err);
    let required = applied.replace(
        "{\"name\": \"customer\", \"type\": \"belongs_to\", \"model\": \"Customer\", \"optional\": true}",
        "{\"name\": \"customer\", \"type\": \"belongs_to\", \"model\": \"Customer\", \"optional\": true},\n    {\"name\": \"referrer\", \"type\": \"text\"}",
    );
    assert_ne!(required, applied);
    let written = highlevel(&dir, &["write", file, "--content", &required]);
    assert_eq!(written.code, 1);
    assert!(written.err.contains(said), "{}", written.err);
    assert!(written.err.contains("`highlevel add field PageView referrer:text?`"), "{}", written.err);
    assert_eq!(fs::read_to_string(dir.join(file)).unwrap(), applied);

    // The same field written by hand: `check`, `plan` and `apply` refuse it alike, with its place.
    fs::write(dir.join(file), &required).unwrap();
    for command in ["check", "plan", "apply"] {
        let run = highlevel(&dir, &[command]);
        assert_eq!(run.code, 1, "{command}");
        assert!(run.err.contains(&format!("error[schema]: {said}\n  --> {file}: PageView: fields.referrer")), "{command}: {}", run.err);
    }
    let checked = json(&highlevel(&dir, &["--json", "check"]));
    assert_eq!(checked["diagnostics"][0]["code"], "schema");
    assert_eq!(checked["diagnostics"][0]["message"], said);
    assert_eq!(checked["diagnostics"][0]["at"], "PageView: fields.referrer");
    // `status` says why there is no plan, which the console shows.
    let status = json(&highlevel(&dir, &["--json", "status"]));
    assert_eq!(status["pending"], serde_json::Value::Null);
    assert_eq!(status["plan_errors"][0]["message"], said);
    assert!(highlevel(&dir, &["status"]).out.contains(said));
    // An edit that puts it right is let through.
    let fixed = highlevel(&dir, &["change", "field", "PageView", "referrer:text?"]);
    assert_eq!(fixed.code, 0, "{}", fixed.err);
    assert_eq!(highlevel(&dir, &["check"]).code, 0);
    assert_eq!(highlevel(&dir, &["remove", "field", "PageView", "referrer"]).code, 0);

    // The other changes the applied schema cannot take.
    let now_required = highlevel(&dir, &["change", "field", "PageView", "customer:Customer"]);
    assert!(now_required.err.contains("`page_views.customer_id` is now required but has no default"), "{}", now_required.err);
    assert!(now_required.err.contains("keep it optional, `highlevel change field PageView customer:Customer?`"), "{}", now_required.err);
    let pointed = highlevel(&dir, &["change", "field", "PageView", "customer:Product?"]);
    assert!(pointed.err.contains("`page_views.customer_id` changed what it relates to"), "{}", pointed.err);
    let moved = highlevel(&dir, &["write", file, "--content", &applied.replace("  \"connection\": \"analytics\",\n", "")]);
    assert!(moved.err.contains("`page_views` moved to another database connection"), "{}", moved.err);
    assert!(moved.err.contains("PageView: connection"), "{}", moved.err);
    assert_eq!(fs::read_to_string(dir.join(file)).unwrap(), applied);

    // An agent's tool is refused the same way.
    let mut server = Command::new(env!("CARGO_BIN_EXE_highlevel"))
        .arg("-C")
        .arg(&dir)
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let mut stdin = server.stdin.take().unwrap();
        writeln!(stdin, r#"{{"jsonrpc":"2.0","id":1,"method":"initialize","params":{{"protocolVersion":"2025-06-18","capabilities":{{}},"clientInfo":{{"name":"test","version":"1"}}}}}}"#).unwrap();
        let call = serde_json::json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": "add_field", "arguments": { "model": "PageView", "field": "referrer:text" } } });
        writeln!(stdin, "{call}").unwrap();
    }
    let output = server.wait_with_output().unwrap();
    let replies: Vec<serde_json::Value> = String::from_utf8_lossy(&output.stdout).lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    let tool = &replies.iter().find(|r| r["id"] == 2).unwrap()["result"];
    assert_eq!(tool["isError"], true, "{tool}");
    assert!(tool.to_string().contains("is required but has no default"), "{tool}");
    // Its way on is the same tool again, in tool terms.
    let text = tool["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("add_field") && text.contains("referrer:text?") && !text.contains("change_field"), "{text}");
    assert_eq!(fs::read_to_string(dir.join(file)).unwrap(), applied);

    // A state that cannot be planned on is a problem `check` reports, and `state --repair` still mends it.
    let schema = dir.join("highlevel/state/schema.json");
    let kept = fs::read_to_string(&schema).unwrap();
    fs::write(&schema, kept.replace("\"page_views\"", "\"page_viewz\"")).unwrap();
    let broken = highlevel(&dir, &["check"]);
    assert_eq!(broken.code, 1);
    assert!(broken.err.contains("error[state]: highlevel/state/schema.json cannot be trusted"), "{}", broken.err);
    assert_eq!(highlevel(&dir, &["state", "--repair"]).code, 0);
    assert_eq!(highlevel(&dir, &["check"]).code, 0);
}

/// A refusal names the command that gets past it, and never a file that a
/// refused change did not write.
#[test]
fn refusals_name_the_way_out() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("ways-out");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let ok = |args: &[&str]| {
        let run = highlevel(&dir, args);
        assert_eq!(run.code, 0, "{args:?}: {}", run.err);
        run
    };
    let refused = |args: &[&str]| {
        let run = highlevel(&dir, args);
        assert_eq!(run.code, 1, "{args:?}: {}", run.out);
        run.err
    };
    // What `init` suggests, as it says it, works: the policy covers what `add resource` exposes.
    let init = ok(&["init", "--name", "shop"]).out;
    // The pages are suggested too; they are not what this test is about.
    assert!(init.contains("highlevel add ui"), "{init}");
    let suggested: Vec<&str> = init.lines().map(str::trim).filter(|l| l.starts_with("highlevel add ") && !l.starts_with("highlevel add ui")).collect();
    assert_eq!(suggested.len(), 3, "{init}");
    // Each is run as a shell reads it when it is pasted, quotes and all.
    let binary = format!("'{}'", env!("CARGO_BIN_EXE_highlevel"));
    for line in &suggested {
        let run = Command::new("sh").arg("-c").arg(line.replacen("highlevel", &binary, 1)).current_dir(&dir).output().unwrap();
        assert!(run.status.success(), "{line}: {}", String::from_utf8_lossy(&run.stderr));
    }
    ok(&["remove", "resource", "Order"]);

    // A resource whose policy misses an operation says how to leave it out, or allow it.
    ok(&["remove", "policy", "Order", "delete"]);
    let resource = refused(&["add", "resource", "Order"]);
    assert!(resource.contains("`highlevel add resource Order --only list,show,create,update`"), "{resource}");
    assert!(resource.contains("`highlevel add policy Order delete=role:admin`"), "{resource}");
    assert!(!resource.contains("rules`"), "{resource}");
    ok(&["add", "resource", "Order", "--only", "list,show,create,update"]);

    // A rule for an endpoint that is not there, and an endpoint nobody may call, both point at `--allow`.
    ok(&["add", "action", "ArchiveOrder", "--param", "order:Order", "--returns", "Order", "--do", r#"{"return": "$order"}"#]);
    let policy = refused(&["add", "policy", "Order", "archive=role:admin"]);
    assert!(policy.contains("`highlevel add endpoint Order archive <Action> --allow role:admin`"), "{policy}");
    assert!(refused(&["add", "policy", "Order", "delet=role:admin"]).contains("Did you mean `delete`?"));
    let endpoint = refused(&["add", "endpoint", "Order", "archive", "ArchiveOrder"]);
    assert!(endpoint.contains("`highlevel add endpoint Order archive ArchiveOrder --allow role:admin`"), "{endpoint}");
    ok(&["add", "endpoint", "Order", "archive", "ArchiveOrder", "--allow", "role:admin"]);

    // Near names are offered: a field's type, a standard function, and a model to make.
    let typed = refused(&["add", "field", "Order", "note:txt"]);
    assert!(typed.contains("did you mean `text`?"), "{typed}");
    let related = refused(&["add", "field", "Order", "shipper:Shipper"]);
    assert!(related.contains("`highlevel add model Shipper name:text` makes it"), "{related}");
    let slug = refused(&["add", "action", "Slug", "--param", "order:Order", "--do", r#"{"call": "str.slugify", "args": ["$order.status"]}"#]);
    assert!(slug.contains("did you mean `str.slug`?"), "{slug}");
    let unequal = refused(&["add", "action", "Pick", "--param", "order:Order", "--do", r#"{"call": "log.info", "args": ["x"], "when": {"call": "is.not_equal", "args": ["$order.status", "draft"]}}"#]);
    assert!(unequal.contains("put `is.equal` inside `is.not`"), "{unequal}");
    // A condition written as an expression is refused with the same test as calls, and nothing more.
    let when = refused(&["add", "action", "Pick", "--param", "order:Order", "--do", r#"{"call": "log.info", "args": ["x"], "when": "$order.status != 'draft'"}"#]);
    assert!(
        when.contains(r#"`"when": {"call": "is.not", "args": [{"call": "is.equal", "args": ["$order.status", "draft"]}]}`"#),
        "{when}"
    );
    assert!(when.contains("1 problem found"), "{when}");

    // A refused change wrote nothing, so the file it would have made is not named.
    let model = refused(&["add", "model", "Foo", "x:txt"]);
    assert!(model.contains("--> Foo: fields.x\n"), "{model}");
    assert!(!model.contains("highlevel/models/Foo.json"), "{model}");
    assert!(!dir.join("highlevel/models/Foo.json").exists());

    // A file that is not JSON says what was found there, and `status` still shows what it can.
    let order = dir.join("highlevel/models/Order.json");
    let text = fs::read_to_string(&order).unwrap();
    fs::write(&order, text.replacen("},", "},,", 1)).unwrap();
    let checked = refused(&["check"]);
    assert!(checked.contains("this is not valid JSON: a comma where a value was expected"), "{checked}");
    let status = highlevel(&dir, &["status"]);
    assert_eq!(status.code, 1);
    assert!(status.out.contains("shop (Highlevel") && status.out.contains("(1 could not be read)"), "{}", status.out);
    assert!(status.out.contains("a comma where a value was expected"), "{}", status.out);
    assert!(status.out.contains("Nothing can be planned or applied until the entries are valid."), "{}", status.out);
    let status = json(&highlevel(&dir, &["--json", "status"]));
    assert_eq!(status["unread_files"], serde_json::json!(["highlevel/models/Order.json"]));
    assert!(status["diagnostics"][0]["line"].as_u64().is_some(), "{status}");
}

/// Git from the console: a repository made, who commits, a push to a
/// remote, what another pushed fetched and pulled, and what the page will
/// not do: push over another's commits, pull what has moved on both sides,
/// revert a merge, or change anything while a merge is under way.
#[cfg(unix)]
#[test]
fn the_console_keeps_the_repository() {
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("console-git");
    let _ = fs::remove_dir_all(&dir);
    let (app, origin, other) = (dir.join("app"), dir.join("origin.git"), dir.join("other"));
    fs::create_dir_all(&app).unwrap();
    // The tests' folder is inside the checkout's own repository, and this
    // computer's git settings are its own: neither is seen here.
    let settings = dir.join("gitconfig");
    fs::write(&settings, "").unwrap();
    let vars = [("GIT_CEILING_DIRECTORIES", dir.to_str().unwrap()), ("GIT_CONFIG_GLOBAL", settings.to_str().unwrap()), ("GIT_CONFIG_NOSYSTEM", "1")];
    let git = |at: &Path, args: &[&str]| {
        let out = Command::new("git").args(["-c", "user.name=Grace", "-c", "user.email=grace@example.com", "-c", "init.defaultBranch=main"]).args(args).current_dir(at).envs(vars).output().unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    git(&dir, &["init", "-q", "--bare", "origin.git"]);
    let mut console = Command::new(env!("CARGO_BIN_EXE_highlevel"))
        .arg("-C")
        .arg(&app)
        .args(["console", "--port", "0"])
        .envs(vars)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut first = String::new();
    BufReader::new(console.stdout.take().unwrap()).read_line(&mut first).unwrap();
    let addr = first.trim().trim_start_matches("Highlevel console: http://").trim_end_matches('/').to_string();
    let token = token_in(&http(&addr, "GET", "/", "", "").1);
    let value = |body: String| serde_json::from_str::<serde_json::Value>(&body).unwrap_or_else(|e| panic!("not JSON ({e}): {body}"));
    let get = |path: &str| value(http(&addr, "GET", path, &token, "").1);
    let post = |path: &str, body: &str| value(http(&addr, "POST", path, &token, body).1);
    let said = |answer: &serde_json::Value| answer["text"].as_str().unwrap_or("").to_string();
    let refused = |path: &str, body: &str, words: &str| {
        let answer = post(path, body);
        assert_eq!(answer["ok"], false, "{path} {body}: {answer}");
        assert!(said(&answer).contains(words), "{path} {body}: {answer}");
    };
    assert_eq!(http(&addr, "POST", "/api/git/init", "", "{}").0, 403);

    // Not a repository yet: one is made, on main.
    let status = get("/api/git");
    assert_eq!((status["installed"].clone(), status["repo"].clone(), status["default_branch"].clone()), (serde_json::json!(true), serde_json::json!(false), serde_json::json!("main")));
    assert_eq!(post("/api/git/init", "{}")["ok"], true);
    refused("/api/git/init", "{}", "already");
    assert_eq!(get("/api/git")["branch"], "main");

    // Git is told who commits before the first commit.
    fs::write(app.join("a.txt"), "one\n").unwrap();
    refused("/api/git/commit", r#"{"summary": "First", "all": true}"#, "who is committing");
    refused("/api/git/identity", r#"{"name": "Ada", "email": "not an address"}"#, "email");
    assert_eq!(post("/api/git/identity", r#"{"name": "Ada", "email": "ada@example.com"}"#)["ok"], true);
    refused("/api/git/commit", r#"{"summary": "", "all": true}"#, "Say what the commit does");
    let committed = post("/api/git/commit", r#"{"summary": "First", "all": true}"#);
    assert!(said(&committed).starts_with("Committed `") && said(&committed).ends_with("to `main`: 1 file."), "{committed}");
    assert_eq!(git(&app, &["log", "--format=%s %an"]), "First Ada");
    refused("/api/git/commit", r#"{"summary": "Again", "all": true}"#, "Nothing has changed");

    // Pushed to its origin, which it follows from then on.
    refused("/api/git/push", "{}", "nowhere to push");
    refused("/api/git/remote", r#"{"url": "--upload-pack=touch"}"#, "address");
    assert_eq!(post("/api/git/remote", &serde_json::json!({ "url": origin.to_str().unwrap() }).to_string())["ok"], true);
    refused("/api/git/remote", &serde_json::json!({ "url": origin.to_str().unwrap() }).to_string(), "has an `origin` already");
    assert_eq!(said(&post("/api/git/push", "{}")), "Pushed `main` to `origin`, which it follows now.");
    let status = get("/api/git");
    assert_eq!((status["upstream"].clone(), status["ahead"].clone()), (serde_json::json!("origin/main"), serde_json::json!(0)));

    // What another pushes is fetched, then pulled.
    git(&dir, &["clone", "-q", origin.to_str().unwrap(), "other"]);
    fs::write(other.join("b.txt"), "two\n").unwrap();
    git(&other, &["add", "-A"]);
    git(&other, &["commit", "-qm", "Second, from elsewhere"]);
    git(&other, &["push", "-q"]);
    assert_eq!(said(&post("/api/git/fetch", "{}")), "Fetched. `origin/main` has 1 commit to pull.");
    assert_eq!(get("/api/git")["behind"], 1);
    assert_eq!(said(&post("/api/git/pull", "{}")), "Pulled 1 commit from `origin/main`.");
    assert!(app.join("b.txt").exists());
    assert_eq!(said(&post("/api/git/pull", "{}")), "Up to date with `origin/main` already.");

    // Both sides move on: no push over the other's commit, and no pull that
    // would have to merge or rebase.
    fs::write(other.join("c.txt"), "three\n").unwrap();
    git(&other, &["add", "-A"]);
    git(&other, &["commit", "-qm", "Third, from elsewhere"]);
    git(&other, &["push", "-q"]);
    fs::write(app.join("d.txt"), "four\n").unwrap();
    assert_eq!(post("/api/git/commit", r#"{"summary": "Fourth", "paths": ["d.txt"]}"#)["ok"], true);
    refused("/api/git/push", "{}", "`origin/main` has commits this branch does not. Pull them first");
    refused("/api/git/pull", "{}", "have each moved on");
    assert_eq!(git(&app, &["rev-list", "--count", "HEAD"]), "3");

    // A merge, made in a terminal, is not reverted or undone here.
    git(&app, &["pull", "-q", "--no-rebase", "--no-edit"]);
    let merge = git(&app, &["rev-parse", "HEAD"]);
    refused("/api/git/revert", &serde_json::json!({ "hash": merge }).to_string(), "is a merge");
    refused("/api/git/undo", &serde_json::json!({ "hash": merge }).to_string(), "merge");
    assert_eq!(post("/api/git/push", "{}")["ok"], true);
    refused("/api/git/undo", &serde_json::json!({ "hash": merge }).to_string(), "pushed already");

    // While a merge with a conflict is under way, the page changes nothing.
    fs::write(other.join("a.txt"), "one, theirs\n").unwrap();
    git(&other, &["pull", "-q", "--no-rebase", "--no-edit"]);
    git(&other, &["commit", "-qam", "Theirs"]);
    git(&other, &["push", "-q"]);
    fs::write(app.join("a.txt"), "one, ours\n").unwrap();
    assert_eq!(post("/api/git/commit", r#"{"summary": "Ours", "all": true}"#)["ok"], true);
    git(&app, &["pull", "-q", "--no-rebase", "--no-edit"]);
    let status = get("/api/git");
    assert_eq!(status["under_way"], "merge", "{status}");
    assert_eq!(status["files"][0]["state"], "conflicted", "{status}");
    refused("/api/git/commit", r#"{"summary": "Settled", "all": true}"#, "A merge is under way");
    refused("/api/git/branch", r#"{"name": "elsewhere"}"#, "A merge is under way");
    git(&app, &["merge", "--abort"]);
    assert_eq!(get("/api/git")["under_way"], serde_json::Value::Null);

    // Asked about what is not there.
    assert_eq!(get("/api/git/diff?path=nothing.txt")["ok"], false);
    assert_eq!(get("/api/git/commit?hash=zzz")["text"], "That is not a commit's hash.");
    assert!(get(&format!("/api/git/commit?hash={}", &merge[..7]))["files"].as_array().is_some_and(|f| f.len() == 1));
    refused("/api/git/rebase", "{}", "not something Git does here");
    refused("/api/git/switch", r#"{"name": "nowhere"}"#, "no branch `nowhere`");
    console.kill().unwrap();
    let _ = console.wait();
}

#[test]
fn a_module_is_added_kept_and_removed() {
    let dir = project("modules");
    let listed = json(&highlevel(&dir, &["--json", "modules"]));
    let names: Vec<&str> = listed["modules"].as_array().unwrap().iter().map(|m| m["name"].as_str().unwrap()).collect();
    assert!(names.contains(&"stripe") && names.contains(&"claude"), "{names:?}");
    assert!(highlevel(&dir, &["modules"]).out.contains("Add one with `highlevel add module <name>`"));
    let shown = highlevel(&dir, &["modules", "stripe"]);
    assert!(shown.out.contains("action StripeRefund") && shown.out.contains("STRIPE_SECRET"), "{}", shown.out);
    // The catalogue is read without a project too.
    let nowhere = Path::new(env!("CARGO_TARGET_TMPDIR")).join("modules-nowhere");
    fs::create_dir_all(&nowhere).unwrap();
    assert_eq!(highlevel(&nowhere, &["modules"]).code, 0);

    // Added: its entries in their own folder, what it calls on turned on, what it reads said.
    let added = highlevel(&dir, &["add", "module", "stripe"]);
    assert_eq!(added.code, 0, "{}", added.err);
    assert!(added.out.contains("Added module stripe 1.0.0") && added.out.contains("`STRIPE_SECRET`"), "{}", added.out);
    let manifest = json(&Run { code: 0, out: fs::read_to_string(dir.join("highlevel/modules/stripe/module.json")).unwrap(), err: String::new() });
    assert_eq!(manifest["kind"], "module");
    assert_eq!(manifest["files"].as_object().unwrap().len(), 3);
    assert!(fs::read_to_string(dir.join("highlevel/app.json")).unwrap().contains("\"http\""));
    assert_eq!(highlevel(&dir, &["check"]).code, 0);
    assert_eq!(json(&highlevel(&dir, &["--json", "fn", "test", "StripeRefund"]))["failed"], 0);
    assert_eq!(json(&highlevel(&dir, &["--json", "modules", "stripe"]))["module"]["project"]["added"], true);
    // Which settings .env sets, by name: an empty one is not set, and no value is ever given back.
    let standing = |dir: &Path| json(&highlevel(dir, &["--json", "modules", "stripe"]))["module"].clone();
    assert_eq!(standing(&dir)["project"]["env"], false);
    fs::write(dir.join(".env"), "APP_NAME=Shop\nSTRIPE_SECRET=\n").unwrap();
    assert_eq!(standing(&dir)["project"]["set"], serde_json::json!([]));
    fs::write(dir.join(".env"), "APP_NAME=Shop\nSTRIPE_SECRET=sk_test_cli\n").unwrap();
    let now = standing(&dir);
    assert_eq!((now["project"]["env"].clone(), now["project"]["set"].clone()), (serde_json::json!(true), serde_json::json!(["STRIPE_SECRET"])));
    assert!(!now.to_string().contains("sk_test_cli"));
    let entry = &now["entries"].as_array().unwrap().iter().find(|e| e["name"] == "StripeRefund").unwrap().clone();
    assert_eq!((entry["params"].clone(), entry["returns"].clone(), entry["tests"].clone()), (serde_json::json!(["session: text"]), serde_json::json!("text"), serde_json::json!(3)));
    let shown = highlevel(&dir, &["modules", "stripe"]).out;
    assert!(shown.contains("STRIPE_SECRET") && shown.contains("(set)") && !shown.contains("sk_test_cli"), "{shown}");
    fs::remove_file(dir.join(".env")).unwrap();

    for (args, said) in [
        (vec!["add", "module", "stripe"], "is added already"),
        (vec!["add", "module", "strip"], "Did you mean `stripe`?"),
        (vec!["remove", "module", "slack"], "not added"),
    ] {
        let run = highlevel(&dir, &args);
        assert_eq!(run.code, 1, "{args:?}");
        assert!(run.err.contains(said), "{args:?}: no `{said}` in:\n{}", run.err);
    }

    // A file changed by hand is kept unless --force says otherwise, both ways.
    let refund = dir.join("highlevel/modules/stripe/actions/StripeRefund.json");
    fs::write(&refund, fs::read_to_string(&refund).unwrap().replace("Stripe did not refund it", "Stripe refused the refund")).unwrap();
    let changed = json(&highlevel(&dir, &["--json", "modules", "stripe"]));
    assert_eq!(changed["module"]["project"]["changed"][0], "actions/StripeRefund.json");
    for args in [vec!["add", "module", "stripe"], vec!["remove", "module", "stripe"]] {
        let run = highlevel(&dir, &args);
        assert_eq!(run.code, 1, "{args:?}");
        assert!(run.err.contains("StripeRefund.json was changed since Stripe was added") && run.err.contains("--force"), "{}", run.err);
    }
    let again = highlevel(&dir, &["add", "module", "stripe", "--force"]);
    assert_eq!(again.code, 0, "{}", again.err);
    assert!(fs::read_to_string(&refund).unwrap().contains("Stripe did not refund it"));

    // An own entry by the same name is not written over.
    let own = dir.join("highlevel/domains/sales/actions/SlackPost.json");
    fs::write(&own, r#"{"kind": "action", "name": "SlackPost", "params": [], "returns": {"type": "boolean"}, "steps": [{"return": true}]}"#).unwrap();
    let clash = highlevel(&dir, &["add", "module", "slack"]);
    assert_eq!(clash.code, 1);
    assert!(clash.err.contains("SlackPost"), "{}", clash.err);
    fs::remove_file(&own).unwrap();

    // Removed: its folder goes, and the settings it read are mentioned.
    let removed = highlevel(&dir, &["remove", "module", "stripe"]);
    assert_eq!(removed.code, 0, "{}", removed.err);
    assert!(removed.out.contains("`STRIPE_SECRET` may stay in .env"), "{}", removed.out);
    assert!(!dir.join("highlevel/modules").exists());
    assert_eq!(highlevel(&dir, &["check"]).code, 0);
}

/// A feature brings what it stands on: the primitives it calls on and an API
/// to serve its records through, with pages only once the app has them.
#[test]
fn a_feature_module_brings_what_it_needs() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("modules-feature");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("highlevel")).unwrap();
    let minor = env!("CARGO_PKG_VERSION").rsplit_once('.').unwrap().0;
    let app = format!(r#"{{"kind": "app", "name": "demo", "highlevel": "{minor}", "targets": ["php"], "timezone": "UTC", "connections": {{"default": "sqlite"}}, "primitives": {{"queue": "database"}}}}"#);
    fs::write(dir.join("highlevel/app.json"), app).unwrap();
    let listed = json(&highlevel(&dir, &["--json", "modules"]));
    let kind = |name: &str| listed["modules"].as_array().unwrap().iter().find(|m| m["name"] == name).unwrap()["type"].clone();
    assert_eq!((kind("teams"), kind("stripe")), (serde_json::json!("feature"), serde_json::json!("integration")));
    let shown = highlevel(&dir, &["modules", "teams"]).out;
    assert!(shown.contains("model Team: name, owner") && shown.contains("page JoinTeam") && shown.contains("schedule ClearExpiredInvitations, daily at 03:00"), "{shown}");
    assert!(highlevel(&dir, &["modules"]).out.find("Features").unwrap() < highlevel(&dir, &["modules"]).out.find("Integrations").unwrap());

    let added = highlevel(&dir, &["add", "module", "teams"]);
    assert_eq!(added.code, 0, "{}", added.err);
    for said in ["Added module teams 1.0.0: Invitation, Membership and Team, with", "`search` (`database`)", "`mail` (`log`)", "an API, `v1`", "the pages of Teams are left out", "`APP_URL`"] {
        assert!(added.out.contains(said), "no `{said}` in:\n{}", added.out);
    }
    let app: serde_json::Value = serde_json::from_str(&fs::read_to_string(dir.join("highlevel/app.json")).unwrap()).unwrap();
    assert_eq!((app["primitives"]["search"].clone(), app["primitives"]["scheduler"].clone(), app["apis"][0]["version"].clone()), (serde_json::json!("database"), serde_json::json!("cron"), serde_json::json!("v1")));
    assert!(!dir.join("highlevel/modules/teams/pages/JoinTeam.json").exists());
    let check = highlevel(&dir, &["check"]);
    assert_eq!(check.code, 0, "{}{}", check.out, check.err);
    let played = json(&highlevel(&dir, &["--json", "fn", "test"]));
    assert_eq!(played["failed"], 0, "{played}");
    assert!(played["passed"].as_u64().unwrap() >= 16, "{played}");

    let removed = highlevel(&dir, &["remove", "module", "teams"]);
    assert_eq!(removed.code, 0, "{}", removed.err);
    assert!(removed.out.contains("drops the tables of `Invitation`, `Membership` and `Team`") && removed.out.contains("asks first"), "{}", removed.out);
    assert!(!dir.join("highlevel/modules/teams").exists());

    // An app with an API of another version has the module's records served through it.
    fs::write(dir.join("highlevel/app.json"), app.to_string().replace("\"v1\"", "\"v2\"")).unwrap();
    assert_eq!(highlevel(&dir, &["add", "module", "teams"]).code, 0);
    let controller = fs::read_to_string(dir.join("highlevel/modules/teams/controllers/TeamController.json")).unwrap();
    assert!(controller.contains("\"api\": \"v2\"") && !controller.contains("\"v1\""), "{controller}");
    assert_eq!(highlevel(&dir, &["check"]).code, 0);
    assert_eq!(highlevel(&dir, &["remove", "module", "teams"]).code, 0);

    // A model of the app's own with a name the module uses stops it, and says how to go on.
    fs::create_dir_all(dir.join("highlevel/models")).unwrap();
    fs::write(dir.join("highlevel/models/Team.json"), r#"{"kind": "model", "name": "Team", "fields": [{"name": "name", "type": "text"}]}"#).unwrap();
    let clash = highlevel(&dir, &["add", "module", "teams"]);
    assert_eq!(clash.code, 1);
    assert!(clash.err.contains("The app has a model `Team` of its own, in highlevel/models/Team.json") && clash.err.contains("highlevel rename model Team <new name>"), "{}", clash.err);
}

/// A feature's actions and pages are written in Go and Rust as in PHP: an
/// action that gives back a record behind a row's button, the signed-in
/// user's role, and a record found that must be there.
#[test]
fn a_feature_module_is_written_in_go_and_rust() {
    // Each language's app in a folder of its own.
    let written = |lang: &str| {
        let dir = project(&format!("modules-feature-{lang}"));
        let entries = dir.join("highlevel/app.json");
        let app = fs::read_to_string(&entries).unwrap().replace(r#""targets": ["php"]"#, &format!(r#""targets": ["php", "{lang}"]"#));
        fs::write(&entries, app).unwrap();
        for module in ["teams", "flags", "activity", "wallets", "subscriptions", "coupons", "follows", "polls"] {
            let added = highlevel(&dir, &["add", "module", module]);
            assert_eq!(added.code, 0, "{module}: {}{}", added.out, added.err);
        }
        let applied = highlevel(&dir, &["apply", "--no-app", "--lang", lang, "--allow-stubs"]);
        assert_eq!(applied.code, 0, "{lang}: {}{}", applied.out, applied.err);
        move |path: &str| fs::read_to_string(dir.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
    };
    let read = written("go");
    // Finding the member the button names has declared `err` already.
    let page = read("handlers/web/teams/teams_gen.go");
    assert!(page.contains("member, err := highlevel.FindOrFail[models.User](ctx, passed[\"member\"])\n\t\t\t\t\tif err != nil {\n\t\t\t\t\t\treturn err\n\t\t\t\t\t}\n\t\t\t\t\tif _, err := logic.HandOverTeam(ctx, record, member); err != nil {"), "{page}");
    assert!(read("logic/remove_member_gen.go").contains("highlevel.Of(actor, func(m *models.User) any { return m.Role })"));
    // A field named as a method every Go model has is `KeyField` in Go, `key` still in its column.
    let flag = read("models/flag_gen.go");
    assert!(flag.contains("\tKeyField    string     `json:\"key\" db:\"key\"`"), "{flag}");
    assert!(flag.contains("func (m Flag) Key() int64 { return m.ID }"), "{flag}");
    // A record's page that offers nothing to do does not ask who is signed in.
    assert!(read("handlers/web/activities/activities_gen.go").contains("\t_, record, refused := showOpens(r)\n"));
    // The signed-in user is read where nobody may be signed in, as a scheduled job runs.
    assert!(read("logic/my_wallet_gen.go").contains("user := highlevel.CurrentUser[models.User](ctx)"));
    // The conformance host runs each action by its name, given its arguments as its tests give them.
    let acts = read("tests/highlevel/actions_test.go");
    assert!(acts.starts_with("// Generated by Highlevel. Do not edit this file.\n// Change the entries in highlevel/ and run `highlevel apply`.\n\n//go:build conformance\n"), "{acts}");
    assert!(acts.contains("\tcase \"SendCredits\":\n\t\twallet, err := highlevel.FindOrFail[models.Wallet](ctx, args[\"wallet\"])\n\t\tif err != nil {\n\t\t\treturn nil, err\n\t\t}\n"), "{acts}");
    assert!(acts.contains("\tcase \"MyWallet\":\n\t\treturn logic.MyWallet(ctx)\n"), "{acts}");
    // A list a step works out is named before the loop over it.
    let start_poll = read("logic/start_poll_gen.go");
    assert!(start_poll.contains("\t\titems := highlevel.Split(answers, \"\\n\")\n\t\tfor _, answer := range highlevel.Items(items) {\n"), "{start_poll}");
    // Records a query reads come in the order of their ids, as the dry run reads them.
    let ending = read("logic/end_subscriptions_gen.go");
    assert!(ending.contains(".WhereLt(\"current_period_end\", highlevel.Now(ctx)).OrderBy(\"id\").Get(ctx)"), "{ending}");
    let read = written("rust");
    // `override` is Rust's own word; `check` is the kit's.
    let flag_on_for = read("src/logic/flag_on_for.rs");
    assert!(flag_on_for.contains("let mut override_value: Option<FlagOverride> = None;"), "{flag_on_for}");
    assert!(read("src/http/handlers/api/v1/flags.rs").contains("pub async fn check_endpoint("));
    assert!(read("src/routes/highlevel.rs").contains("v1::flags::check_endpoint"));
    // The signed-in user, who may be nobody, lent where a user must be.
    let my_wallet = read("src/logic/my_wallet.rs");
    assert!(my_wallet.contains("super::wallet_of(&mut user.clone().ok_or_else(|| fail(500, \"Server Error\"))?)"), "{my_wallet}");
    assert!(my_wallet.contains("    let user = current_user("), "{my_wallet}");
    // A record handed to another action, which may change it.
    let price = read("src/logic/price_with_coupon.rs");
    assert!(price.contains("pub async fn price_with_coupon(code: String, total: Money)"), "{price}");
    assert!(price.contains("    let mut coupon = super::valid_coupon(code.clone()).await?;\n    let discount = super::coupon_discount(&mut coupon, "), "{price}");
    // What the code does not name is not brought in.
    assert!(!read("src/logic/resume_subscription.rs").contains("use serde_json::Value;"));
    let accept = read("src/logic/accept_invitation.rs");
    assert!(accept.contains("return member.clone().ok_or_else(|| fail(500, \"Server Error\"));"), "{accept}");
    assert!(read("src/logic/remove_member.rs").contains("same(&actor.as_ref().map(|m| stored(&m.role)).unwrap_or_default(), \"admin\")"));
    // An optional moment may be left out of a create, as PHP leaves it out; the database keeps it empty.
    let subscription = read("src/models/subscription_gen.rs");
    assert!(subscription.contains("    #[default]\n    pub trial_ends_at: Moment,\n"), "{subscription}");
    assert!(subscription.contains("    pub current_period_end: Moment,\n"), "{subscription}");
    // Laid out as rustfmt lays it out, so `cargo fmt` leaves the app as it is.
    let follow = read("src/logic/follow_user.rs");
    assert!(follow.contains("        NewFollowerNotification { follow: follow.clone() }.send(person).await?;\n"), "{follow}");
    let coupons = read("src/http/handlers/web/coupons.rs");
    assert!(coupons.contains("    Ok(first_paint(vec![(\"records\", index_records(asked, user).await?)]))\n"), "{coupons}");
    assert!(
        coupons.contains("    let shown =\n        Shown::new(show_redemptions_rows).link(\"highlevel.redemptions.show\", may(user, policies::show_redemption));\n"),
        "{coupons}"
    );
    assert!(read("src/http/handlers/web/wallets.rs").contains("    let acts = Acts::new()\n        .action(\n            \"credit\",\n"));
    assert!(!subscription.contains("    #[default]\n    pub current_period_end"), "{subscription}");
    // The conformance host runs each action by its name: a record found by its id, and given back as it.
    let acts = read("tests/highlevel/actions.rs");
    assert!(acts.contains("        \"PriceWithCoupon\" => {\n            let returned = price_with_coupon(text(&args[\"code\"]), as_fixed(&args[\"total\"])).await?;\n            Ok(json!(returned))\n        }\n"), "{acts}");
    assert!(acts.contains("            let mut wallet = find_or_fail(Wallet::query(), \"Wallet\", &args[\"wallet\"]).await?;\n"), "{acts}");
    assert!(read("tests/highlevel/main.rs").contains("route.post(ACTION, action);"));
    let ending = read("src/logic/end_subscriptions.rs");
    assert!(ending.contains("        .order_by(col(\"id\").asc())\n"), "{ending}");
    // In PHP too; and a rule of one owner is not put in brackets, as Pint wants it.
    let dir = project("modules-feature-php");
    for module in ["wallets", "subscriptions"] {
        assert_eq!(highlevel(&dir, &["add", "module", module]).code, 0, "{module}");
    }
    let applied = highlevel(&dir, &["apply", "--no-app"]);
    assert_eq!(applied.code, 0, "{}{}", applied.out, applied.err);
    let read = |path: &str| fs::read_to_string(dir.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"));
    let ending = read("app/Domains/Billing/Actions/EndSubscriptions.php");
    assert!(ending.contains("->where('current_period_end', '<', now())\n                ->orderBy('id')\n                ->get();"), "{ending}");
    let wallet = read("app/Highlevel/Generated/Domains/Wallets/Policies/WalletPolicy.php");
    assert!(wallet.contains("        return $user !== null && (int) $record->user_id === (int) $user->id;\n"), "{wallet}");
}

/// Every module of the catalogue goes into the example app together, and
/// every one of its actions has tests, and they pass.
#[test]
fn every_module_is_tested_and_passes() {
    let dir = project("modules-all");
    let listed = json(&highlevel(&dir, &["--json", "modules"]));
    let modules = listed["modules"].as_array().unwrap();
    assert!(modules.len() >= 14, "{}", modules.len());
    let mut actions = Vec::new();
    for module in modules {
        let name = module["name"].as_str().unwrap();
        let run = highlevel(&dir, &["add", "module", name]);
        assert_eq!(run.code, 0, "{name}: {}{}", run.out, run.err);
        for entry in module["entries"].as_array().unwrap().iter().filter(|entry| entry["kind"] == "action") {
            actions.push(entry["name"].as_str().unwrap().to_string());
        }
    }
    assert!(actions.len() >= 40, "{}", actions.len());
    let check = highlevel(&dir, &["check"]);
    assert_eq!(check.code, 0, "{}{}", check.out, check.err);
    let played = json(&highlevel(&dir, &["--json", "fn", "test"]));
    assert_eq!(played["failed"], 0, "{played}");
    for action in &actions {
        let tests = played["functions"].as_array().unwrap().iter().find(|f| f["function"] == action.as_str());
        let count = tests.map_or(0, |f| f["tests"].as_array().unwrap().len());
        assert!(count >= 2, "{action} has {count} test(s); a module's action has one that works and one that is refused");
    }
}

/// A stand-in for a tool: a script that says one line, whatever it is asked.
#[cfg(unix)]
fn fake_tool(at: &Path, says: &str) {
    use std::os::unix::fs::PermissionsExt;
    fs::create_dir_all(at.parent().unwrap()).unwrap();
    fs::write(at, format!("#!/bin/sh\necho '{says}'\n")).unwrap();
    fs::set_permissions(at, fs::Permissions::from_mode(0o755)).unwrap();
}

/// A computer for `highlevel setup` to look at: a home of its own, with Go
/// and Node.js on the PATH and no Laravel CLI, and a stand-in for the Laravel
/// CLI's installer that puts one where the real installer does. Gives the
/// variables to run with, and the file the stand-in leaves when it has run.
#[cfg(unix)]
fn a_computer_without_the_laravel_cli(name: &str) -> (PathBuf, Vec<(String, String)>, PathBuf) {
    let dir = std::env::temp_dir().join(format!("highlevel-test-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let (home, bin) = (dir.join("home"), dir.join("bin"));
    fs::create_dir_all(&home).unwrap();
    fake_tool(&bin.join("go"), "go1.27.0");
    fake_tool(&bin.join("node"), "v22.1.0");
    let ran = dir.join("installer-ran");
    let laravel = home.join(".laravel/bin/laravel");
    let installer = format!(
        "echo '==> Installing the Laravel CLI'; touch '{ran}'; mkdir -p '{at}'; printf '#!/bin/sh\\necho \"Laravel CLI 1.0.0\"\\n' > '{laravel}'; chmod +x '{laravel}'; echo 'Installed.'",
        ran = ran.display(),
        at = laravel.parent().unwrap().display(),
        laravel = laravel.display(),
    );
    let mut vars = vec![
        ("HOME".to_string(), home.display().to_string()),
        ("PATH".to_string(), format!("{}:/usr/bin:/bin", bin.display())),
        ("NO_COLOR".to_string(), "1".to_string()),
        ("HIGHLEVEL_SETUP_LARAVEL".to_string(), installer),
    ];
    // No real installer runs from a test: each other tool's is a stand-in that installs nothing.
    for key in ["PHP", "COMPOSER", "NODE", "PNPM", "GO", "RUST", "CC", "CLAUDE", "OPENCODE", "GROK"] {
        vars.push((format!("HIGHLEVEL_SETUP_{key}"), "echo 'a stand-in that installs nothing'; exit 1".to_string()));
    }
    (dir, vars, ran)
}

/// `highlevel setup` away from a terminal: it shows how the computer stands
/// and installs nothing without `--yes`; with it, each missing tool's
/// installer is run, its lines shown, and the tool looked for again.
#[test]
#[cfg(unix)]
fn setup_installs_what_a_stack_needs_only_when_told_to() {
    let (dir, vars, ran) = a_computer_without_the_laravel_cli("setup");
    let vars: Vec<(&str, &str)> = vars.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();

    // Alone: every kind of app, as it stands. Nothing is asked, nothing installed.
    let shown = highlevel_with(&dir, &["setup"], &vars);
    assert_eq!(shown.code, 0, "{}{}", shown.out, shown.err);
    assert!(shown.out.starts_with(&format!("Highlevel {}: what this computer needs to make apps.\n\nFor PHP apps\n", env!("CARGO_PKG_VERSION"))), "{}", shown.out);
    assert!(shown.out.contains("For Go apps\n  ✗ Laravel CLI: not found on this computer.\n  ✓ Go 1.27.0\n  ✓ Node.js 22.1.0\n"), "{}", shown.out);
    assert!(shown.out.contains("For Rust apps\n"), "{}", shown.out);
    assert!(shown.out.contains("Nothing is installed without a yes"), "{}", shown.out);
    assert!(!shown.out.contains('\x1b'), "away from a terminal nothing is painted: {}", shown.out);
    assert!(!ran.exists(), "nothing was installed");

    // A kind named, and no yes: what would be run is shown, and is not run.
    let named = highlevel_with(&dir, &["setup", "--stack", "go"], &vars);
    assert_eq!(named.code, 0, "{}{}", named.out, named.err);
    assert!(named.out.contains("\nLaravel CLI\n  A stand-in for the installer.\n  $ echo '==> Installing the Laravel CLI'"), "{}", named.out);
    assert!(named.out.contains("  – Not installed. By hand: https://"), "{}", named.out);
    assert!(named.out.contains("Still needed for Go apps: Laravel CLI.\n"), "{}", named.out);
    assert!(!ran.exists(), "nothing was installed");

    // `--yes`, and an installer that fails: the tool is still missing, and the command says so to what ran it.
    let mut failing = vars.clone();
    failing.retain(|(key, _)| *key != "HIGHLEVEL_SETUP_LARAVEL");
    failing.push(("HIGHLEVEL_SETUP_LARAVEL", "echo 'curl: (6) Could not resolve host'; exit 1"));
    let failed = highlevel_with(&dir, &["setup", "--stack", "go", "--yes"], &failing);
    assert_eq!(failed.code, 1, "{}{}", failed.out, failed.err);
    assert!(failed.out.contains("  | curl: (6) Could not resolve host\n"), "{}", failed.out);
    assert!(failed.out.contains("  ✗ The installer ended with an error."), "{}", failed.out);
    assert!(failed.out.contains("Still needed for Go apps: Laravel CLI.\n"), "{}", failed.out);

    // `--yes`: the installer runs, its lines are shown, and the tool is found where it put it.
    let installed = highlevel_with(&dir, &["setup", "--stack", "go", "--yes"], &vars);
    assert_eq!(installed.code, 0, "{}{}", installed.out, installed.err);
    assert!(installed.out.contains("  | ==> Installing the Laravel CLI\n  | Installed.\n  ✓ Laravel CLI 1.0.0\n"), "{}", installed.out);
    assert!(installed.out.contains("✓ This computer is ready to make Go apps.\nNext: `highlevel dev`"), "{}", installed.out);
    assert!(ran.exists(), "the installer ran");
    // No agent was asked for, and none was installed.
    assert!(!installed.out.contains("The agent"), "{}", installed.out);

    // Again: everything is here, and nothing is run.
    fs::remove_file(&ran).unwrap();
    let again = highlevel_with(&dir, &["setup", "--stack", "go", "--yes"], &vars);
    assert_eq!(again.code, 0, "{}{}", again.out, again.err);
    assert!(again.out.contains("  ✓ Laravel CLI 1.0.0\n  ✓ Go 1.27.0\n  ✓ Node.js 22.1.0\n"), "{}", again.out);
    assert!(!again.out.contains("Installing"), "{}", again.out);
    assert!(!ran.exists(), "nothing was installed twice");

    // As data, for a script: each tool, and whether it is here.
    let data = json(&highlevel_with(&dir, &["setup", "--json"], &vars));
    assert_eq!(data["ok"], true, "{data}");
    let laravel = data["tools"].as_array().unwrap().iter().find(|t| t["key"] == "laravel").expect("the Laravel CLI is listed");
    assert_eq!(laravel["version"], "1.0.0", "{laravel}");

    // A kind of app, or an agent, that is none of Setup's is refused before anything runs.
    let unknown = highlevel_with(&dir, &["setup", "--stack", "java"], &vars);
    assert_ne!(unknown.code, 0);
    assert!(unknown.err.contains("php, go or rust"), "{}", unknown.err);
    let unknown = highlevel_with(&dir, &["setup", "--stack", "go", "--agent", "copilot"], &vars);
    assert_ne!(unknown.code, 0);
    assert!(unknown.err.contains("claude, opencode, grok or none"), "{}", unknown.err);
    let _ = fs::remove_dir_all(&dir);
}

/// `highlevel setup` at a terminal: it asks which kind of app, then y/n
/// before each install. A no installs nothing; a yes runs the installer.
/// The terminal is `script`'s, where the system has it.
#[test]
#[cfg(target_os = "linux")]
fn setup_asks_before_each_install_at_a_terminal() {
    use std::io::Write;
    use std::process::Stdio;
    if Command::new("script").arg("--version").output().map(|o| !o.status.success()).unwrap_or(true) {
        eprintln!("skipped: no `script` to give a terminal");
        return;
    }
    let (dir, vars, ran) = a_computer_without_the_laravel_cli("setup-asks");
    let at_terminal = |answers: &str| -> String {
        let mut child = Command::new("script")
            .args(["-qec", &format!("'{}' setup", env!("CARGO_BIN_EXE_highlevel")), "/dev/null"])
            .current_dir(&dir)
            .envs(vars.iter().map(|(k, v)| (k.as_str(), v.as_str())))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("script runs");
        child.stdin.take().unwrap().write_all(answers.as_bytes()).unwrap();
        let output = child.wait_with_output().unwrap();
        String::from_utf8_lossy(&output.stdout).replace('\r', "")
    };

    // Go, then no to the Laravel CLI, then no agent.
    let declined = at_terminal("2\nn\n4\n");
    assert!(declined.contains("Which kind of app will you make first?\n  1  PHP "), "{declined}");
    assert!(declined.contains("Install Laravel CLI? [Y/n]: "), "{declined}");
    assert!(declined.contains("– Not installed. By hand: https://"), "{declined}");
    assert!(declined.contains("Which agent?\n  1  Claude Code "), "{declined}");
    assert!(declined.contains("Still needed for Go apps: Laravel CLI."), "{declined}");
    assert!(!ran.exists(), "a no installs nothing");

    // Go, then Enter for the yes in brackets, then no agent.
    let accepted = at_terminal("go\n\nnone\n");
    assert!(accepted.contains("  | ==> Installing the Laravel CLI\n  | Installed.\n  ✓ Laravel CLI 1.0.0\n"), "{accepted}");
    assert!(accepted.contains("✓ This computer is ready to make Go apps."), "{accepted}");
    assert!(ran.exists(), "a yes runs the installer");

    // Later: nothing is looked for, and nothing asked after.
    fs::remove_file(&ran).unwrap();
    let later = at_terminal("4\n");
    assert!(later.contains("Later: `highlevel setup` asks again"), "{later}");
    assert!(!later.contains("For Go apps") && !later.contains("Which agent?"), "{later}");
    assert!(!ran.exists());
    let _ = fs::remove_dir_all(&dir);
}

/// What the commands print is painted at a terminal only: in a pipe it is the
/// plain text scripts and agents read, and `--json` is never painted.
#[test]
fn output_is_painted_only_where_a_person_reads_it() {
    let dir = project("painted");
    let plain = highlevel(&dir, &["check"]);
    assert_eq!(plain.code, 0, "{}{}", plain.out, plain.err);
    assert!(plain.out.starts_with("The app is valid: "), "{}", plain.out);
    assert!(!plain.out.contains('\x1b'), "{}", plain.out);

    // `CLICOLOR_FORCE` stands for the terminal: the same words, with colour.
    let painted = highlevel_with(&dir, &["check"], &[("CLICOLOR_FORCE", "1"), ("COLUMNS", "500")]);
    assert_eq!(painted.code, 0, "{}{}", painted.out, painted.err);
    assert!(painted.out.contains("\x1b[1;32mThe app is valid\x1b[0m"), "{:?}", painted.out);
    let mut words = String::new();
    let mut rest = painted.out.as_str();
    while let Some(at) = rest.find('\x1b') {
        words.push_str(&rest[..at]);
        rest = &rest[at..];
        rest = &rest[rest.find('m').map(|m| m + 1).unwrap_or(rest.len())..];
    }
    words.push_str(rest);
    assert_eq!(words.trim_start_matches("✓ "), plain.out, "colour is added, and no word changes");

    // `NO_COLOR` wins over it, and data is never painted.
    let quiet = highlevel_with(&dir, &["check"], &[("CLICOLOR_FORCE", "1"), ("NO_COLOR", "1")]);
    assert_eq!(quiet.out, plain.out);
    let data = highlevel_with(&dir, &["--json", "check"], &[("CLICOLOR_FORCE", "1")]);
    assert!(!data.out.contains('\x1b'), "{}", data.out);
    assert_eq!(json(&data)["ok"], true);

    // The first help groups the commands, and says so in plain text in a pipe.
    let help = highlevel(&dir, &["--help"]);
    assert!(help.out.contains("\nStart\n  dev "), "{}", help.out);
    assert!(help.out.contains("\nGenerate the code\n  check "), "{}", help.out);
    assert!(help.out.contains("  setup "), "{}", help.out);
    assert!(!help.out.contains('\x1b'), "{}", help.out);
}
