//! Functions by themselves: any function called with arguments, and the
//! tests of an action played one by one and held against what they expect.
//! Both are dry runs: nothing is written, sent or queued.

use super::steps::{Run, Why};
use super::values::{date_text, day_text, parse_date, V};
use super::world;
use super::{answer_json, caller_of, object, play, Scenario};
use crate::app::{AppManifest, Expect, ParamInfo, TestCase, TypeInfo};
use crate::stdlib;
use serde_json::{json, Map, Value};

/// The arguments by the name of their parameter: given by name, or in order.
fn named(params: &[String], args: &[Value], data: &Option<Value>, name: &str) -> Result<Map<String, Value>, String> {
    let mut out = object(data, "--data")?;
    if let Some(unknown) = out.keys().find(|key| !params.contains(key)) {
        return Err(format!("`{name}` takes no `{unknown}`. It takes: {}", if params.is_empty() { "nothing".to_string() } else { params.join(", ") }));
    }
    if args.len() > params.len() {
        return Err(format!("`{name}` takes {} argument{}, and {} were given", params.len(), if params.len() == 1 { "" } else { "s" }, args.len()));
    }
    for (param, value) in params.iter().zip(args) {
        out.insert(param.clone(), value.clone());
    }
    Ok(out)
}

/// Call one function with arguments: a standard one, a native one, or an
/// action. An action is played as `try action` plays it.
pub fn call(app: &AppManifest, name: &str, args: &[Value], scenario: &Scenario) -> Result<Value, String> {
    if let Some(action) = app.action(name) {
        let params: Vec<String> = action.params.iter().map(|p| p.name.clone()).collect();
        let data = named(&params, args, &scenario.data, name)?;
        let played = Scenario { entry: vec!["action".into(), name.into()], data: Some(Value::Object(data)), who: scenario.who.clone(), records: scenario.records.clone(), pretend: scenario.pretend.clone(), now: scenario.now.clone(), sync_queue: scenario.sync_queue };
        return play(app, &played);
    }
    // What it takes, as a parameter list: a standard function's is written with it, a native one's is declared.
    let (kind, params, returns): (&str, Vec<ParamInfo>, Option<TypeInfo>) = match (stdlib::find(name), app.service(name)) {
        (Some(standard), _) => {
            let param = |(name, ty): &(&str, &str)| ParamInfo { name: name.to_string(), kind: if *ty == "list" { "any".to_string() } else { ty.trim_end_matches('?').to_string() }, optional: ty.ends_with('?'), list: *ty == "list" };
            let returns = standard.returns.map(|ty| TypeInfo { kind: ty.trim_end_matches('?').trim_end_matches("[]").to_string(), optional: ty.ends_with('?'), list: ty.ends_with("[]") });
            ("standard", standard.params.iter().map(param).collect(), returns)
        }
        (None, Some(native)) => ("native", native.params.clone(), native.returns.clone()),
        (None, None) => return Err(format!("there is no function `{name}`. `highlevel functions` lists them")),
    };
    let now = match &scenario.now {
        Some(text) => parse_date(text).ok_or_else(|| format!("`{text}` is not a moment. Write it as 2026-03-14 or 2026-03-14 09:30"))?,
        None => std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0),
    };
    let mut world = world::sample(app, now);
    world::give(app, &mut world, &object(&scenario.records, "--records")?, now)?;
    let names: Vec<String> = params.iter().map(|p| p.name.clone()).collect();
    let given = named(&names, args, &scenario.data, name)?;
    let caller = caller_of(&world, scenario.who.as_deref(), None, None, false)?;
    let mut run = Run::new(app, world, now, caller, object(&scenario.pretend, "--pretend")?);
    let values: Vec<V> = params.iter().map(|p| run.typed(&p.kind, p.list, given.get(&p.name).unwrap_or(&Value::Null))).collect();
    let outcome = match run.call_with(name, values) {
        Ok(value) => json!({ "kind": "returned", "value": answer_json(&run, &value), "shown": run.show(&value) }),
        Err(failure) => json!({ "kind": "failed", "message": failure.message, "status": failure.status, "broke": failure.why == Why::Broken }),
    };
    let inputs: Vec<Value> = params.iter().map(|p| json!({ "name": p.name, "type": p.kind, "required": !p.optional, "in": "arguments" })).collect();
    Ok(json!({
        "ok": true,
        "entry": { "kind": "function", "function": name, "of": kind, "inputs": inputs, "returns": returns },
        "scenario": { "as": Value::Null, "data": given, "now": date_text(now), "today": day_text(now) },
        "outcome": outcome,
        "trace": [],
        "effects": { "writes": run.writes, "told": run.told, "jobs": run.jobs, "logs": run.logs, "other": run.other },
        "pretended": run.pretended,
    }))
}

// ------------------------------------------------------------------ tests

fn number_of(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// Whether what came back is what was expected. Of an object, the keys that
/// were named; a number is a number however it is written; a moment is a
/// moment in either way of writing it.
fn fits(want: &Value, got: &Value) -> bool {
    match (want, got) {
        (Value::Object(want), Value::Object(got)) => want.iter().all(|(key, value)| got.get(key).or_else(|| got.get(&format!("{key}_id"))).is_some_and(|found| fits(value, found))),
        (Value::Array(want), Value::Array(got)) => want.len() == got.len() && want.iter().zip(got).all(|(w, g)| fits(w, g)),
        (Value::String(w), Value::String(g)) => w == g || matches!((parse_date(w), parse_date(g)), (Some(a), Some(b)) if a == b),
        (Value::Number(_), _) | (_, Value::Number(_)) => matches!((number_of(want), number_of(got)), (Some(a), Some(b)) if (a - b).abs() < 1e-9),
        _ => want == got,
    }
}

fn written(value: &Value) -> String {
    match value {
        Value::String(text) => format!("“{text}”"),
        Value::Null => "nothing".to_string(),
        other => other.to_string(),
    }
}

fn listed(names: &[String]) -> String {
    if names.is_empty() {
        "none".to_string()
    } else {
        names.join(", ")
    }
}

/// What is not as the test expects, in words. Empty when it passes.
fn compare(expect: &Expect, result: &Value) -> Vec<String> {
    let mut problems = Vec::new();
    let outcome = &result["outcome"];
    let failed = outcome["kind"] == "failed";
    let message = outcome["message"].as_str().unwrap_or_default();
    match (&expect.fails, failed) {
        (Some(want), true) => {
            if want != message {
                problems.push(format!("it refused with “{message}”, where “{want}” was expected"));
            }
            if let Some(status) = expect.status.filter(|status| outcome["status"] != *status) {
                problems.push(format!("it refused with status {}, where {status} was expected", outcome["status"]));
            }
        }
        (Some(want), false) => problems.push(format!("it did not refuse, where “{want}” was expected")),
        (None, true) if outcome["broke"] == true => problems.push(format!("the code would throw: {message}")),
        (None, true) => problems.push(format!("it refused with “{message}”")),
        (None, false) => {}
    }
    if let Some(want) = expect.returns.as_ref().filter(|_| !failed) {
        let got = &outcome["value"];
        match (want, got) {
            // Of a record, the fields that differ are named, not the whole of it.
            (Value::Object(want), Value::Object(got)) => {
                for (key, value) in want {
                    let found = got.get(key).or_else(|| got.get(&format!("{key}_id"))).unwrap_or(&Value::Null);
                    if !fits(value, found) {
                        problems.push(format!("it gave back {key} {}, where {} was expected", written(found), written(value)));
                    }
                }
            }
            _ if !fits(want, got) => problems.push(format!("it gave back {}, where {} was expected", written(got), written(want))),
            _ => {}
        }
    }
    for (model, rows) in expect.records.iter().flatten() {
        for want in rows.as_array().into_iter().flatten().filter_map(Value::as_object) {
            let id = want.get("id").and_then(Value::as_u64).unwrap_or(0);
            let found = result["records"][model].as_array().into_iter().flatten().find(|row| row["id"].as_u64() == Some(id));
            let Some(found) = found else {
                problems.push(format!("{model} #{id} is not there afterwards"));
                continue;
            };
            for (key, value) in want.iter().filter(|(key, _)| *key != "id") {
                let got = found.get(key).or_else(|| found.get(key.trim_end_matches("_id"))).unwrap_or(&Value::Null);
                if !fits(value, got) {
                    problems.push(format!("{model} #{id}: {key} is {}, where {} was expected", written(got), written(value)));
                }
            }
        }
    }
    let names = |list: &Value, key: &str, skip: &str| -> Vec<String> {
        list.as_array().into_iter().flatten().filter(|item| item["state"] != skip).filter_map(|item| item[key].as_str().map(str::to_string)).collect()
    };
    if let Some(want) = &expect.tells {
        let got = names(&result["effects"]["told"], "notification", "dropped");
        if got != *want {
            problems.push(format!("it sent {}, where {} was expected", listed(&got), listed(want)));
        }
    }
    if let Some(want) = &expect.starts {
        let got = names(&result["effects"]["jobs"], "job", "dropped");
        if got != *want {
            problems.push(format!("it started {}, where {} was expected", listed(&got), listed(want)));
        }
    }
    if let Some(want) = &expect.sends {
        let got: Vec<&Value> = result["effects"]["other"].as_array().into_iter().flatten().filter(|o| o["function"] == "http.send").map(|o| &o["request"]).collect();
        problems.extend(sent_problems(want, &got));
    }
    problems
}

fn requests(n: usize) -> String {
    if n == 1 { "1 request".to_string() } else { format!("{n} requests") }
}

/// A header's value or a body as the test and the request write it: a text as it is.
fn as_written(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => super::values::json_text(other),
    }
}

/// What the requests sent with `http.send` are not, of what a test expects of them.
fn sent_problems(want: &[crate::app::Sent], got: &[&Value]) -> Vec<String> {
    let mut problems = Vec::new();
    if want.len() != got.len() {
        problems.push(format!("it sent {}, where {} {} expected", requests(got.len()), requests(want.len()), if want.len() == 1 { "was" } else { "were" }));
    }
    for (at, (want, got)) in want.iter().zip(got).enumerate() {
        let n = at + 1;
        let (method, url) = (got["method"].as_str().unwrap_or_default(), got["url"].as_str().unwrap_or_default());
        if !want.method.eq_ignore_ascii_case(method) || want.url != url {
            problems.push(format!("request {n} went to {method} {url}, where {} {} was expected", want.method.to_uppercase(), want.url));
        }
        for (name, value) in want.headers.iter().flatten() {
            let had = got["headers"].as_object().and_then(|headers| headers.iter().find(|(key, _)| key.eq_ignore_ascii_case(name))).map(|(_, v)| as_written(v));
            if had.as_deref() != Some(as_written(value).as_str()) {
                problems.push(format!("request {n} had {name} {}, where {} was expected", had.map(|v| format!("“{v}”")).unwrap_or_else(|| "not set".into()), written(value)));
            }
        }
        if let Some(body) = &want.body {
            let sent = &got["body"];
            let fit = match (body, sent) {
                (Value::String(w), Value::String(g)) => w == g,
                (Value::String(_), _) | (_, Value::String(_)) => false,
                _ => fits(body, sent),
            };
            if !fit {
                problems.push(format!("request {n} sent {}, where {} was expected", as_written(sent), as_written(body)));
            }
        }
    }
    problems
}

/// The moment a test is played at when it names none, so that it plays the
/// same way every time, here and as the generated app's test.
pub const TEST_MOMENT: &str = "2026-01-15 09:00:00";

/// The records a test starts from when it gives none, at the moment it is
/// played when it names none.
pub fn sample_records(app: &AppManifest) -> Value {
    world::sample(app, parse_date(TEST_MOMENT).unwrap_or(0)).to_json()
}

/// One test of an action, played: where it started, what it was given and
/// what was stood in for, as well as what came of it.
pub fn played(app: &AppManifest, action: &str, case: &TestCase) -> Result<Value, String> {
    let scenario = Scenario {
        entry: vec!["action".into(), action.to_string()],
        who: case.who.clone(),
        data: Some(Value::Object(case.given.clone())),
        records: case.records.clone().map(Value::Object),
        pretend: case.pretend.clone().map(Value::Object),
        now: Some(case.now.clone().unwrap_or_else(|| TEST_MOMENT.to_string())),
        sync_queue: false,
    };
    play(app, &scenario)
}

/// Play the tests of one action, or of every action.
pub fn test(app: &AppManifest, only: Option<&str>) -> Result<Value, String> {
    if let Some(name) = only.filter(|name| app.action(name).is_none()) {
        return Err(if stdlib::find(name).is_some() || app.service(name).is_some() {
            format!("`{name}` is not an action: tests are written for actions. `highlevel fn call {name} …` calls it")
        } else {
            format!("there is no action `{name}`")
        });
    }
    let mut functions = Vec::new();
    let (mut passed, mut failed) = (0, 0);
    let mut untested = Vec::new();
    for action in app.actions.iter().filter(|a| only.is_none_or(|name| a.name == name)) {
        if action.tests.is_empty() {
            untested.push(action.name.clone());
        }
        let mut tests = Vec::new();
        for case in &action.tests {
            let (problems, outcome) = match played(app, &action.name, case) {
                Ok(result) => (compare(&case.expect, &result), result["outcome"].clone()),
                Err(message) => (vec![format!("it cannot be played: {message}")], Value::Null),
            };
            if problems.is_empty() {
                passed += 1;
            } else {
                failed += 1;
            }
            tests.push(json!({ "name": case.name, "ok": problems.is_empty(), "problems": problems, "outcome": outcome }));
        }
        functions.push(json!({ "function": action.name, "tests": tests }));
    }
    Ok(json!({ "ok": failed == 0, "passed": passed, "failed": failed, "functions": functions, "untested": untested }))
}

/// The result of the tests as text, for the terminal.
pub fn render_tests(result: &Value) -> String {
    let mut out = String::new();
    for function in result["functions"].as_array().into_iter().flatten() {
        out.push_str(&format!("{}\n", function["function"].as_str().unwrap_or_default()));
        let tests = function["tests"].as_array().cloned().unwrap_or_default();
        if tests.is_empty() {
            out.push_str("  – no tests\n");
        }
        for test in &tests {
            out.push_str(&format!("  {} {}\n", if test["ok"] == true { "✓" } else { "✗" }, test["name"].as_str().unwrap_or_default()));
            for problem in test["problems"].as_array().into_iter().flatten() {
                out.push_str(&format!("      {}\n", problem.as_str().unwrap_or_default()));
            }
        }
    }
    let (passed, failed) = (result["passed"].as_u64().unwrap_or(0), result["failed"].as_u64().unwrap_or(0));
    out.push_str(&match (passed, failed) {
        (0, 0) => "\nNo action has a test yet. Add one with `highlevel add test`.\n".to_string(),
        (passed, 0) => format!("\n{passed} passed.\n"),
        (passed, failed) => format!("\n{passed} passed, {failed} failed.\n"),
    });
    out
}

/// The answer of a call as text, for the terminal.
pub fn render_call(result: &Value) -> String {
    if result["entry"]["kind"] != "function" {
        return super::render(result);
    }
    let outcome = &result["outcome"];
    let mut out = match outcome["kind"].as_str() {
        Some("returned") => match &outcome["value"] {
            Value::Null => "nothing\n".to_string(),
            Value::String(text) => format!("{text}\n"),
            other => format!("{}\n", serde_json::to_string_pretty(other).unwrap_or_default()),
        },
        _ => format!("It fails: {}\n", outcome["message"].as_str().unwrap_or_default()),
    };
    for stood in result["pretended"].as_array().into_iter().flatten() {
        out.push_str(&format!("\n{} is not run here: {} `--pretend` says what it returns.\n", stood["function"].as_str().unwrap_or_default(), stood["why"].as_str().unwrap_or_default()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_came_back_fits_what_was_expected() {
        assert!(fits(&json!(120), &json!("120.00")));
        assert!(fits(&json!("120.00"), &json!(120)));
        assert!(!fits(&json!(120), &json!("121.00")));
        assert!(fits(&json!({"status": "paid"}), &json!({"id": 1, "status": "paid", "total": "9.00"})));
        assert!(fits(&json!({"customer": 2}), &json!({"customer_id": 2})));
        assert!(!fits(&json!({"status": "paid"}), &json!({"status": "draft"})));
        assert!(fits(&json!("2026-03-14 09:30"), &json!("2026-03-14T09:30:00.000000Z")));
        assert!(fits(&json!([1, "a"]), &json!([1.0, "a"])));
        assert!(!fits(&json!([1]), &json!([1, 2])));
        assert!(fits(&json!(true), &json!(true)) && !fits(&json!("a"), &json!("b")));
    }
}
