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
    let output = Command::new(env!("CARGO_BIN_EXE_highlevel"))
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .expect("the binary runs");
    Run {
        code: output.status.code().unwrap_or(-1),
        out: String::from_utf8_lossy(&output.stdout).to_string(),
        err: String::from_utf8_lossy(&output.stderr).to_string(),
    }
}

/// A fresh project folder holding a copy of the example spec.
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
    let blocked = highlevel(&dir, &["apply"]);
    assert_eq!(blocked.code, 1);
    assert!(blocked.err.contains("send_receipt"), "{}", blocked.err);
    assert!(!dir.join("app").exists());
    for ext in ["php", "go", "rs"] {
        assert!(dir.join(format!("highlevel/native/send_receipt.{ext}")).exists());
    }

    write_bodies(&dir);
    let apply = highlevel(&dir, &["apply"]);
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
    assert_eq!(app["routes"].as_array().unwrap().len(), 17);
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
    assert_eq!(app["policies"].as_array().unwrap().len(), 4);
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
    let order = fs::read_to_string(dir.join("app/Domains/Sales/Models/Order.php")).unwrap();
    assert!(order.contains("#[ObservedBy(OrderObserver::class)]"));
    // `registry` lists one, with the files written from each entry.
    let listed = json(&highlevel(&dir, &["--json", "registry", "listeners"]));
    assert_eq!(listed["entries"][0]["entry"]["job"], "SendReceipt");
    assert_eq!(listed["entries"][0]["files"][0], "app/Domains/Sales/Listeners/SendReceiptOnOrderCreated.php");
    assert_eq!(json(&highlevel(&dir, &["--json", "registry"]))["registries"]["routes"], 17);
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
    // A rule that lets guests in is not put behind the token check.
    let routes = fs::read_to_string(dir.join("routes/highlevel/api_v1.php")).unwrap();
    assert!(routes.contains("Route::post('page-views', [PageViewController::class, 'store'])->middleware(OptionalAuth::class.':sanctum');"));
    assert!(routes.contains("Route::get('customers', [CustomerController::class, 'index'])->middleware('auth:sanctum');"));

    // A second apply finds nothing to do.
    let again = highlevel(&dir, &["plan", "--json"]);
    let summary = &json(&again)["summary"];
    assert_eq!((summary["create"].as_u64(), summary["update"].as_u64(), summary["delete"].as_u64()), (Some(0), Some(0), Some(0)));

    // A new field becomes a second batch; the first migration is left alone.
    let add = highlevel(&dir, &["add", "field", "Order", "shipped_at:datetime?"]);
    assert_eq!(add.code, 0, "{}", add.err);
    let apply = highlevel(&dir, &["apply"]);
    assert_eq!(apply.code, 0, "{}", apply.err);
    let second =
        fs::read_to_string(dir.join("database/migrations/2026_01_01_000002_highlevel_batch_2.php")).unwrap();
    assert!(second.contains("$table->dateTime('shipped_at')->nullable()"));
    assert_eq!(fs::read_to_string(&migration).unwrap(), first);
    let model = fs::read_to_string(dir.join("app/Domains/Sales/Models/Order.php")).unwrap();
    assert!(model.contains("namespace App\\Domains\\Sales\\Models;"));
    assert!(model.contains("'shipped_at'"));
    // A model in another domain is named in full.
    assert!(model.contains("belongsTo(\\App\\Models\\User::class, 'owner_id')"));
}

#[test]
fn escaped_files_stop_apply() {
    let dir = project("escaped");
    write_bodies(&dir);
    assert_eq!(highlevel(&dir, &["apply"]).code, 0);

    // A hand edit to a generated file changes its hash.
    let model = dir.join("app/Domains/Sales/Models/Order.php");
    let original = fs::read_to_string(&model).unwrap();
    fs::write(&model, format!("{original}\n// a hand edit\n")).unwrap();

    let status = json(&highlevel(&dir, &["status", "--json"]));
    assert_eq!(status["escaped"], serde_json::json!(["app/Domains/Sales/Models/Order.php"]));

    let refused = highlevel(&dir, &["apply"]);
    assert_eq!(refused.code, 1);
    assert!(refused.err.contains("escaped"), "{}", refused.err);
    assert!(fs::read_to_string(&model).unwrap().contains("a hand edit"));

    // The same goes for a migration.
    let migration = dir.join("database/migrations/2026_01_01_000001_highlevel_batch_1.php");
    let written = fs::read_to_string(&migration).unwrap();
    fs::write(&migration, format!("{written}\n// changed\n")).unwrap();
    let status = json(&highlevel(&dir, &["status", "--json"]));
    assert_eq!(status["escaped"].as_array().unwrap().len(), 2);

    // --force puts the generated content back.
    let forced = highlevel(&dir, &["apply", "--force"]);
    assert_eq!(forced.code, 0, "{}", forced.err);
    assert_eq!(fs::read_to_string(&model).unwrap(), original);
    assert_eq!(fs::read_to_string(&migration).unwrap(), written);
    assert_eq!(json(&highlevel(&dir, &["status", "--json"]))["escaped"], serde_json::json!([]));
}

#[test]
fn destructive_changes_need_consent() {
    let dir = project("destructive");
    write_bodies(&dir);
    assert_eq!(highlevel(&dir, &["apply"]).code, 0);

    let entity = dir.join("highlevel/domains/sales/entities/order.hl");
    let text = fs::read_to_string(&entity).unwrap().replace("  note longtext?\n", "");
    fs::write(&entity, text).unwrap();
    let api = dir.join("highlevel/api/v1.hl");
    fs::write(&api, fs::read_to_string(&api).unwrap().replace("total, note,", "total,")).unwrap();

    // Dropping the field loses data, and removing it from the API breaks clients.
    let refused = highlevel(&dir, &["apply"]);
    assert_eq!(refused.code, 1);
    assert!(refused.err.contains("drop column orders.note"), "{}", refused.err);
    assert!(refused.err.contains("GET /api/v1/orders: remove field `note`"), "{}", refused.err);
    let half = highlevel(&dir, &["apply", "--allow-destructive"]);
    assert_eq!(half.code, 1);
    assert!(half.err.contains("--allow-breaking"), "{}", half.err);
    assert!(!dir.join("highlevel/state/migrations/000002.json").exists());

    let allowed = highlevel(&dir, &["apply", "--allow-destructive", "--allow-breaking"]);
    assert_eq!(allowed.code, 0, "{}", allowed.err);
    assert!(dir.join("highlevel/state/migrations/000002.json").exists());
}

#[test]
fn an_invalid_edit_writes_nothing() {
    let dir = project("invalid");

    // The entity does not exist, so the relation cannot be added.
    let add = highlevel(&dir, &["add", "field", "Order", "warehouse:Warehouse"]);
    assert_eq!(add.code, 1);
    assert!(add.err.contains("Warehouse"), "{}", add.err);
    let text = fs::read_to_string(dir.join("highlevel/domains/sales/entities/order.hl")).unwrap();
    assert!(!text.contains("warehouse"));

    // A valid chain of operations builds on itself.
    for args in [
        vec!["add", "entity", "Warehouse", "name:text", "capacity:integer:min(0)=0"],
        vec!["add", "native", "restock", "--param", "warehouse:Warehouse"],
        vec!["add", "job", "Restock", "--param", "warehouse:Warehouse", "--do", "restock(warehouse)"],
        vec!["add", "job", "Nightly", "--sync", "--timeout", "30", "--do", "prune_drafts(7)"],
        vec!["add", "schedule", "daily at 03:30", "Nightly"],
        vec!["add", "entity", "Invoice", "number:text:unique", "--domain", "Billing"],
    ] {
        let run = highlevel(&dir, &args);
        assert_eq!(run.code, 0, "{args:?}: {}", run.err);
    }
    // With a domain the entity is filed under it; without one it uses Laravel's own layout.
    let invoice = fs::read_to_string(dir.join("highlevel/domains/billing/entities/invoice.hl")).unwrap();
    assert!(invoice.starts_with("domain Billing\n\nentity Invoice\n"));
    let plan = highlevel(&dir, &["plan"]).out;
    assert!(plan.contains("+ app/Domains/Billing/Models/Invoice.php"), "{plan}");
    assert!(plan.contains("+ app/Models/Warehouse.php"), "{plan}");
    // A resource needs a policy rule for everything it exposes.
    let resource = highlevel(&dir, &["add", "resource", "Warehouse"]);
    assert_eq!(resource.code, 1);
    assert!(resource.err.contains("policy"), "{}", resource.err);
    for args in [
        vec!["add", "policy", "Warehouse", "list, show: authenticated", "create, update: role(admin)"],
        vec!["add", "policy", "Warehouse", "delete: role(admin)"],
        vec!["add", "resource", "Warehouse"],
        // An entity that already has a policy block and a hook after it.
        vec!["add", "policy", "PageView", "show: role(admin)"],
    ] {
        let run = highlevel(&dir, &args);
        assert_eq!(run.code, 0, "{args:?}: {}", run.err);
    }
    let warehouse = fs::read_to_string(dir.join("highlevel/entities/warehouse.hl")).unwrap();
    assert!(warehouse.ends_with(
        "\n  policy\n    list, show: authenticated\n    create, update: role(admin)\n    delete: role(admin)\n"
    ), "{warehouse}");

    let schedules = json(&highlevel(&dir, &["schedule", "list", "--json"]));
    let nightly = schedules["schedules"].as_array().unwrap().iter().find(|s| s["job"] == "Nightly").unwrap();
    assert_eq!(nightly["cron"], "30 3 * * *");
    assert_eq!(nightly["run"], "sync");
    assert_eq!(highlevel(&dir, &["check"]).code, 0);
}

#[test]
fn planned_commands_say_so() {
    let dir = project("planned");
    let dev = highlevel(&dir, &["dev"]);
    assert_eq!(dev.code, 2);
    assert!(dev.err.contains("planned"));
}

#[test]
fn state_is_checked_and_can_be_rebuilt() {
    let dir = project("state");
    assert_eq!(highlevel(&dir, &["apply"]).code, 0);
    assert_eq!(highlevel(&dir, &["add", "field", "Order", "shipped_at:datetime?"]).code, 0);
    assert_eq!(highlevel(&dir, &["apply"]).code, 0);
    let healthy = json(&highlevel(&dir, &["state", "--json"]));
    assert_eq!((healthy["ok"].as_bool(), healthy["batches"].as_u64()), (Some(true), Some(2)));

    // A schema file that no longer agrees with the batch records is not trusted.
    let schema = dir.join("highlevel/state/schema.json");
    let good = fs::read_to_string(&schema).unwrap();
    fs::write(&schema, good.replace("\"shipped_at\"", "\"sent_at\"")).unwrap();
    let plan = highlevel(&dir, &["plan"]);
    assert_eq!(plan.code, 1);
    assert!(plan.err.contains("cannot be trusted"), "{}", plan.err);
    assert_eq!(highlevel(&dir, &["apply", "--force"]).code, 1);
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
}
