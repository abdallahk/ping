use super::*;
use crate::project::Project;
use std::path::Path;

fn shop() -> AppManifest {
    let project = Project::locate(Some(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/shop")))).unwrap();
    let (source, diags) = crate::source::load(&project.sources().unwrap());
    assert!(diags.is_empty(), "{diags:?}");
    crate::app::from_source(&source).unwrap()
}

const NOW: &str = "2026-03-14 09:30";

fn scene(entry: &str) -> Scenario {
    Scenario { entry: vec![entry.to_string()], now: Some(NOW.to_string()), ..Scenario::default() }
}

fn tried(app: &AppManifest, entry: &str, who: Option<&str>, data: Option<Value>) -> Value {
    let mut scenario = scene(entry);
    scenario.who = who.map(str::to_string);
    scenario.data = data;
    play(app, &scenario).unwrap()
}

/// What happened at a place of the workflow: its states, in order.
fn states(result: &Value, at: &str) -> Vec<String> {
    result["trace"].as_array().unwrap().iter().filter(|e| e["at"] == at).map(|e| e["state"].as_str().unwrap().to_string()).collect()
}

fn status(result: &Value) -> u64 {
    result["outcome"]["status"].as_u64().unwrap()
}

fn record<'v>(result: &'v Value, model: &str, id: u64) -> &'v Value {
    result["records"][model].as_array().unwrap().iter().find(|r| r["id"] == id).unwrap_or(&Value::Null)
}

#[test]
fn an_endpoint_is_played_from_the_token_to_the_answer() {
    let app = shop();
    let paid = tried(&app, "POST /api/v1/orders/1/pay", None, None);
    // With nobody named, it is played as the first user the policy lets in.
    assert_eq!(paid["scenario"]["as"]["name"], "Ada Lovelace (admin)");
    assert_eq!(status(&paid), 200, "{}", render(&paid));
    assert_eq!(paid["outcome"]["body"]["data"], json!({
        "id": 1, "number": "A-1001", "status": "paid", "total": "120.00", "note": "Leave at the side door.",
        "customer": {"name": "Ada Lovelace"}, "created_at": "2026-03-11T09:30:00.000000Z",
    }));
    for at in ["auth", "find", "allow", "PayOrder:2", "PayOrder:4", "answer"] {
        assert_eq!(states(&paid, at), ["done"], "{at}");
    }
    assert_eq!(states(&paid, "PayOrder:1"), ["skipped"]);
    assert_eq!(states(&paid, "PayOrder:7"), ["returned"]);
    assert_eq!(states(&paid, "PayOrder"), ["entered", "done"]);
    // What waits for the transaction is sent and queued when it is kept, and the queued job then runs.
    assert_eq!(states(&paid, "PayOrder:5>OrderPaid"), ["sent"]);
    assert_eq!(states(&paid, "PayOrder:6>SendReceipt"), ["queued", "entered", "done"]);
    assert_eq!(states(&paid, "PayOrder:6>SendReceipt:3"), ["done"]);
    let told = &paid["effects"]["told"][0];
    assert_eq!(told["subject"], "Order A-1001 is paid");
    assert_eq!(told["lines"], json!(["Hello Ada Lovelace,", "We received 120.00 for order A-1001."]));
    assert_eq!(told["action"]["url"], "https://shop.test/orders/1");
    assert_eq!(told["state"], "sent");
    assert_eq!(paid["effects"]["jobs"][0]["job"], "SendReceipt");
    assert_eq!(paid["effects"]["jobs"][0]["how"], "on a queue worker");
    assert_eq!(paid["effects"]["logs"][0]["message"], "Receipt sent for order A-1001");
    assert_eq!(paid["effects"]["writes"][0]["changes"], json!({"status": ["draft", "paid"]}));
    assert_eq!(paid["pretended"][0]["function"], "send_receipt");
    // The records it started from are given back untouched beside those it ended with.
    assert_eq!(paid["scenario"]["records"]["Order"][0]["status"], "draft");
    assert_eq!(record(&paid, "Order", 1)["status"], "paid");
    assert_eq!(record(&paid, "Order", 1)["updated_at"], "2026-03-14 09:30:00");
    let text = render(&paid);
    assert!(text.starts_with("200 POST /api/v1/orders/1/pay   as Ada Lovelace (admin)\n"), "{text}");
    assert!(text.contains("SendReceipt(Order #1 (A-1001)), on a queue worker"), "{text}");
    assert!(text.contains("A dry run: nothing was written, sent or queued."), "{text}");
}

#[test]
fn each_check_turns_away_whom_it_should() {
    let app = shop();
    let guest = tried(&app, "POST /api/v1/orders/1/pay", Some("guest"), None);
    assert_eq!((status(&guest), states(&guest, "auth")), (401, vec!["refused".to_string()]));
    assert_eq!(guest["outcome"]["body"]["message"], "Unauthenticated.");
    assert_eq!(guest["trace"].as_array().unwrap().len(), 1);

    // Alan has no role and does not own order 1.
    let other = tried(&app, "POST /api/v1/orders/1/pay", Some("3"), None);
    assert_eq!(status(&other), 403);
    assert_eq!(other["trace"].as_array().unwrap().last().unwrap()["result"], "Alan Turing is not its owner or an admin");
    // He does own order 3, which is shipped: the policy lets him in and the action refuses.
    let shipped = tried(&app, "POST /api/v1/orders/3/pay", Some("3"), None);
    assert_eq!(status(&shipped), 409);
    assert_eq!(shipped["outcome"]["body"], json!({"message": "Order A-1003 is not a draft."}));
    assert_eq!(states(&shipped, "PayOrder:1"), ["refused"]);
    assert_eq!(states(&shipped, "PayOrder"), ["entered", "undone"]);

    let missing = tried(&app, "POST /api/v1/orders/99/pay", Some("admin"), None);
    assert_eq!((status(&missing), states(&missing, "find")), (404, vec!["refused".to_string()]));

    // An order with nothing on it, from records that are given.
    let mut scenario = scene("POST /api/v1/orders/1/pay");
    scenario.records = Some(json!({"OrderItem": []}));
    let empty = play(&app, &scenario).unwrap();
    assert_eq!(status(&empty), 422);
    assert_eq!(empty["outcome"]["body"]["message"], "An order with nothing on it cannot be paid.");
    assert_eq!(record(&empty, "Order", 1)["status"], "draft");
}

#[test]
fn what_is_sent_is_checked_and_a_failure_undoes_the_writes() {
    let app = shop();
    let none = tried(&app, "POST /api/v1/orders/1/add-item", None, Some(json!({"quantity": "two"})));
    assert_eq!(status(&none), 422);
    assert_eq!(none["outcome"]["body"], json!({
        "message": "The description field is required. (and 2 more errors)",
        "errors": {
            "description": ["The description field is required."],
            "quantity": ["The quantity field must be an integer."],
            "unit_price": ["The unit price field is required."],
        },
    }));
    assert_eq!(states(&none, "input"), ["refused"]);

    // With nothing said, values that fit are sent.
    let added = tried(&app, "POST /api/v1/orders/1/add-item", None, None);
    assert_eq!(status(&added), 200, "{}", render(&added));
    assert_eq!(added["scenario"]["data"], json!({"description": "Description 4", "quantity": 2, "unit_price": 75}));
    assert_eq!(added["outcome"]["body"]["data"], json!({"id": 4, "description": "Description 4", "quantity": 2, "unit_price": "75.00"}));
    assert_eq!(record(&added, "Order", 1)["total"], 270);
    assert_eq!(added["entry"]["inputs"][2], json!({"name": "unit_price", "type": "money", "required": true, "in": "body"}));

    let over = tried(&app, "POST /api/v1/orders/1/add-item", None, Some(json!({"description": "Gold", "quantity": 1, "unit_price": 9990})));
    assert_eq!(status(&over), 422);
    assert_eq!(over["outcome"]["body"]["message"], "An order cannot come to more than 10000.");
    // The line was written, then taken back with the rest of the transaction.
    assert_eq!(over["effects"]["writes"][0]["what"], "created");
    assert_eq!(over["effects"]["writes"][0]["undone"], true);
    assert_eq!(over["records"]["OrderItem"].as_array().unwrap().len(), 3);
    assert_eq!(record(&over, "Order", 1)["total"], 120);
}

#[test]
fn loops_called_actions_and_notifications_are_followed() {
    let app = shop();
    let shipped = tried(&app, "POST /api/v1/orders/ship-paid", None, None);
    assert_eq!(status(&shipped), 200, "{}", render(&shipped));
    assert_eq!(shipped["outcome"]["body"], json!({"data": 1}));
    assert_eq!(record(&shipped, "Order", 2)["status"], "shipped");
    let round: Vec<&Value> = shipped["trace"].as_array().unwrap().iter().filter(|e| e["at"] == "ShipPaidOrders:2.do.1").collect();
    assert_eq!((round.len(), round[0]["round"].as_str()), (1, Some("1")));
    // The action it calls is played in place, under the step that calls it.
    assert_eq!(states(&shipped, "ShipPaidOrders:3>Revenue:2"), ["done"]);
    assert_eq!(states(&shipped, "ShipPaidOrders:3"), ["done"]);
    let told = &shipped["effects"]["told"][0];
    assert_eq!((told["notification"].as_str(), told["to"].as_str()), (Some("OrderShipped"), Some("User #2 (Grace Hopper)")));
    assert_eq!(told["via"], json!(["mail", "database"]));
    assert!(told["data"].is_object());
    assert_eq!(shipped["effects"]["logs"][0]["message"], "Paid orders are shipped. Revenue so far: 1347.50");

    let since = tried(&app, "GET /api/v1/orders/revenue?since=2026-03-13", None, None);
    assert_eq!(since["outcome"]["body"], json!({"data": "1299.00"}));
    assert_eq!(states(&since, "Revenue:1"), ["done"]);
    let all = tried(&app, "GET /api/v1/orders/revenue", None, None);
    assert_eq!(all["outcome"]["body"], json!({"data": "1347.50"}));
}

#[test]
fn the_usual_five_read_and_write_the_records() {
    let app = shop();
    let list = tried(&app, "GET /api/v1/orders?status=paid", None, None);
    assert_eq!(status(&list), 200);
    assert_eq!(list["outcome"]["body"]["data"].as_array().unwrap().len(), 1);
    let meta = &list["outcome"]["body"]["meta"];
    assert_eq!((&meta["current_page"], &meta["from"], &meta["last_page"], &meta["per_page"], &meta["to"], &meta["total"]), (&json!(1), &json!(1), &json!(1), &json!(25), &json!(1), &json!(1)));
    // A link keeps what was asked, as Laravel writes it with its query kept.
    assert_eq!(list["outcome"]["body"]["links"]["first"], "/api/v1/orders?status=paid&page=1");
    assert_eq!((meta["path"].as_str(), meta["links"].as_array().map(Vec::len)), (Some("/api/v1/orders"), Some(3)));
    let sorted = tried(&app, "GET /api/v1/orders?sort=-total&per_page=2", None, None);
    let totals: Vec<&str> = sorted["outcome"]["body"]["data"].as_array().unwrap().iter().map(|o| o["total"].as_str().unwrap()).collect();
    assert_eq!(totals, ["1299.00", "120.00"]);
    assert_eq!(sorted["outcome"]["body"]["meta"]["last_page"], 2);
    let wrong = tried(&app, "GET /api/v1/orders?status=lost", None, None);
    assert_eq!(wrong["outcome"]["body"]["errors"]["status"], json!(["The selected status is invalid."]));
    let found = tried(&app, "GET /api/v1/customers?search=GRACE", None, None);
    assert_eq!(found["outcome"]["body"]["data"][0]["name"], "Grace Hopper");

    let made = tried(&app, "POST /api/v1/customers", None, None);
    assert_eq!(status(&made), 201, "{}", render(&made));
    assert_eq!(made["scenario"]["data"], json!({"name": "Katherine Johnson", "email": "katherine@example.com"}));
    assert_eq!(made["outcome"]["body"]["data"]["id"], 4);
    let taken = tried(&app, "POST /api/v1/customers", None, Some(json!({"name": "Ada", "email": "ada@example.com"})));
    assert_eq!(taken["outcome"]["body"]["errors"], json!({"email": ["The email has already been taken."]}));

    // A new order announces itself, and the job that listens runs on the queue.
    let order = tried(&app, "POST /api/v1/orders", None, None);
    assert_eq!(status(&order), 201, "{}", render(&order));
    assert_eq!(order["outcome"]["body"]["data"]["status"], "draft");
    assert_eq!(states(&order, "work>OrderCreated"), ["done"]);
    assert_eq!(states(&order, "work>OrderCreated>SendReceipt"), ["queued", "entered", "done"]);

    let changed = tried(&app, "PATCH /api/v1/orders/1", None, None);
    assert_eq!(changed["scenario"]["data"], json!({"status": "paid"}));
    assert_eq!(changed["outcome"]["body"]["data"]["status"], "paid");
    let same = tried(&app, "PATCH /api/v1/orders/1", None, Some(json!({"status": "draft"})));
    assert!(same["effects"]["writes"].as_array().unwrap().is_empty());

    // A record that others point to is held by its foreign key: the code would throw.
    let held = tried(&app, "DELETE /api/v1/orders/1", None, None);
    assert_eq!(status(&held), 500);
    assert!(held["outcome"]["broke"].as_str().unwrap().contains("OrderItem #1 points to it"), "{held}");
    let gone = tried(&app, "DELETE /api/v1/order-items/1", None, None);
    assert_eq!((status(&gone), gone["outcome"]["body"].clone()), (204, Value::Null));
    assert_eq!(gone["records"]["OrderItem"].as_array().unwrap().len(), 2);
}

#[test]
fn formatted_text_tags_pairs_and_files_are_taken_as_the_app_takes_them() {
    let app = shop();
    // What has to be sent is made up, and passes.
    let made = tried(&app, "POST /api/v1/products", None, None);
    assert_eq!(status(&made), 201, "{}", render(&made));
    let sent = json!({"name": "Rug", "labels": ["new"], "specs": {"size": "Large"}, "body": "<h1 onclick=\"x()\">Wool</h1><script>x()</script>", "photo": "My Rug.JPG"});
    let rug = tried(&app, "POST /api/v1/products", None, Some(sent));
    let data = &rug["outcome"]["body"]["data"];
    assert_eq!(status(&rug), 201, "{}", render(&rug));
    // Formatted text is cleaned, and a file is kept in a folder of its own under a plain name.
    assert_eq!(data["body"], "<h2>Wool</h2>");
    assert_eq!((data["labels"].clone(), data["specs"].clone()), (json!(["new"]), json!({"size": "Large"})));
    assert_eq!(data["photo"], json!({"name": "my-rug.jpg", "url": "/highlevel/files/products/photo/dry-run/my-rug.jpg"}));

    let wrong = tried(&app, "PATCH /api/v1/products/1", None, Some(json!({"manual": {"name": "notes.html", "size": 3}, "labels": ["old", "new", "new"], "specs": {"a": 5}})));
    assert_eq!(
        wrong["outcome"]["body"]["errors"],
        json!({
            "labels.0": ["The selected labels.0 is invalid."],
            "labels.1": ["The labels.1 field has a duplicate value."],
            "labels.2": ["The labels.2 field has a duplicate value."],
            "specs.a": ["The specs.a field must be a string."],
            "manual": ["The manual field must be a file of type: pdf."],
        })
    );
    let big = tried(&app, "POST /api/v1/products", None, Some(json!({"name": "x", "labels": ["new", "sale", "gift"], "photo": {"name": "big.png", "size": 4000}})));
    assert_eq!(big["outcome"]["body"]["errors"], json!({"photo": ["The photo field must not be greater than 2048 kilobytes."]}));
    // Each rule of a file is checked on its own, as Laravel checks them.
    let both = tried(&app, "POST /api/v1/products", None, Some(json!({"name": "x", "labels": ["new"], "manual": 5, "photo": {"name": "big.txt", "size": 4000}})));
    let kinds = crate::source::IMAGES.join(", ");
    assert_eq!(
        both["outcome"]["body"]["errors"],
        json!({
            "manual": ["The manual field must be a file.", "The manual field must be a file of type: pdf."],
            "photo": [format!("The photo field must be a file of type: {kinds}."), "The photo field must not be greater than 2048 kilobytes."],
        })
    );
    // A file is told by what it holds: a `.jpeg` is kept as a jpg, a script is never one.
    let shot = tried(&app, "POST /api/v1/products", None, Some(json!({"name": "x", "labels": ["new"], "photo": "Shot 1.JPEG"})));
    assert_eq!(shot["outcome"]["body"]["data"]["photo"]["url"], "/highlevel/files/products/photo/dry-run/shot-1.jpg");
    let script = tried(&app, "POST /api/v1/products", None, Some(json!({"name": "x", "labels": ["new"], "manual": "run.pdf.php"})));
    assert_eq!(script["outcome"]["body"]["errors"], json!({"manual": ["The manual field must be a file of type: pdf."]}));

    // An empty value takes a file or the pairs away; tags that must be there stay.
    let emptied = tried(&app, "PATCH /api/v1/products/1", None, Some(json!({"photo": "", "specs": ""})));
    assert_eq!(status(&emptied), 200, "{}", render(&emptied));
    assert_eq!((record(&emptied, "Product", 1)["photo"].clone(), record(&emptied, "Product", 1)["specs"].clone()), (Value::Null, Value::Null));
    let untagged = tried(&app, "PATCH /api/v1/products/1", None, Some(json!({"labels": ""})));
    assert_eq!(untagged["outcome"]["body"]["errors"], json!({"labels": ["The labels field is required."]}));
}

#[test]
fn jobs_actions_and_events_are_played_by_name() {
    let app = shop();
    let pruned = tried(&app, "job PruneDrafts", None, None);
    assert_eq!(pruned["outcome"], json!({"kind": "done"}));
    assert_eq!(pruned["pretended"][0], json!({"function": "prune_drafts", "why": "It is written by hand in PHP, which a dry run does not run.", "times": 1, "returns": 1}));
    assert_eq!(pruned["effects"]["logs"][0]["message"], "Draft orders removed: 1");
    let mut scenario = scene("job PruneDrafts");
    scenario.pretend = Some(json!({"prune_drafts": 0}));
    let none = play(&app, &scenario).unwrap();
    assert_eq!(states(&none, "PruneDrafts:4"), ["skipped"]);
    assert!(none["effects"]["logs"].as_array().unwrap().is_empty());

    let revenue = tried(&app, "action Revenue", None, Some(json!({"since": "2026-03-13"})));
    assert_eq!(revenue["outcome"], json!({"kind": "returned", "value": "1299.00", "shown": "“1299.00”"}));
    let refused = tried(&app, "action PayOrder", None, Some(json!({"order": 2})));
    assert_eq!(refused["outcome"], json!({"kind": "failed", "message": "Order A-1002 is not a draft.", "status": 409, "broke": false}));

    let event = tried(&app, "event OrderCreated 2", None, None);
    assert_eq!(event["entry"]["id"], 2);
    assert_eq!(states(&event, "SendReceipt"), ["queued", "entered", "done"]);
    assert_eq!(event["effects"]["logs"][0]["message"], "Receipt sent for order A-1002");
}

#[test]
fn signing_in_is_played_without_passwords() {
    let app = shop();
    let login = tried(&app, "POST /api/v1/auth/login", None, None);
    assert_eq!(status(&login), 200, "{}", render(&login));
    assert_eq!(login["outcome"]["body"]["data"]["user"], json!({"id": 1, "name": "Ada Lovelace", "email": "ada@example.com", "role": "admin"}));
    let nobody = tried(&app, "POST /api/v1/auth/login", None, Some(json!({"email": "who@example.com", "password": "x"})));
    assert_eq!((status(&nobody), states(&nobody, "match")), (422, vec!["refused".to_string()]));
    let me = tried(&app, "GET /api/v1/auth/me", Some("staff"), None);
    assert_eq!(me["outcome"]["body"]["data"]["name"], "Grace Hopper");
    assert_eq!(status(&tried(&app, "GET /api/v1/auth/me", Some("guest"), None)), 401);
    assert_eq!(status(&tried(&app, "POST /api/v1/auth/logout", None, None)), 204);
}

#[test]
fn a_scenario_that_cannot_be_played_says_why() {
    let app = shop();
    let said = |scenario: Scenario| play(&app, &scenario).unwrap_err();
    assert_eq!(said(scene("POST /api/v1/nowhere")), "no endpoint answers POST /api/v1/nowhere. `highlevel routes` lists them");
    assert_eq!(said(scene("PUT /api/v1/orders")), "/api/v1/orders answers GET, POST, not PUT");
    assert_eq!(said(scene("job Nothing")), "there is no job `Nothing`");
    assert_eq!(said(scene("dance")), "say what to try: `POST /api/v1/orders/1/pay`, `job <Name>`, `action <Name>`, `event <Name> [id]`, `command <name> [--queue]` or `schedule`");
    assert_eq!(said(scene("command job:nothing")), "there is no command `job:nothing`");
    assert_eq!(said(scene("command job:prune-drafts --force")), "`job:prune-drafts` takes no `--force`. It takes: --queue");
    let mut scenario = scene("GET /api/v1/orders");
    scenario.who = Some("pirate".into());
    assert!(said(scenario).starts_with("no user has the role `pirate`"));
    let mut scenario = scene("GET /api/v1/orders");
    scenario.records = Some(json!({"Parrot": []}));
    assert_eq!(said(scenario), "the records name `Parrot`, which is not a model of the app");
    let mut scenario = scene("GET /api/v1/orders");
    scenario.records = Some(json!({"Order": [{"colour": "red"}]}));
    assert_eq!(said(scenario), "Order has no field `colour`");
    let mut scenario = scene("action PayOrder");
    scenario.data = Some(json!({"order": 77}));
    assert_eq!(said(scenario), "no Order has the id 77, which `order` was given");
    let mut scenario = scene("job PruneDrafts");
    scenario.now = Some("teatime".into());
    assert!(said(scenario).starts_with("`teatime` is not a moment"));
}

#[test]
fn a_job_the_sync_queue_runs_once_the_writes_are_kept_fails_the_work_they_stay_kept() {
    // Laravel's sync queue runs a job handed to it once the writes are kept,
    // and when the job throws, fails it and throws again: DB::transaction
    // throws it on, so the action answers with the job's failure while its
    // writes stay kept, and what waited after the job never happens.
    let mut app = shop();
    let job = app.jobs.iter_mut().find(|job| job.name == "SendReceipt").unwrap();
    job.steps = vec![serde_json::from_value(json!({"at": "1", "step": "fail", "message": {"value": "The receipt could not be sent."}, "status": 503})).unwrap()];
    let pay = app.actions.iter_mut().find(|action| action.name == "PayOrder").unwrap();
    let after = pay.steps.iter().position(|step| step.at == "6").unwrap() + 1;
    let mut again = pay.steps.iter().find(|step| step.at == "5").unwrap().clone();
    again.at = "6.1".into();
    pay.steps.insert(after, again);

    let mut scenario = scene("POST /api/v1/orders/1/pay");
    scenario.sync_queue = true;
    let paid = play(&app, &scenario).unwrap();
    assert_eq!((status(&paid), &paid["outcome"]["body"]), (503, &json!({"message": "The receipt could not be sent."})), "{}", render(&paid));
    assert_eq!(record(&paid, "Order", 1)["status"], "paid");
    assert_eq!(states(&paid, "PayOrder:5>OrderPaid"), ["sent"]);
    assert_eq!(paid["set_off"]["mail"].as_array().unwrap().len(), 1, "{}", paid["set_off"]["mail"]);
    assert_eq!(paid["effects"]["jobs"][0]["state"], "failed");
    let cut: Vec<&Value> = paid["trace"].as_array().unwrap().iter().filter(|e| e["at"] == "PayOrder:6.1>OrderPaid").collect();
    assert_eq!((cut.len(), cut[0]["state"].as_str(), cut[0]["result"].as_str()), (1, Some("dropped"), Some("never sent: what ran before it once the writes were kept failed")));
    assert!(paid["effects"]["writes"].as_array().unwrap().iter().all(|write| write.get("undone").is_none()), "{}", paid["effects"]["writes"]);

    // On a queue of workers the job fails by itself, after the action has answered.
    let queued = tried(&app, "POST /api/v1/orders/1/pay", None, None);
    assert_eq!(status(&queued), 200, "{}", render(&queued));
    assert_eq!(queued["effects"]["jobs"][0]["state"], "failed");
    assert_eq!(queued["set_off"]["mail"].as_array().unwrap().len(), 2);
}

#[test]
fn a_write_inside_a_transaction_is_announced_once_it_is_kept() {
    // A write inside an action's transaction is announced once the writes are
    // kept, as in every language Highlevel writes: when they are undone, its
    // listeners never hear of it, and start no job for a record that never was.
    let mut app = shop();
    app.events.push(serde_json::from_value(json!({"name": "OrderItemCreated", "model": "OrderItem", "domain": "Sales", "on": "created"})).unwrap());
    app.observers.push(serde_json::from_value(json!({"name": "OrderItemObserver", "model": "OrderItem", "domain": "Sales", "announces": {"created": "OrderItemCreated"}})).unwrap());
    app.listeners.push(serde_json::from_value(json!({"name": "CountLines", "domain": "Sales", "event": "OrderItemCreated", "job": "PruneDrafts", "run": "async"})).unwrap());
    let over = tried(&app, "POST /api/v1/orders/1/add-item", None, Some(json!({"description": "Gold", "quantity": 1, "unit_price": 9990})));
    assert_eq!(status(&over), 422);
    assert!(over["effects"]["jobs"].as_array().unwrap().is_empty(), "{}", over["effects"]["jobs"]);
    let dropped: Vec<&Value> = over["trace"].as_array().unwrap().iter().filter(|e| e["kind"] == "event").collect();
    assert_eq!((dropped.len(), dropped[0]["state"].as_str(), dropped[0]["result"].as_str()), (1, Some("dropped"), Some("never announced: the writes were undone")));

    // When they are kept, it is announced after the action's last step, and its job is queued then.
    let kept = tried(&app, "POST /api/v1/orders/1/add-item", None, Some(json!({"description": "Tea", "quantity": 1, "unit_price": 5})));
    assert_eq!(status(&kept), 200, "{}", kept["outcome"]);
    let trace = kept["trace"].as_array().unwrap();
    let announced = trace.iter().position(|e| e["kind"] == "event").unwrap();
    assert_eq!(trace[announced]["result"], "the writes are kept: OrderItem #4");
    assert!(trace[..announced].iter().any(|e| e["state"] == "returned"), "after the action's last step: {trace:?}");
    assert_eq!(kept["effects"]["jobs"][0]["job"], "PruneDrafts");
}

#[test]
fn given_records_are_held_together_as_foreign_keys_hold_them() {
    let app = shop();
    // The sample lines of orders that are not among the given ones go with them.
    let mut scenario = scene("action");
    scenario.entry = vec!["action".into(), "Revenue".into()];
    scenario.records = Some(json!({"Order": [{"id": 1, "status": "paid", "total": 10}]}));
    let played = play(&app, &scenario).unwrap();
    let lines = played["scenario"]["records"]["OrderItem"].as_array().unwrap();
    assert!(lines.iter().all(|line| line["order"] == 1), "{lines:?}");
    // Across connections there is no key: page views keep their customers' ids.
    assert_eq!(played["scenario"]["records"]["PageView"].as_array().unwrap().len(), 3);
    // A given record that points to one that is not there is refused, as the database would refuse it.
    scenario.records = Some(json!({"Order": [{"id": 1, "status": "paid"}], "OrderItem": [{"id": 1, "order": 9}]}));
    let refused = play(&app, &scenario).unwrap_err();
    assert_eq!(refused, "OrderItem #1 points to Order #9, which is not among the records");
}

#[test]
fn a_test_with_no_moment_is_played_at_the_same_one_every_time() {
    let app = shop();
    let action = app.action("Revenue").unwrap();
    let case = action.tests.iter().find(|case| case.now.is_none()).unwrap();
    let played = fns::played(&app, "Revenue", case).unwrap();
    assert_eq!(played["scenario"]["now"], fns::TEST_MOMENT);
    assert_eq!(fns::sample_records(&app)["User"], played["scenario"]["records"]["User"]);
}

#[test]
fn a_yes_or_no_is_held_to_laravels_boolean() {
    // As Laravel's `boolean` takes each: in_array($value, [true, false, 0, 1, '0', '1'], true).
    for value in [json!(true), json!(false), json!(1), json!(0), json!("1"), json!("0")] {
        assert!(crate::dry::laravel_boolean(&value), "{value}");
    }
    for value in [json!("true"), json!("false"), json!("on"), json!("1.0"), json!(1.0), json!(2), json!(" 1"), json!(null), json!("")] {
        assert!(!crate::dry::laravel_boolean(&value), "{value}");
    }
}

#[test]
fn a_command_runs_its_job_here_or_hands_it_to_the_queue() {
    let app = shop();
    // By the name artisan knows it by, or its entry's.
    for entry in ["command job:prune-drafts", "command RunPruneDrafts"] {
        let ran = tried(&app, entry, None, None);
        assert_eq!(ran["outcome"], json!({"kind": "command", "exit": 0, "output": "PruneDrafts ran.\n"}));
        assert_eq!(ran["set_off"]["jobs"], json!([{"job": "PruneDrafts", "args": [], "queued": false}]));
    }
    let handed = tried(&app, "command job:prune-drafts --queue", None, None);
    assert_eq!(handed["outcome"], json!({"kind": "command", "exit": 0, "output": "PruneDrafts was handed to the queue.\n"}));
    assert_eq!(handed["set_off"]["jobs"], json!([{"job": "PruneDrafts", "args": [], "queued": true}]));
    assert!(crate::dry::render(&handed).contains("Exits with 0, saying\n  PruneDrafts was handed to the queue.\n"));
}

#[test]
fn the_scheduler_runs_what_is_due_on_the_clock_of_each_task() {
    let app = shop();
    let at = |now: &str| {
        let mut scenario = scene("schedule");
        scenario.now = Some(now.to_string());
        play(&app, &scenario).unwrap()
    };
    let daily = at("2026-01-16 02:00");
    assert_eq!(daily["outcome"], json!({"kind": "schedule", "due": ["highlevel:PruneDrafts:1"], "failed": []}));
    assert_eq!(daily["set_off"]["jobs"], json!([{"job": "PruneDrafts", "args": [], "queued": false}]));
    // Monday at 09:00 in London is 09:00 UTC in the winter and 08:00 in the summer, and is handed to the queue.
    for now in ["2026-03-23 09:00", "2026-03-30 08:00"] {
        let weekly = at(now);
        assert_eq!(weekly["outcome"]["due"], json!(["highlevel:PruneDrafts:2"]), "{now}");
        assert_eq!(weekly["set_off"]["jobs"], json!([{"job": "PruneDrafts", "args": [], "queued": true}]), "{now}");
    }
    for now in ["2026-03-23 08:00", "2026-03-30 09:00", "2026-03-31 08:00", "2026-01-16 02:01"] {
        let idle = at(now);
        assert_eq!(idle["outcome"]["due"], json!([]), "{now}");
        assert_eq!(idle["set_off"]["jobs"], json!([]), "{now}");
    }
    assert!(crate::dry::render(&at("2026-03-31 08:00")).contains("Nothing is due"));
}

#[test]
fn a_job_the_sync_queue_fails_fails_the_command_that_handed_it_over_and_its_task() {
    // Laravel's sync queue runs a job as it is handed over, and throws what
    // the job throws to whoever handed it: `job:prune-drafts --queue` fails
    // as it does run here, exiting with 1 before its line, and a scheduled
    // task fails as one that runs its job here does, which Laravel reports
    // (`ScheduledTaskFailed`) before `schedule:run` goes on to the next task.
    let mut app = shop();
    let mut tidy = serde_json::to_value(app.job("PruneDrafts").unwrap()).unwrap();
    tidy["name"] = json!("Tidy");
    app.jobs.push(serde_json::from_value(tidy).unwrap());
    let prune = app.jobs.iter_mut().find(|job| job.name == "PruneDrafts").unwrap();
    prune.steps = vec![serde_json::from_value(json!({"at": "1", "step": "fail", "message": {"value": "Drafts could not be pruned."}, "status": 503})).unwrap()];
    let mut daily = serde_json::to_value(&app.schedules[0]).unwrap();
    daily["job"] = json!("Tidy");
    app.schedules.push(serde_json::from_value(daily).unwrap());
    let on_sync = |entry: &str, now: &str| {
        let mut scenario = scene(entry);
        scenario.now = Some(now.to_string());
        scenario.sync_queue = true;
        play(&app, &scenario).unwrap()
    };

    for entry in ["command job:prune-drafts", "command job:prune-drafts --queue"] {
        let ran = on_sync(entry, NOW);
        assert_eq!(ran["outcome"], json!({"kind": "command", "exit": 1, "message": "Drafts could not be pruned."}), "{entry}");
        assert_eq!(ran["effects"]["jobs"][0]["state"], "failed", "{entry}");
    }
    // On a queue of workers the command has handed it over, and the job fails by itself.
    let handed = tried(&app, "command job:prune-drafts --queue", None, None);
    assert_eq!(handed["outcome"], json!({"kind": "command", "exit": 0, "output": "PruneDrafts was handed to the queue.\n"}));
    assert_eq!(handed["effects"]["jobs"][0]["state"], "failed");

    // Run here: the task fails, and the one after it still runs.
    let daily = on_sync("schedule", "2026-01-16 02:00");
    assert_eq!(daily["outcome"], json!({"kind": "schedule", "due": ["highlevel:PruneDrafts:1", "highlevel:Tidy:3"], "failed": ["highlevel:PruneDrafts:1"]}));
    assert_eq!(daily["set_off"]["jobs"], json!([{"job": "PruneDrafts", "args": [], "queued": false}, {"job": "Tidy", "args": [], "queued": false}]));
    let said = crate::dry::render(&daily);
    assert!(said.contains("✗ highlevel:PruneDrafts:1 fails, and the scheduler goes on\n      Drafts could not be pruned.\n"), "{said}");
    assert!(said.contains("Due: highlevel:PruneDrafts:1, highlevel:Tidy:3\nFailed: highlevel:PruneDrafts:1\n"), "{said}");
    // Handed to the sync queue: the task fails as well.
    let weekly = on_sync("schedule", "2026-03-23 09:00");
    assert_eq!(weekly["outcome"], json!({"kind": "schedule", "due": ["highlevel:PruneDrafts:2"], "failed": ["highlevel:PruneDrafts:2"]}));
    // Handed to a queue of workers, the task has done its part: the job fails by itself.
    let mut scenario = scene("schedule");
    scenario.now = Some("2026-03-23 09:00".into());
    let queued = play(&app, &scenario).unwrap();
    assert_eq!(queued["outcome"], json!({"kind": "schedule", "due": ["highlevel:PruneDrafts:2"], "failed": []}));
    assert_eq!(queued["effects"]["jobs"][0]["state"], "failed");
}

/// Each letter of `tests/letters`, as Laravel 13 rendered it (`render.php`):
/// the kits' letter writes its text and its HTML byte for byte.
#[test]
fn a_letter_is_written_byte_for_byte_as_laravel_writes_it() {
    use super::letter::{kept_line, letter_html, letter_text, MailLines, Sender};
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/letters");
    let cases: Value = serde_json::from_str(&std::fs::read_to_string(format!("{dir}/cases.json")).unwrap()).unwrap();
    let texts = |value: &Value| -> Vec<String> { value.as_array().into_iter().flatten().filter_map(Value::as_str).map(kept_line).collect() };
    let cases = cases.as_array().unwrap();
    assert!(cases.len() >= 10);
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let (intro, outro) = (texts(&case["lines"]), texts(&case["outro"]));
        let action = case["action"].as_array().map(|link| (link[0].as_str().unwrap(), link[1].as_str().unwrap()));
        let from = Sender { name: case["app"].as_str().unwrap(), url: case["url"].as_str().unwrap(), year: 2026 };
        let said = MailLines { intro: &intro, action, outro: &outro };
        let text = std::fs::read_to_string(format!("{dir}/{name}.txt")).unwrap();
        let html = std::fs::read_to_string(format!("{dir}/{name}.html")).unwrap();
        assert_eq!(letter_text(&from, &said), text, "{name}.txt");
        let written = letter_html(&from, &said);
        if written != html {
            let at = written.bytes().zip(html.bytes()).take_while(|(a, b)| a == b).count();
            panic!("{name}.html differs at byte {at}: {:?} where {:?} was expected", &written[at.saturating_sub(60)..(at + 60).min(written.len())], &html[at.saturating_sub(60)..(at + 60).min(html.len())]);
        }
    }
    // A line as `MailMessage::line` keeps it.
    assert_eq!(kept_line("  two\n  lines\r\nand\rmore  "), "two lines and more");
}

/// The shop with an action that speaks to another server, and the tests it is held to.
fn shop_that_sends(tests: Value) -> AppManifest {
    let project = Project::locate(Some(Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/shop")))).unwrap();
    let (mut source, diags) = crate::source::load(&project.sources().unwrap());
    assert!(diags.is_empty(), "{diags:?}");
    source.app.as_mut().unwrap().decl.primitives.insert("http".into(), "laravel".into());
    let action = json!({
        "name": "TellWarehouse",
        "domain": "Sales",
        "params": [{"name": "order", "type": "Order"}],
        "returns": {"type": "text"},
        "steps": [
            {"call": "secret.get", "args": ["WAREHOUSE_TOKEN"], "as": "token"},
            {"call": "http.send", "args": ["POST", "https://warehouse.test/orders", {"Authorization": {"text": "Bearer {token}"}}, {"number": "$order.number"}], "as": "first"},
            {"call": "http.send", "args": ["get", {"call": "str.join", "args": ["https://warehouse.test/orders/", "$order.number"]}, {}, null], "as": "second"},
            {"call": "json.encode", "args": [{"first": "$first.status", "second": "$second.status", "ok": "$second.ok", "id": "$second.json.id"}], "as": "told"},
            {"return": "$told"}
        ],
        "tests": tests,
    });
    source.actions.push(crate::source::Entry { file: "highlevel/actions/TellWarehouse.json".into(), decl: serde_json::from_value(action).unwrap() });
    crate::app::from_source(&source).unwrap()
}

fn problems_of(result: &Value, test: &str) -> Vec<String> {
    let tests = result["functions"][0]["tests"].as_array().unwrap();
    let found = tests.iter().find(|t| t["name"] == test).unwrap();
    found["problems"].as_array().unwrap().iter().map(|p| p.as_str().unwrap().to_string()).collect()
}

#[test]
fn a_test_says_what_an_action_sent_and_stands_in_for_the_replies() {
    let sample = sample_records(&shop());
    let order = sample["Order"].as_array().unwrap().iter().find(|r| r["id"] == 1).unwrap();
    let number = order["number"].as_str().unwrap().to_string();
    let app = shop_that_sends(json!([
        {
            "name": "sends the order, then asks after it",
            "given": {"order": 1},
            "expect": {
                "returns": "{\"first\":200,\"second\":200,\"ok\":true,\"id\":null}",
                "sends": [
                    {"method": "POST", "url": "https://warehouse.test/orders", "headers": {"authorization": "Bearer <WAREHOUSE_TOKEN>"}, "body": {"number": number}},
                    {"method": "GET", "url": format!("https://warehouse.test/orders/{number}")}
                ]
            }
        },
        {
            "name": "each request is answered in turn, and the last answer again",
            "given": {"order": 1},
            "pretend": {"http.send": [{"status": 503}, {"status": 201, "json": {"id": 7}}], "secret.get": {"WAREHOUSE_TOKEN": "t0k"}},
            "expect": {
                "returns": "{\"first\":503,\"second\":201,\"ok\":true,\"id\":7}",
                "sends": [{"method": "post", "url": "https://warehouse.test/orders", "headers": {"Authorization": "Bearer t0k"}}, {"method": "GET", "url": format!("https://warehouse.test/orders/{number}")}]
            }
        },
        {
            "name": "what was not sent is named",
            "given": {"order": 1},
            "expect": {
                "sends": [
                    {"method": "PUT", "url": "https://warehouse.test/orders", "headers": {"Authorization": "Bearer other", "X-Shop": "1"}, "body": "{}"}
                ]
            }
        }
    ]));
    let result = test(&app, Some("TellWarehouse")).unwrap();
    assert!(problems_of(&result, "sends the order, then asks after it").is_empty(), "{result:#}");
    assert!(problems_of(&result, "each request is answered in turn, and the last answer again").is_empty(), "{result:#}");
    assert_eq!(
        problems_of(&result, "what was not sent is named"),
        vec![
            "it sent 2 requests, where 1 request was expected".to_string(),
            "request 1 went to POST https://warehouse.test/orders, where PUT https://warehouse.test/orders was expected".to_string(),
            "request 1 had Authorization “Bearer <WAREHOUSE_TOKEN>”, where “Bearer other” was expected".to_string(),
            "request 1 had X-Shop not set, where “1” was expected".to_string(),
            format!("request 1 sent {{\"number\":\"{number}\"}}, where {{}} was expected"),
        ]
    );
}
