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

/// Replace the stub bodies with real ones, as a person would.
fn write_bodies(dir: &Path) {
    let native = dir.join("highlevel/native");
    fs::create_dir_all(&native).unwrap();
    fs::write(
        native.join("send_receipt.php"),
        "<?php\n\nuse App\\Models\\Order;\n\nreturn function (Order $order): void {\n    logger()->info('receipt', ['order' => $order->id]);\n};\n",
    )
    .unwrap();
    fs::write(
        native.join("prune_drafts.php"),
        "<?php\n\nreturn function (int $older_than_days): int {\n    return 0;\n};\n",
    )
    .unwrap();
}

#[test]
fn check_plan_apply_cycle() {
    let dir = project("cycle");

    let check = highlevel(&dir, &["check"]);
    assert_eq!(check.code, 0, "{}", check.err);

    // Planning changes nothing on disk.
    let plan = highlevel(&dir, &["plan", "--json"]);
    assert_eq!(plan.code, 0, "{}", plan.err);
    assert_eq!(json(&plan)["summary"]["update"], 0);
    assert!(!dir.join("app").exists());
    assert!(!dir.join("highlevel/manifest.json").exists());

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
    assert!(dir.join("app/Models/Order.php").exists());
    assert!(dir.join("config/highlevel.php").exists());
    assert!(dir.join("highlevel/schema.json").exists());
    assert!(dir.join("highlevel/migrations/000001.json").exists());
    let migration = dir.join("database/migrations/2026_01_01_000001_highlevel_batch_1.php");
    let first = fs::read_to_string(&migration).unwrap();
    assert!(first.contains("Schema::connection('analytics')->create('page_views'"));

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
    assert!(fs::read_to_string(dir.join("app/Models/Order.php")).unwrap().contains("'shipped_at'"));
}

#[test]
fn escaped_files_stop_apply() {
    let dir = project("escaped");
    write_bodies(&dir);
    assert_eq!(highlevel(&dir, &["apply"]).code, 0);

    // A hand edit to a generated file changes its hash.
    let model = dir.join("app/Models/Order.php");
    let original = fs::read_to_string(&model).unwrap();
    fs::write(&model, format!("{original}\n// a hand edit\n")).unwrap();

    let status = json(&highlevel(&dir, &["status", "--json"]));
    assert_eq!(status["escaped"], serde_json::json!(["app/Models/Order.php"]));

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

    let entity = dir.join("highlevel/entities/order.hl");
    let text = fs::read_to_string(&entity).unwrap().replace("  note longtext?\n", "");
    fs::write(&entity, text).unwrap();
    let api = dir.join("highlevel/api/v1.hl");
    fs::write(&api, fs::read_to_string(&api).unwrap().replace("total, note,", "total,")).unwrap();

    let refused = highlevel(&dir, &["apply"]);
    assert_eq!(refused.code, 1);
    assert!(refused.err.contains("drop column orders.note"), "{}", refused.err);
    assert!(!dir.join("highlevel/migrations/000002.json").exists());

    let allowed = highlevel(&dir, &["apply", "--allow-destructive"]);
    assert_eq!(allowed.code, 0, "{}", allowed.err);
    assert!(dir.join("highlevel/migrations/000002.json").exists());
}

#[test]
fn an_invalid_edit_writes_nothing() {
    let dir = project("invalid");

    // The entity does not exist, so the relation cannot be added.
    let add = highlevel(&dir, &["add", "field", "Order", "warehouse:Warehouse"]);
    assert_eq!(add.code, 1);
    assert!(add.err.contains("Warehouse"), "{}", add.err);
    let text = fs::read_to_string(dir.join("highlevel/entities/order.hl")).unwrap();
    assert!(!text.contains("warehouse"));

    // A valid chain of operations builds on itself.
    for args in [
        vec!["add", "entity", "Warehouse", "name:text", "capacity:integer:min(0)=0"],
        vec!["add", "native", "restock", "--param", "warehouse:Warehouse"],
        vec!["add", "job", "Restock", "--param", "warehouse:Warehouse", "--do", "restock(warehouse)"],
        vec!["add", "job", "Nightly", "--sync", "--timeout", "30", "--do", "prune_drafts(7)"],
        vec!["add", "schedule", "daily at 03:30", "Nightly"],
    ] {
        let run = highlevel(&dir, &args);
        assert_eq!(run.code, 0, "{args:?}: {}", run.err);
    }
    // A resource needs a policy rule for everything it exposes.
    let resource = highlevel(&dir, &["add", "resource", "Warehouse"]);
    assert_eq!(resource.code, 1);
    assert!(resource.err.contains("policy"), "{}", resource.err);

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
