//! The first run: `new`, `init`, `doctor`, `target`, and what `apply` says
//! is left to do. The programs `new` runs (Composer, npm, npx, PHP, Go, the
//! Laravel CLI) are stood in for by scripts that note how they were called
//! and make what the real ones would, so that nothing is downloaded.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Run {
    code: i32,
    out: String,
    err: String,
}

fn run_in(dir: &Path, args: &[&str], path: Option<&str>) -> Run {
    let mut command = Command::new(env!("CARGO_BIN_EXE_highlevel"));
    command.arg("-C").arg(dir).args(args);
    if let Some(path) = path {
        command.env("PATH", path);
    }
    let output = command.output().expect("the binary runs");
    Run {
        code: output.status.code().unwrap_or(-1),
        out: String::from_utf8_lossy(&output.stdout).to_string(),
        err: String::from_utf8_lossy(&output.stderr).to_string(),
    }
}

fn highlevel(dir: &Path, args: &[&str]) -> Run {
    run_in(dir, args, None)
}

/// Run as a person does, from inside the folder, with no `-C`.
fn inside(dir: &Path, args: &[&str], path: Option<&str>) -> Run {
    let mut command = Command::new(env!("CARGO_BIN_EXE_highlevel"));
    command.current_dir(dir).args(args);
    if let Some(path) = path {
        command.env("PATH", path);
    }
    let output = command.output().expect("the binary runs");
    Run {
        code: output.status.code().unwrap_or(-1),
        out: String::from_utf8_lossy(&output.stdout).to_string(),
        err: String::from_utf8_lossy(&output.stderr).to_string(),
    }
}

fn json(run: &Run) -> serde_json::Value {
    serde_json::from_str(&run.out).unwrap_or_else(|e| panic!("not JSON ({e}): {}{}", run.out, run.err))
}

fn folder(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("first-run").join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(dir: &Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        let path = dir.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

/// The files of a go-react kit that matter to Highlevel.
const GO_KIT: &[(&str, &str)] = &[
    ("go.mod", "module app\n\ngo 1.27\n\nrequire go.laravel.com v0.2.0\n"),
    ("package.json", "{\"dependencies\": {\"@ui-sdk/react\": \"^0.1.0\"}}"),
    ("resources/js/app.tsx", "createInertiaApp({});\n"),
    (".env.example", "APP_KEY=\nDATABASE_URL=postgres://postgres@127.0.0.1/laravel\n"),
];

#[test]
fn init_finds_the_kit_and_its_language() {
    let go = folder("init-go");
    write(&go, GO_KIT);
    let init = highlevel(&go, &["init"]);
    assert_eq!(init.code, 0, "{}", init.err);
    assert!(init.out.contains("highlevel/.gitignore"), "{}", init.out);
    assert!(init.out.contains("Found the go-react kit here, so the app is generated in go."), "{}", init.out);
    assert!(init.out.contains("highlevel add ui"), "{}", init.out);
    let app: serde_json::Value = serde_json::from_str(&fs::read_to_string(go.join("highlevel/app.json")).unwrap()).unwrap();
    assert_eq!(app["targets"], serde_json::json!(["go"]));

    // Asked for: the language given, and a word that the folder holds another.
    let rust = folder("init-rust");
    write(&rust, GO_KIT);
    let init = highlevel(&rust, &["init", "--lang", "rust"]);
    assert_eq!(init.code, 0, "{}", init.err);
    assert!(init.out.contains("the rust code needs the rust-react kit around it"), "{}", init.out);
    assert_eq!(highlevel(&folder("init-cobol"), &["init", "--lang", "cobol"]).code, 1);

    // An empty folder: PHP, and how to make the app.
    let empty = folder("init-empty");
    let init = inside(&empty, &["init"], None);
    assert!(init.out.contains("This folder holds no app yet"), "{}", init.out);
    assert!(init.out.contains("When you want to run it, `highlevel new` makes the app from the php-react kit around these entries, in this folder."), "{}", init.out);
    // Started elsewhere, the command names the folder.
    let elsewhere = highlevel(&empty, &["doctor"]);
    assert!(elsewhere.out.contains(&format!("Run `highlevel -C {} new`", empty.canonicalize().unwrap().display())), "{}", elsewhere.out);
}

#[test]
fn an_agent_starts_the_project_in_the_kits_language() {
    use std::io::Write;
    use std::process::Stdio;
    let dir = folder("mcp-init");
    write(&dir, GO_KIT);
    let calls = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}"#,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"init","arguments":{"lang":"rust"}}}"#,
    ];
    let mut child = Command::new(env!("CARGO_BIN_EXE_highlevel"))
        .arg("-C")
        .arg(&dir)
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(format!("{}\n", calls.join("\n")).as_bytes()).unwrap();
    let output = child.wait_with_output().unwrap();
    let said: serde_json::Value = serde_json::from_str(String::from_utf8_lossy(&output.stdout).lines().last().unwrap()).unwrap();
    let result = &said["result"];
    assert_eq!(result["isError"], false, "{said}");
    // The language asked for, over the kit's own.
    let app: serde_json::Value = serde_json::from_str(&fs::read_to_string(dir.join("highlevel/app.json")).unwrap()).unwrap();
    assert_eq!(app["targets"], serde_json::json!(["rust"]));
    // Each suggestion is a tool call, the pages among them.
    let next = result["structuredContent"]["next"].as_array().unwrap();
    assert!(next.iter().any(|n| n == "add_ui"), "{said}");
    let text = result["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("  add_ui   the app's own pages, on the kit"), "{text}");
}

#[test]
fn targets_are_added_and_removed_by_command() {
    let dir = folder("targets");
    assert_eq!(highlevel(&dir, &["init"]).code, 0);
    let refused = highlevel(&dir, &["plan", "--lang", "go"]);
    assert!(refused.err.contains("`highlevel target add go`"), "{}", refused.err);
    let added = highlevel(&dir, &["target", "add", "go"]);
    assert_eq!(added.code, 0, "{}", added.err);
    assert!(added.out.contains("highlevel apply --lang go"), "{}", added.out);
    let app: serde_json::Value = serde_json::from_str(&fs::read_to_string(dir.join("highlevel/app.json")).unwrap()).unwrap();
    assert_eq!(app["targets"], serde_json::json!(["php", "go"]));
    assert_eq!(highlevel(&dir, &["plan", "--lang", "go"]).code, 0);
    assert_ne!(highlevel(&dir, &["target", "add", "go"]).code, 0);
    assert_ne!(highlevel(&dir, &["target", "add", "cobol"]).code, 0);
    assert_eq!(highlevel(&dir, &["target", "remove", "php"]).code, 0);
    let only = highlevel(&dir, &["target", "remove", "go"]);
    assert_ne!(only.code, 0);
    assert!(only.err.contains("only target"), "{}", only.err);
}

/// A tip is said once in a project's life, and a standing step once, when it
/// first arises; migrating is said with each change to the schema.
#[test]
fn next_lines_are_said_once_but_migrating() {
    let dir = folder("next-go");
    write(&dir, &[("go.mod", "module shop\n\ngo 1.27\n\nrequire go.laravel.com v0.2.0\n"), ("package.json", "{}")]);
    assert_eq!(highlevel(&dir, &["init"]).code, 0);
    assert_eq!(highlevel(&dir, &["add", "model", "Order", "total:money"]).code, 0);
    assert_eq!(highlevel(&dir, &["add", "policy", "Order", "list,show=authenticated"]).code, 0);
    assert_eq!(highlevel(&dir, &["add", "resource", "Order", "--only", "list,show"]).code, 0);
    let first = highlevel(&dir, &["apply"]);
    assert_eq!(first.code, 0, "{}", first.err);
    for line in ["Next: Run `go run . migrate`", "Next: Run `highlevel conform --lang go`", "Next: Run `npm install`."] {
        assert!(first.out.contains(line), "{line} in {}", first.out);
    }
    assert_eq!(highlevel(&dir, &["add", "field", "Order", "note:text?"]).code, 0);
    let again = highlevel(&dir, &["apply"]);
    assert_eq!(again.code, 0, "{}", again.err);
    assert!(again.out.contains("Next: Run `go run . migrate`"), "{}", again.out);
    assert!(!again.out.contains("conform") && !again.out.contains("npm install"), "{}", again.out);
}

#[test]
fn apply_writes_into_an_app_unless_told_otherwise() {
    let dir = folder("no-app");
    assert_eq!(highlevel(&dir, &["init"]).code, 0);
    assert_eq!(highlevel(&dir, &["add", "model", "Order", "total:money"]).code, 0);
    let refused = highlevel(&dir, &["apply"]);
    assert_eq!(refused.code, 1);
    assert!(refused.err.contains("holds no php app") && refused.err.contains("--no-app"), "{}", refused.err);
    assert!(!dir.join("app").exists());
    assert!(!dir.join("highlevel/state").exists());
    let refused = json(&highlevel(&dir, &["--json", "apply"]));
    assert_eq!(refused["ok"], false);

    // Told, it writes; and from then on it is the app's code, applied as it changes.
    let applied = inside(&dir, &["apply", "--no-app"], None);
    assert_eq!(applied.code, 0, "{}", applied.err);
    assert!(applied.out.contains("Next: This folder holds no app") && applied.out.contains("Run `highlevel new`: it makes the app from the php-react kit around these entries, in this folder."), "{}", applied.out);
    // With no app, there is nothing to migrate or build.
    assert!(!applied.out.contains("php artisan migrate"), "{}", applied.out);
    assert_eq!(highlevel(&dir, &["add", "field", "Order", "note:text?"]).code, 0);
    let again = inside(&dir, &["apply"], None);
    assert_eq!(again.code, 0, "{}", again.err);
    // The standing step was said once.
    assert!(!again.out.contains("Next: This folder holds no app"), "{}", again.out);
    assert!(again.out.contains("1 step that an earlier apply listed is still to do: `highlevel doctor` lists it"), "{}", again.out);
    assert!(!again.out.contains("php artisan migrate"), "{}", again.out);
    // A machine is told everything each time.
    let told = json(&highlevel(&dir, &["--json", "apply"]));
    assert!(told["next"].as_array().unwrap().iter().any(|n| n.as_str().unwrap().starts_with("This folder holds no app")), "{told}");
}

#[test]
fn doctor_lists_what_the_app_needs_with_the_line_for_each() {
    // No entries yet: the folder and the toolchain are still looked at.
    let bare = folder("doctor-bare");
    let said = inside(&bare, &["doctor"], None);
    assert_eq!(said.code, 1);
    assert!(said.out.contains("✗ An app, with Highlevel's entries in highlevel/") && said.out.contains("Run `highlevel new`: it makes an app from the php-react kit in this folder"), "{}", said.out);
    assert!(said.out.contains("run `highlevel init` in its folder instead") && !said.out.contains("A Laravel app in this folder"), "{}", said.out);

    // A Laravel app with a token API, a search and a second database.
    let dir = folder("doctor-php");
    write(
        &dir,
        &[
            ("artisan", ""),
            ("composer.json", "{\"require\": {\"php\": \"^8.3\"}}"),
            (".env", "APP_KEY=base64:x\n"),
            ("app/Models/User.php", "<?php\n\nclass User extends Authenticatable\n{\n    use HasFactory, Notifiable;\n}\n"),
        ],
    );
    assert_eq!(highlevel(&dir, &["init"]).code, 0);
    write(
        &dir,
        &[("highlevel/app.json", r#"{"kind": "app", "name": "shop", "targets": ["php"], "connections": {"default": "sqlite", "analytics": "sqlite"}, "primitives": {"queue": "database", "search": "meilisearch"}, "apis": [{"version": "v1", "auth": "token"}]}"#)],
    );
    assert_eq!(highlevel(&dir, &["add", "model", "Order", "number:text"]).code, 0);
    assert_eq!(highlevel(&dir, &["add", "search", "Order", "number"]).code, 0, "{}", highlevel(&dir, &["check"]).err);

    let said = json(&highlevel(&dir, &["--json", "doctor"]));
    assert_eq!(said["ok"], false);
    let items = said["languages"][0]["items"].as_array().unwrap();
    let item = |key: &str| items.iter().find(|i| i["key"] == key).cloned().unwrap_or_else(|| panic!("no {key} in {items:?}"));
    assert_eq!(item("php.app")["state"], "done");
    assert_eq!(item("php.sanctum")["fix"], "Run `php artisan install:api` to add Laravel Sanctum: the API uses token auth.");
    assert!(item("php.tokens")["fix"].as_str().unwrap().contains("read `use HasApiTokens, HasFactory, Notifiable;`"), "{}", item("php.tokens"));
    assert!(item("php.scout")["fix"].as_str().unwrap().contains("composer require laravel/scout"));
    assert!(item("php.meilisearch")["fix"].as_str().unwrap().contains("composer require meilisearch/meilisearch-php"));
    assert!(item("php.scout_env")["fix"].as_str().unwrap().contains("`SCOUT_DRIVER=meilisearch`"));
    assert!(item("php.db.analytics")["fix"].as_str().unwrap().contains("touch database/analytics.sqlite"));
    assert_eq!(item("php.toolchain")["state"], "done");

    // Each step done, it passes.
    write(
        &dir,
        &[
            ("composer.json", "{\"require\": {\"php\": \"^8.3\", \"laravel/sanctum\": \"^4\", \"laravel/scout\": \"^11\", \"meilisearch/meilisearch-php\": \"^1\"}}"),
            ("vendor/autoload.php", ""),
            (".env", "APP_KEY=base64:x\nSCOUT_DRIVER=meilisearch\nMEILISEARCH_HOST=http://127.0.0.1:7700\n"),
            ("database/analytics.sqlite", ""),
            ("app/Models/User.php", "<?php\n\nclass User extends Authenticatable\n{\n    use HasApiTokens, HasFactory, Notifiable;\n}\n"),
        ],
    );
    let bin = fake_bin(
        &dir,
        &[("php", "case \"$*\" in *migrate:status*) echo '  2026_01_01_000001_create_orders ... [1] Ran';; *) echo 8.3.6;; esac"), ("composer", "echo 'Composer version 2.8.0'")],
    );
    let said = run_in(&dir, &["doctor"], Some(&with_path(&bin)));
    assert_eq!(said.code, 0, "{}{}", said.out, said.err);
    assert!(said.out.contains("Everything the app needs around its code is in place."), "{}", said.out);
}

#[test]
fn doctor_and_status_speak_the_apps_language() {
    let dir = folder("doctor-go");
    write(&dir, GO_KIT);
    assert_eq!(highlevel(&dir, &["init"]).code, 0);
    assert_eq!(highlevel(&dir, &["add", "model", "Order", "total:money"]).code, 0);
    let plan = highlevel(&dir, &["plan"]);
    assert!(plan.out.contains("`go run . migrate` runs it"), "{}", plan.out);

    let said = json(&highlevel(&dir, &["--json", "doctor"]));
    let items = said["languages"][0]["items"].as_array().unwrap();
    let item = |key: &str| items.iter().find(|i| i["key"] == key).cloned().unwrap_or_else(|| panic!("no {key} in {items:?}"));
    assert_eq!(item("go.app")["state"], "done");
    assert!(item("go.env")["fix"].as_str().unwrap().contains("go run . key:generate"));
    write(&dir, &[(".env", "APP_KEY=x\nDATABASE_URL=postgres://postgres@127.0.0.1/laravel\n")]);
    let said = json(&highlevel(&dir, &["--json", "doctor"]));
    let items = said["languages"][0]["items"].as_array().unwrap();
    let database = items.iter().find(|i| i["key"] == "go.database").unwrap();
    assert_eq!(database["fix"], "Set `DATABASE_URL=sqlite:database/database.sqlite` in .env: the app's default connection is SQLite.");

    // Once the code is written, go.mod is to list the driver it imports.
    let applied = highlevel(&dir, &["apply", "--allow-stubs"]);
    assert_eq!(applied.code, 0, "{}", applied.err);
    assert!(applied.out.contains("Next: Run `go mod tidy`"), "{}", applied.out);
    assert!(applied.out.contains("Next: Run `go run . migrate` to apply the schema changes."), "{}", applied.out);

    // Once the app can run, its own `migrate:status` says what has not run.
    write(
        &dir,
        &[
            (".env", "APP_KEY=x\nDATABASE_URL=sqlite:database/database.sqlite\n"),
            ("database/database.sqlite", ""),
            ("go.mod", "module app\n\ngo 1.27\n\nrequire (\n\tgo.laravel.com v0.2.0\n\tmodernc.org/sqlite v1.40.0\n)\n"),
        ],
    );
    let table = "Migration                             Batch  Status\n0001_01_01_000000_create_users_table  1      ran\n2026_01_01_000001_highlevel_batch_1          pending\n2026_01_01_000002_highlevel_batch_2          pending, out of order\n";
    let migrate = |status: &str| {
        let go = format!("case \"$*\" in \"env GOVERSION\") echo go1.27.0;; \"env GOTOOLCHAIN\") echo auto;; \"run . migrate:status\") {status};; esac");
        let bin = fake_bin(&dir, &[("go", go.as_str())]);
        let said = json(&run_in(&dir, &["--json", "doctor"], Some(&with_path(&bin))));
        said["languages"][0]["items"].as_array().unwrap().iter().find(|i| i["key"] == "go.migrate").cloned().unwrap()
    };
    let pending = migrate(&format!("printf '{table}'"));
    assert_eq!(pending["state"], "todo", "{pending}");
    assert_eq!(pending["fix"], "Run `go run . migrate`: 2 migrations are not run yet.");
    assert_eq!(migrate("echo '0001_01_01_000000_create_users_table  1  ran'")["state"], "done");
    let broken = migrate("echo '# app/models' >&2; echo 'models/order_gen.go:3:2: undefined: Money' >&2; exit 1");
    assert_eq!(broken["state"], "unknown");
    assert_eq!(broken["fix"], "Not checked: `go run . migrate:status` said: models/order_gen.go:3:2: undefined: Money");

    let status = highlevel(&dir, &["status"]);
    assert!(status.out.contains("Go app in this folder          yes: the go-react kit"), "{}", status.out);
    assert!(status.out.contains("wired into bootstrap/app.go"), "{}", status.out);
    assert!(!status.out.contains("Laravel app in this folder"), "{}", status.out);
}

#[test]
fn add_ui_says_when_the_kit_is_not_there() {
    // No app at all: said when the pages are turned on, not after `apply` writes them.
    let bare = folder("ui-no-app");
    assert_eq!(highlevel(&bare, &["init"]).code, 0);
    assert_eq!(highlevel(&bare, &["add", "api", "v1"]).code, 0);
    let added = inside(&bare, &["add", "ui"], None);
    assert_eq!(added.code, 0, "{}", added.err);
    assert!(added.out.contains("Note: There is no starter kit here (resources/js/app.tsx is missing), and the pages are drawn into one"), "{}", added.out);
    assert!(added.out.contains("Run `highlevel new`: it makes the app from the php-react kit around these entries, in this folder."), "{}", added.out);
    assert!(added.out.contains("`highlevel doctor` checks it again."), "{}", added.out);

    // The kit, without the UI SDK's components: the command that adds them.
    let go = folder("ui-no-components");
    write(&go, GO_KIT);
    write(&go, &[("package.json", "{\"dependencies\": {\"react\": \"^19.0.0\"}}")]);
    assert_eq!(highlevel(&go, &["init"]).code, 0);
    assert_eq!(highlevel(&go, &["add", "api", "v1"]).code, 0);
    let added = highlevel(&go, &["add", "ui"]);
    assert!(added.out.contains("Run `npx shadcn add shadcn/laravel-starter-kits/go-react` to add them"), "{}", added.out);

    // With them, nothing to say.
    write(&go, GO_KIT);
    assert_eq!(highlevel(&go, &["remove", "ui"]).code, 0);
    let added = highlevel(&go, &["add", "ui"]);
    assert!(!added.out.contains("Note:"), "{}", added.out);
}

#[test]
fn go_pages_compile_before_the_first_model() {
    // `highlevel new` turns the pages on before there is a model: the shared
    // handlers then use neither the models nor the page helpers, and Go
    // refuses an import that is not used.
    let dir = folder("go-no-models");
    write(&dir, GO_KIT);
    assert_eq!(highlevel(&dir, &["init"]).code, 0);
    assert_eq!(highlevel(&dir, &["add", "api", "v1"]).code, 0);
    assert_eq!(highlevel(&dir, &["add", "ui"]).code, 0);
    let applied = highlevel(&dir, &["apply"]);
    assert_eq!(applied.code, 0, "{}{}", applied.out, applied.err);
    let shared = fs::read_to_string(dir.join("handlers/web/shared/shared_gen.go")).unwrap();
    assert!(!shared.contains("\"app/models\"") && !shared.contains("\"app/internal/highlevel\""), "{shared}");

    // With a model whose pages choose a user, the same file takes both again.
    assert_eq!(highlevel(&dir, &["add", "model", "Order", "total:money", "owner:User"]).code, 0);
    assert_eq!(highlevel(&dir, &["add", "policy", "Order", "list,show,create,update=authenticated"]).code, 0);
    assert_eq!(highlevel(&dir, &["add", "resource", "Order", "--only", "list,show,create,update"]).code, 0);
    let applied = highlevel(&dir, &["apply", "--allow-stubs"]);
    assert_eq!(applied.code, 0, "{}{}", applied.out, applied.err);
    let shared = fs::read_to_string(dir.join("handlers/web/shared/shared_gen.go")).unwrap();
    assert!(shared.contains("\"app/models\"") && shared.contains("\"app/internal/highlevel\""), "{shared}");
}

#[test]
fn rust_models_are_exported_from_the_first_model_on() {
    // Before the app has a model of its own, the kit's models/mod.rs is given
    // the module and no export: Rust warns of an import that brings in nothing.
    let dir = folder("rust-no-models");
    write(&dir, &[
        ("Cargo.toml", "[package]\nname = \"app\"\n\n[dependencies]\nlaravel-rust = \"0.2\"\n"),
        ("src/lib.rs", "pub mod models;\n"),
        ("src/models/mod.rs", "mod user;\n\npub use user::{User, UserFactory};\n"),
    ]);
    assert_eq!(highlevel(&dir, &["init"]).code, 0);
    assert_eq!(highlevel(&dir, &["add", "api", "v1"]).code, 0);
    let applied = highlevel(&dir, &["apply"]);
    assert_eq!(applied.code, 0, "{}{}", applied.out, applied.err);
    let models = fs::read_to_string(dir.join("src/models/mod.rs")).unwrap();
    assert_eq!(models, "mod highlevel;\nmod user;\n\npub use user::{User, UserFactory};\n");

    assert_eq!(highlevel(&dir, &["add", "model", "Order", "total:money"]).code, 0);
    let applied = highlevel(&dir, &["apply", "--allow-stubs"]);
    assert_eq!(applied.code, 0, "{}{}", applied.out, applied.err);
    let models = fs::read_to_string(dir.join("src/models/mod.rs")).unwrap();
    assert_eq!(models, "mod highlevel;\nmod user;\n\npub use highlevel::*;\npub use user::{User, UserFactory};\n");
}

/// Herd, php.new and Composer's installer each put a `laravel` on the PATH
/// that makes PHP apps only, often ahead of the Laravel CLI's own folder.
#[cfg(unix)]
#[test]
fn new_finds_the_laravel_cli_behind_an_older_laravel() {
    use std::os::unix::fs::PermissionsExt;
    let dir = folder("new-older-laravel");
    let bin = fake_bin(&dir, &[TOOLS[1], TOOLS[2], ("node", "echo v22.1.0"), ("cargo", ""), ("laravel", "echo 'Laravel Installer 5.31.1'")]);
    let home = dir.join("home");
    fs::create_dir_all(&home).unwrap();
    let path = format!("{}:/usr/bin:/bin", bin.display());
    let new = |name: &str| {
        Command::new(env!("CARGO_BIN_EXE_highlevel")).arg("-C").arg(&dir).args(["new", name, "--lang", "rust"]).env("PATH", &path).env("HOME", &home).output().unwrap()
    };

    // With only the older one, nothing is made, and the refusal says which `laravel` it found and what to do.
    let refused = new("shop");
    let err = String::from_utf8_lossy(&refused.stderr).to_string();
    assert_eq!(refused.status.code(), Some(1), "{err}");
    assert!(err.contains(&format!("the only `laravel` here, at {}/laravel, is Laravel's older installer (it says “Laravel Installer 5.31.1”), which makes PHP apps only", bin.display())), "{err}");
    assert!(err.contains("It goes in ~/.laravel/bin, where Highlevel finds it even when the other `laravel` comes first on your PATH. Install the Laravel CLI beside it with:\n      curl -fsSL https://laravel.com/install.sh | sh\n"), "{err}");
    // It is the only thing missing, and a copy of the kit is the other way.
    assert!(err.starts_with("error: this computer is not ready to make a rust app:\n  - The Laravel CLI") && err.matches("\n  - ").count() == 1, "{err}");
    assert!(err.contains("a copy of the rust-react kit will do: `highlevel new shop --lang rust --from <path>`"), "{err}");
    assert!(!dir.join("shop").exists());

    // With the Laravel CLI in ~/.laravel/bin, behind the older one on the PATH, that is the one that makes the app.
    let cli = home.join(".laravel/bin/laravel");
    fs::create_dir_all(cli.parent().unwrap()).unwrap();
    let ran = dir.join("cli.log");
    fs::write(&cli, format!("#!/bin/sh\nif [ \"$1\" = --version ]; then echo 'Laravel CLI 0.3.0'; exit 0; fi\necho \"$*\" >> '{}'\nexit 1\n", ran.display())).unwrap();
    fs::set_permissions(&cli, fs::Permissions::from_mode(0o755)).unwrap();
    let tried = new("shop");
    let out = String::from_utf8_lossy(&tried.stdout).to_string();
    assert!(out.contains("==> laravel new shop --rust"), "{out}");
    assert_eq!(fs::read_to_string(&ran).unwrap(), "new shop --rust\n");
    let calls = fs::read_to_string(dir.join("calls.log")).unwrap_or_default();
    assert!(!calls.contains("laravel new"), "the older `laravel` makes nothing: {calls}");
}

#[cfg(unix)]
fn fake_bin(dir: &Path, programs: &[(&str, &str)]) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let bin = dir.join("fake-bin");
    let log = dir.join("calls.log");
    fs::create_dir_all(&bin).unwrap();
    for (name, body) in programs {
        let script = format!(
            "#!/bin/sh\necho \"{name} $*\" >> '{}'\nif [ -n \"$FAIL\" ] && [ \"{name} $*\" = \"$FAIL\" ]; then echo \"{name} broke\" >&2; exit 1; fi\n{body}\nexit 0\n",
            log.display()
        );
        fs::write(bin.join(name), script).unwrap();
        fs::set_permissions(bin.join(name), fs::Permissions::from_mode(0o755)).unwrap();
    }
    bin
}

#[cfg(unix)]
fn with_path(bin: &Path) -> String {
    format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default())
}

/// What Composer, npx, npm and PHP do for `new`, without the network.
#[cfg(unix)]
const TOOLS: &[(&str, &str)] = &[
    (
        "composer",
        r#"case "$1" in
  create-project) for last; do :; done; mkdir -p "$last/resources/js/components" "$last/app/Models" && cd "$last" && touch artisan && echo '{"require": {"php": "^8.3"}}' > composer.json && echo '{}' > package.json && echo 'initializeTheme();' > resources/js/app.tsx && echo 'export function AppSidebar() {}' > resources/js/components/app-sidebar.tsx && echo 'APP_KEY=base64:x' > .env
    cat > app/Models/User.php <<'PHP'
<?php

namespace App\Models;

use Illuminate\Database\Eloquent\Factories\HasFactory;
use Illuminate\Foundation\Auth\User as Authenticatable;
use Illuminate\Notifications\Notifiable;

class User extends Authenticatable
{
    /** @use HasFactory<UserFactory> */
    use HasFactory, Notifiable;
}
PHP
    ;;
  --version) echo 'Composer version 2.8.0';;
esac"#,
    ),
    ("npx", r#"case "$*" in *" add "*) echo '{"dependencies": {"@ui-sdk/react": "^0.1.0"}}' > package.json;; esac"#),
    ("npm", r#"case "$1" in install) mkdir -p node_modules;; run) mkdir -p public/build && touch public/build/manifest.json;; esac"#),
    // `install:api` requires Laravel Sanctum, which composer.json then lists.
    ("php", r#"case "$1 $2" in "-r "*) echo 8.3.6;; "artisan install:api") sed -i 's#"require": {#"require": {"laravel/sanctum": "^4.0", #' composer.json;; esac"#),
    // What `shadcn add` installs the PHP kit's packages with.
    ("pnpm", "echo 10.0.0"),
    ("node", "echo v22.1.0"),
];

#[cfg(unix)]
#[test]
fn new_makes_the_app_from_the_kit_and_carries_on_after_a_failure() {
    let dir = folder("new");
    let bin = fake_bin(&dir, TOOLS);
    let path = with_path(&bin);
    let calls = || fs::read_to_string(dir.join("calls.log")).unwrap_or_default();

    // The first step fails: what it made goes, and the same command starts again.
    let mut new = Command::new(env!("CARGO_BIN_EXE_highlevel"));
    let failed = new
        .arg("-C")
        .arg(&dir)
        .args(["new", "shop"])
        .env("PATH", &path)
        .env("FAIL", "composer create-project --no-interaction --stability=dev laravel/react-starter-kit shop")
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&failed.stderr);
    assert_eq!(failed.status.code(), Some(1));
    assert!(err.contains("run `highlevel new shop` again"), "{err}");
    assert!(!dir.join("shop").exists());

    // A later step fails: the app is kept, and `new` carries on from that step.
    let mut new = Command::new(env!("CARGO_BIN_EXE_highlevel"));
    let failed = new.arg("-C").arg(&dir).args(["new", "shop"]).env("PATH", &path).env("FAIL", "npm run build").output().unwrap();
    let out = String::from_utf8_lossy(&failed.stdout);
    let err = String::from_utf8_lossy(&failed.stderr);
    assert_eq!(failed.status.code(), Some(1), "{out}{err}");
    assert!(out.contains("==> composer create-project --no-interaction --stability=dev laravel/react-starter-kit shop"), "{out}");
    assert!(out.contains("==> npx --yes shadcn add shadcn/laravel-starter-kits/php-react --yes --overwrite"), "{out}");
    assert!(err.contains("holds the app as far as it got") && err.contains("`npm run build` is next"), "{err}");
    assert!(dir.join("shop/.highlevel-new.json").exists());
    assert!(dir.join("shop/highlevel/ui.json").exists());

    // It carries on as it was begun: a flag that would make another app is refused, not dropped.
    let other = run_in(&dir, &["new", "shop", "--lang", "go"], Some(&path));
    assert_eq!(other.code, 1);
    assert!(other.err.contains("./shop was begun as a php app") || other.err.contains("shop was begun as a php app"), "{}", other.err);
    assert!(other.err.contains("cannot take --lang go now") && other.err.contains("Run `highlevel new shop` to carry on"), "{}", other.err);
    assert!(dir.join("shop/.highlevel-new.json").exists());

    let again = run_in(&dir, &["new", "shop"], Some(&path));
    assert_eq!(again.code, 0, "{}{}", again.out, again.err);
    assert!(again.out.contains("Carrying on with"), "{}", again.out);
    assert!(!again.out.contains("==> composer create-project"), "{}", again.out);
    assert!(!dir.join("shop/.highlevel-new.json").exists());
    assert!(again.out.contains("highlevel dev") && again.out.contains("http://127.0.0.1:8000"), "{}", again.out);
    let calls = calls();
    for step in ["composer create-project", "npx --yes shadcn add", "npm install", "php artisan install:api --without-migration-prompt --no-interaction", "php artisan migrate --no-interaction", "npm run build"] {
        assert!(calls.contains(step), "{step} in {calls}");
    }
    // What the token API asks of the app is done by `new`, with what it did, before the apply: neither `apply` nor the end asks for it.
    let first = String::from_utf8_lossy(&failed.stdout);
    let user = fs::read_to_string(dir.join("shop/app/Models/User.php")).unwrap();
    assert!(user.contains("use Illuminate\\Notifications\\Notifiable;\nuse Laravel\\Sanctum\\HasApiTokens;\n") && user.contains("    use HasApiTokens, HasFactory, Notifiable;\n"), "{user}");
    assert!(first.contains("\n==> add HasApiTokens to app/Models/User.php\n    use Laravel\\Sanctum\\HasApiTokens;\n    use HasApiTokens, HasFactory, Notifiable;\n"), "{first}");
    let order = ["==> php artisan install:api --without-migration-prompt --no-interaction", "==> add HasApiTokens to app/Models/User.php", "==> highlevel apply"].map(|s| first.find(s).unwrap_or_else(|| panic!("{s} in {first}")));
    assert!(order[0] < order[1] && order[1] < order[2], "{first}");
    for said in [first.as_ref(), again.out.as_str()] {
        assert!(!said.contains("Run `php artisan install:api`") && !said.contains("add `use Laravel\\Sanctum\\HasApiTokens;`"), "{said}");
    }
    let doctor = json(&highlevel(&dir.join("shop"), &["--json", "doctor"]));
    let items = doctor["languages"][0]["items"].as_array().unwrap();
    assert!(items.iter().any(|i| i["key"] == "php.sanctum" && i["state"] == "done") && !items.iter().any(|i| i["key"] == "php.tokens"), "{doctor}");
    // So is the pin, written by its `init`.
    assert_eq!(doctor["pin"].as_str(), env!("CARGO_PKG_VERSION").rsplit_once('.').map(|(minor, _)| minor));
    let app: serde_json::Value = serde_json::from_str(&fs::read_to_string(dir.join("shop/highlevel/app.json")).unwrap()).unwrap();
    assert_eq!(app["apis"][0]["version"], "v1");
    assert!(dir.join("shop/resources/js/pages/highlevel").is_dir() || dir.join("shop/routes/highlevel/web.php").exists());

    // A folder that is there, and was not left by `new`, is not taken over.
    let taken = run_in(&dir, &["new", "shop"], Some(&path));
    assert_eq!(taken.code, 1);
    assert!(taken.err.contains("It is a Highlevel app already") && taken.err.contains("highlevel doctor"), "{}", taken.err);
}

/// Laravel's React starter kit has pnpm's files, so the UI SDK's `shadcn
/// add` installs its packages with pnpm: without pnpm, nothing is made.
#[cfg(unix)]
#[test]
fn new_needs_pnpm_for_a_php_app_from_the_starter_kit() {
    let dir = folder("new-no-pnpm");
    let tools: Vec<(&str, &str)> = TOOLS.iter().copied().filter(|(name, _)| *name != "pnpm").collect();
    let bin = fake_bin(&dir, &tools);
    // The fake programs alone, so that a pnpm installed on this machine is not found.
    let refused = run_in(&dir, &["new", "shop"], Some(&bin.display().to_string()));
    assert_eq!(refused.code, 1, "{}", refused.out);
    assert!(
        refused.err.contains("this computer is not ready to make a php app:\n  - pnpm (installs the starter kit's components) is not installed. Install it with:\n      ")
            && refused.err.ends_with("Nothing was made.\n"),
        "{}",
        refused.err
    );
    assert!(!dir.join("shop").exists());
    assert!(!fs::read_to_string(dir.join("calls.log")).unwrap_or_default().contains("create-project"));
    // From a copy of the kit, `shadcn add` is not run, and pnpm is not needed.
    let kit = dir.join("php-react");
    write(&kit, &[("artisan", ""), ("composer.json", "{\"require\": {\"php\": \"^8.3\"}}")]);
    let from = run_in(&dir, &["new", "shop", "--from", kit.to_str().unwrap(), "--no-pages"], Some(&format!("{}:/usr/bin:/bin", bin.display())));
    assert!(!from.err.contains("pnpm"), "{}", from.err);
}

/// A folder of entries alone, as `new --bare` and the console's wizard leave
/// it, is made into the app around them, and its entries are never lost.
#[cfg(unix)]
#[test]
fn new_makes_the_app_around_a_folder_of_entries() {
    let dir = folder("new-around");
    let bin = fake_bin(&dir, TOOLS);
    let path = with_path(&bin);
    let shop = dir.join("shop");
    assert_eq!(highlevel(&dir, &["new", "shop", "--bare"]).code, 0);
    assert_eq!(highlevel(&shop, &["add", "model", "Order", "total:money"]).code, 0);

    // Each place that says how to make the app names the command that does it.
    let doctor = inside(&shop, &["doctor"], None);
    assert!(doctor.out.contains("Run `highlevel new`: it makes the app from the php-react kit around these entries, in this folder."), "{}", doctor.out);
    let refused = inside(&shop, &["apply"], None);
    assert!(refused.err.contains("Run `highlevel new` to make it from the php-react kit around these entries, in this folder."), "{}", refused.err);
    let other = run_in(&dir, &["new", "shop", "--lang", "go"], Some(&path));
    assert_eq!(other.code, 1);
    assert!(other.err.contains("generated in php first"), "{}", other.err);
    assert!(other.err.contains("`highlevel target add go` and `highlevel target remove php`"), "{}", other.err);
    // A Go kit to make it from, with no --lang: the entries are what would change, not a flag.
    let kit = dir.join("go-kit");
    fs::create_dir_all(&kit).unwrap();
    fs::write(kit.join("go.mod"), "module shop\n\ngo 1.27\n\nrequire go.laravel.com v0.2.0\n").unwrap();
    let from = run_in(&dir, &["new", "shop", "--from", kit.to_str().unwrap()], Some(&path));
    assert_eq!(from.code, 1);
    assert!(from.err.contains("a go app, but the entries in") && from.err.contains("`highlevel target add go`"), "{}", from.err);
    assert!(!from.err.contains("Leave out --lang"), "{}", from.err);
    assert!(shop.join("highlevel/models/Order.json").is_file());

    // The kit cannot be made: the entries are put back as they were.
    let mut new = Command::new(env!("CARGO_BIN_EXE_highlevel"));
    let failed = new
        .arg("-C")
        .arg(&dir)
        .args(["new", "shop"])
        .env("PATH", &path)
        .env("FAIL", "composer create-project --no-interaction --stability=dev laravel/react-starter-kit shop")
        .output()
        .unwrap();
    assert_eq!(failed.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&failed.stderr).contains("is as it was"), "{}", String::from_utf8_lossy(&failed.stderr));
    assert!(shop.join("highlevel/models/Order.json").is_file());
    assert_eq!(fs::read_dir(&shop).unwrap().count(), 1, "the folder holds its entries alone");
    assert!(!shop.join(".highlevel-new").exists());

    // Made: the kit around the entries, which are applied as they are.
    let made = run_in(&dir, &["new", "shop"], Some(&path));
    assert_eq!(made.code, 0, "{}{}", made.out, made.err);
    assert!(made.out.contains("Making the app around the entries in"), "{}", made.out);
    assert!(made.out.contains("(skipped: highlevel/app.json is there already)"), "{}", made.out);
    assert!(shop.join("artisan").is_file() && shop.join("highlevel/models/Order.json").is_file());
    assert!(shop.join("highlevel/ui.json").is_file());
    assert!(fs::read_to_string(shop.join("highlevel/state/schema.json")).unwrap().contains("orders"));
    assert!(!shop.join(".highlevel-new").exists());
}

/// The code `apply --no-app` wrote beside the entries does not stand in the
/// way of making the app around them: `new` lets it go and applies afresh.
/// Anything else beside the entries does, and is named.
#[cfg(unix)]
#[test]
fn new_makes_the_app_around_code_written_with_no_app() {
    let dir = folder("new-no-app");
    let bin = fake_bin(&dir, &[TOOLS[1], TOOLS[2], ("go", "")]);
    let path = with_path(&bin);
    let kit = dir.join("go-react");
    write(&kit, GO_KIT);
    let shop = dir.join("shop");
    fs::create_dir_all(&shop).unwrap();
    assert_eq!(highlevel(&shop, &["init", "--lang", "go"]).code, 0);
    assert_eq!(highlevel(&shop, &["add", "model", "Order", "total:money"]).code, 0);
    let refused = highlevel(&shop, &["apply"]);
    assert!(refused.err.contains("`highlevel apply --no-app`") && refused.err.contains("only while the files are as Highlevel wrote them"), "{}", refused.err);
    assert_eq!(highlevel(&shop, &["apply", "--no-app"]).code, 0);
    assert!(shop.join("models/order_gen.go").is_file());
    // The way on is still the command the wizard gives.
    let doctor = inside(&shop, &["doctor"], None);
    assert!(doctor.out.contains("Run `highlevel new`: "), "{}", doctor.out);

    // A file of someone else's, or one changed by hand, is in the way, and named.
    write(&shop, &[("notes.txt", "mine")]);
    let generated = shop.join("models/order_gen.go");
    let as_written = fs::read_to_string(&generated).unwrap();
    fs::write(&generated, format!("{as_written}// mine\n")).unwrap();
    let blocked = run_in(&dir, &["new", "shop", "--from", kit.to_str().unwrap()], Some(&path));
    assert_eq!(blocked.code, 1);
    assert!(blocked.err.contains("notes.txt   (not written by Highlevel)") && blocked.err.contains("models/order_gen.go   (changed since Highlevel wrote it)"), "{}", blocked.err);
    assert!(shop.join("notes.txt").is_file() && fs::read_to_string(&generated).unwrap().ends_with("// mine\n"));
    fs::remove_file(shop.join("notes.txt")).unwrap();
    fs::write(&generated, &as_written).unwrap();

    // Made: the code is let go of with the state that describes it, and written again into the app.
    let made = run_in(&dir, &["new", "shop", "--from", kit.to_str().unwrap()], Some(&path));
    assert_eq!(made.code, 0, "{}{}", made.out, made.err);
    assert!(made.out.contains("files Highlevel wrote beside the entries with no app are let go of"), "{}", made.out);
    assert!(shop.join("go.mod").is_file() && shop.join("models/order_gen.go").is_file());
    assert!(made.out.contains("Applied for shop (go)") && made.out.contains("create table orders"), "{}", made.out);
    assert!(!shop.join(".highlevel-new").exists());
    let plan = highlevel(&shop, &["plan"]);
    assert!(plan.out.contains("Nothing to do"), "{}", plan.out);

    // The kit cannot be made: the code is put back beside the entries, as it was.
    let bin = fake_bin(&dir, TOOLS);
    let other = dir.join("other");
    assert_eq!(highlevel(&dir, &["new", "other", "--bare"]).code, 0);
    assert_eq!(highlevel(&other, &["add", "model", "Order", "total:money"]).code, 0);
    assert_eq!(highlevel(&other, &["apply", "--no-app"]).code, 0);
    let mut new = Command::new(env!("CARGO_BIN_EXE_highlevel"));
    let failed = new
        .arg("-C")
        .arg(&dir)
        .args(["new", "other"])
        .env("PATH", with_path(&bin))
        .env("FAIL", "composer create-project --no-interaction --stability=dev laravel/react-starter-kit other")
        .output()
        .unwrap();
    assert_eq!(failed.status.code(), Some(1));
    assert!(other.join("app/Models/Order.php").is_file() && other.join("highlevel/state/files.json").is_file());
    assert!(highlevel(&other, &["plan"]).out.contains("Nothing to do"));
    assert!(!other.join(".highlevel-new").exists());
}

/// `new` with no name makes the app in the folder it is run in: an empty
/// one, whose repository is kept, or one of entries alone. A folder of other
/// files is refused, and one the kit fails to be made for is left as it was.
#[cfg(unix)]
#[test]
fn new_makes_the_app_in_the_folder_it_is_run_in() {
    let dir = folder("new-here");
    let bin = fake_bin(&dir, TOOLS);
    let path = with_path(&bin);

    // The kit cannot be made: nothing of it is left in the folder.
    let shop = dir.join("shop");
    write(&shop, &[(".git/HEAD", "ref: refs/heads/main\n")]);
    let failed = Command::new(env!("CARGO_BIN_EXE_highlevel"))
        .current_dir(&shop)
        .args(["new", "--no-pages"])
        .env("PATH", &path)
        .env("FAIL", "composer create-project --no-interaction --stability=dev laravel/react-starter-kit shop")
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&failed.stderr);
    assert_eq!(failed.status.code(), Some(1), "{err}");
    assert!(err.contains("Nothing was made: this folder is as it was.\nOnce the cause is fixed, run `highlevel new --no-pages` again."), "{err}");
    assert_eq!(fs::read_dir(&shop).unwrap().count(), 1, "the folder holds its repository alone");
    assert!(!shop.join(".highlevel-new").exists());

    // A stopped run left the folder it makes the kit in: it goes, and the app is made, with the history kept.
    write(&shop, &[(".highlevel-new/shop/artisan", "")]);
    let made = inside(&shop, &["new", "--no-pages"], Some(&path));
    assert_eq!(made.code, 0, "{}{}", made.out, made.err);
    assert!(made.out.contains("Making the app in this folder: the starter kit is made in .highlevel-new/, then its files are moved up into the folder."), "{}", made.out);
    assert!(made.out.contains("    (moved into this folder)"), "{}", made.out);
    assert!(made.out.contains("\nMade the app in ") && !made.out.contains("  cd "), "{}", made.out);
    assert!(shop.join("artisan").is_file() && shop.join("highlevel/app.json").is_file());
    assert_eq!(fs::read_to_string(shop.join(".git/HEAD")).unwrap(), "ref: refs/heads/main\n");
    assert!(!shop.join(".highlevel-new").exists());
    // Run again, it says what the folder is.
    let again = inside(&shop, &["new"], Some(&path));
    assert_eq!(again.code, 1);
    assert!(again.err.contains("this folder is not empty. It is a Highlevel app already: `highlevel doctor` says what it still needs."), "{}", again.err);

    // A folder of entries alone: the app is made around them, with the model they describe.
    let entries = dir.join("entries");
    fs::create_dir_all(&entries).unwrap();
    assert_eq!(inside(&entries, &["init"], None).code, 0);
    assert_eq!(inside(&entries, &["add", "model", "Order", "total:money"], None).code, 0);
    let made = inside(&entries, &["new", "--no-pages"], Some(&path));
    assert_eq!(made.code, 0, "{}{}", made.out, made.err);
    assert!(made.out.contains("Making the app around the entries in this folder"), "{}", made.out);
    assert!(made.out.contains("    (moved into this folder, beside the entries)"), "{}", made.out);
    assert!(entries.join("artisan").is_file() && entries.join("highlevel/models/Order.json").is_file());
    assert!(fs::read_to_string(entries.join("highlevel/state/schema.json")).unwrap().contains("orders"));

    // Other files: refused, and nothing is touched.
    let other = dir.join("other");
    write(&other, &[("README.md", "mine")]);
    let refused = inside(&other, &["new"], Some(&path));
    assert_eq!(refused.code, 1);
    assert!(
        refused.err.contains("this folder is not empty: it holds README.md. `highlevel new` makes the app in a folder that is empty, or that holds only Highlevel's entries: make an empty folder for it, and run `highlevel new` in it."),
        "{}",
        refused.err
    );
    assert_eq!(fs::read_dir(&other).unwrap().count(), 1);
    assert!(!fs::read_to_string(dir.join("calls.log")).unwrap().contains("laravel/react-starter-kit other"));
}

/// One request to the console, as its page makes it.
#[cfg(unix)]
fn http(addr: &str, method: &str, path: &str, token: &str, body: &str) -> (u16, serde_json::Value) {
    use std::io::{Read, Write};
    let mut stream = std::net::TcpStream::connect(addr).unwrap();
    write!(stream, "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nX-Highlevel-Token: {token}\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    let status = answer.get(9..12).and_then(|s| s.parse().ok()).unwrap_or(0);
    let body = answer.split_once("\r\n\r\n").map(|(_, b)| b.to_string()).unwrap_or_default();
    (status, serde_json::from_str(&body).unwrap_or(serde_json::Value::String(body)))
}

/// `highlevel console` in a folder, with the programs on `path`: the child,
/// its address and the token its page carries.
#[cfg(unix)]
fn console_in(dir: &Path, path: &str) -> (std::process::Child, String, String) {
    use std::io::{BufRead, Read, Write};
    let mut console = Command::new(env!("CARGO_BIN_EXE_highlevel"))
        .current_dir(dir)
        .args(["console", "--port", "0"])
        .env("PATH", path)
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut first = String::new();
    std::io::BufReader::new(console.stdout.take().unwrap()).read_line(&mut first).unwrap();
    let addr = first.trim().trim_start_matches("Highlevel console: http://").trim_end_matches('/').to_string();
    let mut stream = std::net::TcpStream::connect(&addr).unwrap();
    write!(stream, "GET / HTTP/1.1\r\nHost: {addr}\r\n\r\n").unwrap();
    let mut page = String::new();
    stream.read_to_string(&mut page).unwrap();
    let at = page.find("highlevel-token\" content=\"").unwrap() + "highlevel-token\" content=\"".len();
    let token = page[at..].split('"').next().unwrap().to_string();
    (console, addr, token)
}

/// Follow a run of Make the app to its end: its lines, and how it ended.
#[cfg(unix)]
fn made(addr: &str, token: &str) -> (String, serde_json::Value) {
    let mut lines: Vec<String> = Vec::new();
    for _ in 0..300 {
        let (_, got) = http(addr, "GET", &format!("/api/make?after={}", lines.len()), token, "");
        lines.extend(got["lines"].as_array().unwrap().iter().map(|l| l.as_str().unwrap().to_string()));
        if got["running"] == false {
            return (lines.join("\n"), got);
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    panic!("`highlevel new` did not end: {}", lines.join("\n"));
}

/// The console's Make the app runs `highlevel new` in its folder, shows its
/// lines as they come, and changes nothing else while it runs.
#[cfg(unix)]
#[test]
fn the_console_makes_the_app_in_its_folder() {
    let dir = folder("console-make");
    // Composer takes a moment, so that the run can be seen while it runs.
    let slow: Vec<(&str, String)> = TOOLS.iter().map(|(name, body)| (*name, if *name == "composer" { format!("sleep 2\n{body}") } else { body.to_string() })).collect();
    let slow: Vec<(&str, &str)> = slow.iter().map(|(name, body)| (*name, body.as_str())).collect();
    let bin = fake_bin(&dir, &slow);
    let shop = dir.join("shop");
    fs::create_dir_all(&shop).unwrap();
    assert_eq!(inside(&shop, &["init"], None).code, 0);
    assert_eq!(inside(&shop, &["add", "model", "Order", "total:money"], None).code, 0);

    let (mut console, addr, token) = console_in(&shop, &with_path(&bin));
    let (_, refused) = http(&addr, "POST", "/api/make", &token, r#"{"admin": "nobody"}"#);
    assert_eq!(refused["ok"], false);
    assert!(refused["text"].as_str().unwrap().contains("is not an email address"), "{refused}");
    let (_, started) = http(&addr, "POST", "/api/make", &token, r#"{"admin": ""}"#);
    assert_eq!(started["ok"], true, "{started}");
    // While it runs, nothing else changes the folder, and it is not started twice.
    let (status, _) = http(&addr, "POST", "/api/tool/add_field", &token, r#"{"model": "Order", "field": "note:text"}"#);
    assert_eq!(status, 409);
    let (_, again) = http(&addr, "POST", "/api/make", &token, "{}");
    assert!(again["text"].as_str().unwrap_or_default().contains("being made already"), "{again}");

    let (log, ended) = made(&addr, &token);
    let _ = console.kill();
    let _ = console.wait();
    assert_eq!(ended["ok"], true, "{log}");
    // Without pages in the entries, none are added.
    assert_eq!(ended["command"], "highlevel new --no-pages");
    assert!(log.starts_with("$ highlevel new --no-pages\nMaking the app around the entries in this folder"), "{log}");
    assert!(log.contains("==> composer create-project --no-interaction --stability=dev laravel/react-starter-kit shop") && log.contains("\nMade the app in "), "{log}");
    assert!(shop.join("artisan").is_file() && shop.join("highlevel/models/Order.json").is_file() && !shop.join(".highlevel-new").exists());
    assert!(!shop.join("highlevel/ui.json").exists());

    // Stopped, as Ctrl-C stops it: the step ends, and the folder is as it was.
    let other = dir.join("other");
    write(&other, &[(".git/HEAD", "ref: refs/heads/main\n")]);
    let (mut console, addr, token) = console_in(&other, &with_path(&bin));
    let (_, started) = http(&addr, "POST", "/api/make", &token, "{}");
    assert_eq!(started["ok"], true, "{started}");
    for i in 0..100 {
        let (_, got) = http(&addr, "GET", "/api/make", &token, "");
        if got["lines"].as_array().unwrap().iter().any(|l| l.as_str().unwrap().starts_with("==> composer create-project")) {
            break;
        }
        assert!(i < 99, "the composer step never began: {got}");
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let (_, stopped) = http(&addr, "POST", "/api/make/stop", &token, "{}");
    assert_eq!(stopped["ok"], true);
    let (log, ended) = made(&addr, &token);
    let _ = console.kill();
    let _ = console.wait();
    assert_eq!(ended["ok"], false, "{log}");
    assert_eq!(ended["stopping"], true, "a run ended by Stop says so");
    assert_eq!(ended["command"], "highlevel new");
    assert!(log.contains("stopped.\nNothing was made: this folder is as it was.\nTo make the app, run `highlevel new` again."), "{log}");
    assert_eq!(fs::read_dir(&other).unwrap().count(), 1, "the folder holds its repository alone");
}

#[cfg(unix)]
#[test]
fn new_makes_go_and_rust_apps_from_a_kit_or_the_laravel_cli() {
    let dir = folder("new-go");
    let bin = fake_bin(&dir, &[TOOLS[1], TOOLS[2], ("go", "")]);
    // Without the Laravel CLI, nothing is made, and the way round it is said.
    let refused = run_in(&dir, &["new", "shop", "--lang", "go"], Some(&format!("{}:/usr/bin:/bin", bin.display())));
    assert_eq!(refused.code, 1);
    assert!(refused.err.contains("Laravel CLI") && refused.err.contains("--from <path>"), "{}", refused.err);
    assert!(!dir.join("shop").exists());

    // From a copy of the kit: its language is the kit's.
    let kit = dir.join("go-react");
    write(&kit, GO_KIT);
    write(&kit, &[("node_modules/x/index.js", ""), (".git/HEAD", "")]);
    let made = run_in(&dir, &["new", "shop", "--from", kit.to_str().unwrap()], Some(&with_path(&bin)));
    assert_eq!(made.code, 0, "{}{}", made.out, made.err);
    let shop = dir.join("shop");
    assert!(!shop.join("node_modules/x").exists() && !shop.join(".git").exists());
    assert!(shop.join(".env").exists());
    let app: serde_json::Value = serde_json::from_str(&fs::read_to_string(shop.join("highlevel/app.json")).unwrap()).unwrap();
    assert_eq!(app["targets"], serde_json::json!(["go"]));
    let calls = fs::read_to_string(dir.join("calls.log")).unwrap();
    assert!(calls.contains("go mod tidy") && calls.contains("go run . key:generate"), "{calls}");
    // The kit's .env names its placeholder Postgres; the app's database is SQLite, whose line `new` writes before
    // the apply, saying what it was. The migration then runs, and neither `apply` nor the end asks for the line.
    assert!(
        made.out.contains("\n==> set DATABASE_URL in .env\n    DATABASE_URL=sqlite:database/database.sqlite   (was postgres://postgres@127.0.0.1/laravel, the kit's)\n\n==> highlevel apply\n"),
        "{}",
        made.out
    );
    let env = fs::read_to_string(shop.join(".env")).unwrap();
    assert_eq!(env, "APP_KEY=\nDATABASE_URL=sqlite:database/database.sqlite\n");
    assert!(calls.contains("go run . migrate") && !made.out.contains("(skipped: DATABASE_URL"), "{calls}");
    assert!(!made.out.contains("Set `DATABASE_URL") && !made.out.contains("Then run `go run . migrate`"), "{}", made.out);
    let doctor = json(&highlevel(&shop, &["--json", "doctor"]));
    assert!(doctor["languages"][0]["items"].as_array().unwrap().iter().any(|i| i["key"] == "go.database" && i["state"] == "done"), "{doctor}");
    assert!(made.out.contains("npm run dev") && made.out.contains("`go run . serve` runs the app alone"), "{}", made.out);

    // Run again on an app whose .env names a database of its own: that line is left as it is.
    let other = dir.join("mine");
    let mut new = Command::new(env!("CARGO_BIN_EXE_highlevel"));
    let failed = new.arg("-C").arg(&dir).args(["new", "mine", "--from", kit.to_str().unwrap()]).env("PATH", with_path(&bin)).env("FAIL", "npm install").output().unwrap();
    assert_eq!(failed.status.code(), Some(1));
    fs::write(other.join(".env"), "APP_KEY=\nDATABASE_URL=postgres://me@db.example.com/shop\n").unwrap();
    let again = run_in(&dir, &["new", "mine"], Some(&with_path(&bin)));
    assert_eq!(again.code, 0, "{}{}", again.out, again.err);
    assert!(again.out.contains("\n==> set DATABASE_URL in .env\n    (skipped: DATABASE_URL in .env is set to another database, and is left as it is"), "{}", again.out);
    assert_eq!(fs::read_to_string(other.join(".env")).unwrap(), "APP_KEY=\nDATABASE_URL=postgres://me@db.example.com/shop\n");
    assert!(again.out.contains("Set `DATABASE_URL=sqlite:database/database.sqlite` in .env") && again.out.contains("Then run `go run . migrate`"), "{}", again.out);

    // A kit of another language than the one asked for is refused before anything is made.
    let wrong = run_in(&dir, &["new", "other", "--lang", "rust", "--from", kit.to_str().unwrap()], Some(&with_path(&bin)));
    assert_eq!(wrong.code, 1);
    assert!(wrong.err.contains("not a rust one"), "{}", wrong.err);
    assert!(!dir.join("other").exists());
}

/// What a terminal shows, without its colours: the words alone.
#[cfg(target_os = "linux")]
fn words(shown: &str) -> String {
    let mut out = String::new();
    let mut rest = shown;
    while let Some(at) = rest.find("\x1b[") {
        out.push_str(&rest[..at]);
        rest = &rest[at + 2..];
        rest = &rest[rest.find(|c: char| c.is_ascii_alphabetic()).map(|end| end + 1).unwrap_or(rest.len())..];
    }
    out + rest
}

/// `highlevel <args>` run from inside `dir` at a terminal, as `script` gives
/// it one, with `typed` as what is typed and then Ctrl-D: the words the
/// terminal shows, without the colours they are painted in there, and the
/// exit code. None where `script` is not there to run.
#[cfg(target_os = "linux")]
fn at_terminal(dir: &Path, args: &str, typed: &str, path: Option<&str>) -> Option<(String, i32)> {
    use std::io::Write;
    use std::process::Stdio;
    if Command::new("script").arg("--version").output().is_err() {
        return None;
    }
    let mut command = Command::new("timeout");
    command.args(["60", "script", "-qec", &format!("{} {args}", env!("CARGO_BIN_EXE_highlevel")), "/dev/null"]);
    command.current_dir(dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    if let Some(path) = path {
        command.env("PATH", path);
    }
    let mut child = command.spawn().ok()?;
    child.stdin.take().unwrap().write_all(typed.as_bytes()).unwrap();
    let output = child.wait_with_output().unwrap();
    Some((words(&String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n")), output.status.code().unwrap_or(-1)))
}

#[cfg(target_os = "linux")]
#[test]
fn init_and_new_ask_at_a_terminal_what_no_flag_says() {
    let dir = folder("asked");
    let app = |at: &Path| serde_json::from_str::<serde_json::Value>(&fs::read_to_string(at.join("highlevel/app.json")).unwrap()).unwrap();

    // `init`: Enter takes the name, then Go, PostgreSQL, and the pages.
    let shop = dir.join("book-shop");
    fs::create_dir_all(&shop).unwrap();
    let Some((said, code)) = at_terminal(&shop, "init", "\n2\n3\n\n", None) else { return };
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("The app's name [book_shop]: "), "{said}");
    assert!(said.contains("The same, without asking: highlevel init --name book_shop --lang go --database pgsql --pages\n"), "{said}");
    assert!(said.contains("The app's database is pgsql: its address goes in the app's .env"), "{said}");
    assert!(!said.contains("highlevel add ui "), "the pages are on already: {said}");
    let entry = app(&shop);
    assert_eq!((&entry["targets"], &entry["connections"]["default"], &entry["apis"][0]["version"]), (&serde_json::json!(["go"]), &serde_json::json!("pgsql"), &serde_json::json!("v1")));
    assert!(shop.join("highlevel/ui.json").is_file());
    assert_eq!(highlevel(&shop, &["check"]).code, 0);

    // Ctrl-D before the last answer: nothing is written.
    let left = dir.join("left");
    fs::create_dir_all(&left).unwrap();
    let (said, code) = at_terminal(&left, "init", "shop\n", None).unwrap();
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("stopped before every question was answered. Nothing was written."), "{said}");
    assert_eq!(fs::read_dir(&left).unwrap().count(), 0);

    // A flag, `--yes`, or no terminal: nothing is asked.
    let flagged = dir.join("flagged");
    fs::create_dir_all(&flagged).unwrap();
    let (said, code) = at_terminal(&flagged, "init --lang rust", "", None).unwrap();
    assert_eq!(code, 0, "{said}");
    assert!(!said.contains("A few questions"), "{said}");
    assert!(!flagged.join("highlevel/ui.json").exists(), "no pages unless asked for");
    let yes = dir.join("yes");
    fs::create_dir_all(&yes).unwrap();
    let run = inside(&yes, &["init", "--yes"], None);
    assert_eq!(run.code, 0, "{}", run.err);
    assert!(!run.out.contains("A few questions") && yes.join("highlevel/ui.json").is_file(), "{}", run.out);
    assert_eq!(app(&yes)["targets"], serde_json::json!(["php"]));

    // `new` in an empty folder: PHP, without the pages, made with the stand-ins.
    let bin = fake_bin(&dir, TOOLS);
    let path = with_path(&bin);
    let made = dir.join("made");
    fs::create_dir_all(&made).unwrap();
    let (said, code) = at_terminal(&made, "new", "1\nn\n", Some(&path)).unwrap();
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("Making a new app in this folder. A few questions first"), "{said}");
    assert!(said.contains("The same, without asking: highlevel new --lang php --no-pages\n"), "{said}");
    assert!(said.contains("Made the app in"), "{said}");
    assert!(made.join("artisan").is_file() && !made.join("highlevel/ui.json").exists());

    // Around entries, they say what the app is: nothing is asked.
    // (Without Go and the Laravel CLI on the way, where a computer has them installed.)
    let (said, code) = at_terminal(&shop, "new", "", Some(&format!("{}:/usr/bin:/bin", bin.display()))).unwrap();
    assert_eq!(code, 1, "{said}");
    assert!(!said.contains("A few questions") && (said.contains("to make a go app") || said.contains("made by the Laravel CLI")) && said.contains("Nothing was made."), "{said}");
}
