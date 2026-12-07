//! The conformance suite: the dry runs' cases, played over HTTP against a
//! running app in any language. Every case starts from the same records at
//! the same moment, and what the app answers, and the records it keeps, are
//! held to what the dry run answers and keeps.

// Not yet called: `highlevel conform` wires these up once each port's side
// of the contract (records, clock, signing in) is settled.
#![allow(dead_code)]

use crate::app::AppManifest;
use crate::dry::{play, Scenario, TEST_MOMENT};
use serde_json::{Map, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

/// One request, and what the dry run answers it with.
#[derive(Debug, Clone)]
pub struct Case {
    /// `POST /api/v1/orders/1/pay as Ada Lovelace (admin)`.
    pub name: String,
    pub method: String,
    pub path: String,
    /// The user it is sent as; none for a guest.
    pub who: Option<u64>,
    /// What is sent: the body, or the query of a `GET`.
    pub data: Value,
    pub status: u64,
    pub body: Value,
    /// The records afterwards, model by model.
    pub records: Value,
    /// The functions the dry run stood in for: the app runs them for real.
    pub pretended: Vec<String>,
}

impl Case {
    /// A request that can change records: the app starts again from the records after it.
    pub fn writes(&self) -> bool {
        self.method != "GET"
    }
}

/// Every endpoint, as a guest and as each user of the sample, sending what fits.
pub fn cases(app: &AppManifest) -> Vec<Case> {
    let mut out = Vec::new();
    for route in &app.routes {
        let path = route.path.replace("{id}", "1");
        let entry = vec![route.method.clone(), path.clone()];
        let first = match play(app, &scenario(&entry, Some("guest".into()))) {
            Ok(first) => first,
            Err(_) => continue,
        };
        let mut callers: Vec<(Option<u64>, String)> = vec![(None, "a guest".into())];
        for user in first["scenario"]["users"].as_array().into_iter().flatten() {
            if let (Some(id), Some(name)) = (user["id"].as_u64(), user["name"].as_str()) {
                callers.push((Some(id), name.to_string()));
            }
        }
        for (who, name) in callers {
            let played = if who.is_none() { Ok(first.clone()) } else { play(app, &scenario(&entry, who.map(|id| id.to_string()))) };
            let Ok(played) = played else { continue };
            let outcome = &played["outcome"];
            let Some(status) = outcome["status"].as_u64() else { continue };
            out.push(Case {
                name: format!("{} {} as {name}", route.method, path),
                method: route.method.clone(),
                path: path.clone(),
                who,
                data: played["scenario"]["data"].clone(),
                status,
                body: outcome["body"].clone(),
                records: played["records"].clone(),
                pretended: played["pretended"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|p| p["function"].as_str().map(str::to_string))
                    .collect(),
            });
        }
    }
    out
}

fn scenario(entry: &[String], who: Option<String>) -> Scenario {
    Scenario { entry: entry.to_vec(), who, now: Some(TEST_MOMENT.to_string()), ..Scenario::default() }
}

// ---------------------------------------------------------------- holding

/// Whether what the app gave fits what the dry run gives: the same, but a
/// moment written either way, an address in full or signed for a while, and
/// a relation by its key where the dry run names the relation. What the
/// dry run leaves out of a record is not held.
pub fn fits(want: &Value, got: &Value) -> bool {
    match (want, got) {
        (Value::Object(want), _) if !want.is_empty() => {
            let Value::Object(got) = got else { return false };
            want.iter().all(|(key, value)| {
                let found = got.get(key).or_else(|| got.get(&format!("{key}_id"))).unwrap_or(&Value::Null);
                fits(value, found)
            })
        }
        (Value::Array(want), Value::Array(got)) => want.len() == got.len() && want.iter().zip(got).all(|(w, g)| fits(w, g)),
        (Value::String(want), Value::String(got)) => want == got || same_moment(want, got) || same_place(want, got),
        (Value::Number(_), _) | (_, Value::Number(_)) => match (number(want), number(got)) {
            (Some(w), Some(g)) => (w - g).abs() < 1e-9,
            _ => false,
        },
        _ => want == got,
    }
}

fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// `2026-01-15 09:00:00` and `2026-01-15T09:00:00.000000Z` are the same moment.
fn same_moment(one: &str, other: &str) -> bool {
    match (moment(one), moment(other)) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

/// A moment to the second, in UTC, from the ways the languages write one.
fn moment(text: &str) -> Option<(String, String)> {
    let bytes = text.as_bytes();
    if bytes.len() < 10 || !(bytes[..4].iter().all(u8::is_ascii_digit) && bytes[4] == b'-' && bytes[7] == b'-') {
        return None;
    }
    let date = text[..10].to_string();
    let rest = &text[10..];
    if rest.is_empty() {
        return Some((date, "00:00:00".into()));
    }
    let rest = rest.strip_prefix('T').or_else(|| rest.strip_prefix(' '))?;
    if rest.len() < 8 {
        return None;
    }
    let time = rest[..8].to_string();
    // What follows the seconds: a fraction, then UTC (`Z`, `+00:00`) or nothing.
    let tail = rest[8..].trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    if !matches!(tail, "" | "Z" | "+00:00" | "+0000" | "UTC") {
        return None;
    }
    Some((date, time))
}

/// `/orders/1` and `http://127.0.0.1:8123/orders/1`, or the same signed for a while.
fn same_place(path: &str, url: &str) -> bool {
    if !path.starts_with('/') {
        return false;
    }
    let Some(after) = url.split_once("://").map(|(_, rest)| rest) else { return false };
    let Some(at) = after.find('/') else { return false };
    let full = &after[at..];
    full == path || (full.contains("signature=") && full.split('?').next() == Some(path))
}

// ---------------------------------------------------------------- HTTP

/// An answer, as the app sent it.
#[derive(Debug, Clone)]
pub struct Answer {
    pub status: u64,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Answer {
    pub fn json(&self) -> Value {
        if self.body.iter().all(u8::is_ascii_whitespace) {
            return Value::Null;
        }
        serde_json::from_slice(&self.body).unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&self.body).into_owned()))
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(key, _)| key.eq_ignore_ascii_case(name)).map(|(_, value)| value.as_str())
    }
}

/// Send one request to `host:port` and read the whole answer.
pub fn send(address: &str, method: &str, path: &str, headers: &[(&str, &str)], body: Option<&[u8]>) -> Result<Answer, String> {
    let mut stream = TcpStream::connect(address).map_err(|e| format!("{address} cannot be reached: {e}"))?;
    stream.set_read_timeout(Some(Duration::from_secs(60))).ok();
    let mut request = format!("{method} {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\nAccept: application/json\r\n");
    for (key, value) in headers {
        request.push_str(&format!("{key}: {value}\r\n"));
    }
    let body = body.unwrap_or_default();
    if !body.is_empty() || !matches!(method, "GET" | "HEAD") {
        request.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    request.push_str("\r\n");
    stream.write_all(request.as_bytes()).and_then(|_| stream.write_all(body)).map_err(|e| format!("{method} {path}: {e}"))?;

    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).map_err(|e| format!("{method} {path}: {e}"))?;
    let status = line.split_whitespace().nth(1).and_then(|s| s.parse().ok()).ok_or_else(|| format!("{method} {path}: no status in `{}`", line.trim()))?;
    let mut headers = Vec::new();
    loop {
        line.clear();
        reader.read_line(&mut line).map_err(|e| format!("{method} {path}: {e}"))?;
        let text = line.trim_end();
        if text.is_empty() {
            break;
        }
        if let Some((key, value)) = text.split_once(':') {
            headers.push((key.trim().to_string(), value.trim().to_string()));
        }
    }
    let chunked = headers.iter().any(|(k, v)| k.eq_ignore_ascii_case("transfer-encoding") && v.eq_ignore_ascii_case("chunked"));
    let length = headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("content-length")).and_then(|(_, v)| v.parse::<usize>().ok());
    let mut body = Vec::new();
    if chunked {
        loop {
            line.clear();
            reader.read_line(&mut line).map_err(|e| format!("{method} {path}: {e}"))?;
            let size = usize::from_str_radix(line.trim().split(';').next().unwrap_or("0"), 16).unwrap_or(0);
            if size == 0 {
                break;
            }
            let mut chunk = vec![0; size];
            reader.read_exact(&mut chunk).map_err(|e| format!("{method} {path}: {e}"))?;
            body.extend_from_slice(&chunk);
            line.clear();
            reader.read_line(&mut line).ok();
        }
    } else if let Some(length) = length {
        body.resize(length, 0);
        reader.read_exact(&mut body).map_err(|e| format!("{method} {path}: {e}"))?;
    } else {
        reader.read_to_end(&mut body).map_err(|e| format!("{method} {path}: {e}"))?;
    }
    Ok(Answer { status, headers, body })
}

/// A query string from what a `GET` sends: `status=paid&sort=-total`.
pub fn query(data: &Value) -> String {
    let Some(map) = data.as_object() else { return String::new() };
    let mut parts = Vec::new();
    for (key, value) in map {
        match value {
            Value::Array(items) => parts.extend(items.iter().map(|item| format!("{}[]={}", encode(key), encode(&plain(item))))),
            Value::Null => {}
            other => parts.push(format!("{}={}", encode(key), encode(&plain(other)))),
        }
    }
    parts.join("&")
}

fn plain(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Bool(true) => "1".into(),
        Value::Bool(false) => "0".into(),
        other => other.to_string(),
    }
}

fn encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(byte as char),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// What is wrong between what the dry run gives and what the app gave, for the report.
pub fn difference(want: &Value, got: &Value, at: &str, out: &mut Vec<String>) {
    match (want, got) {
        (Value::Object(want), Value::Object(got)) if !want.is_empty() => {
            for (key, value) in want {
                let found = got.get(key).or_else(|| got.get(&format!("{key}_id"))).unwrap_or(&Value::Null);
                difference(value, found, &format!("{at}.{key}"), out);
            }
        }
        (Value::Array(w), Value::Array(g)) if w.len() == g.len() => {
            for (i, (w, g)) in w.iter().zip(g).enumerate() {
                difference(w, g, &format!("{at}[{i}]"), out);
            }
        }
        _ if fits(want, got) => {}
        _ => out.push(format!("{}: {} where {} was expected", if at.is_empty() { "the body" } else { at.trim_start_matches('.') }, short(got), short(want))),
    }
}

fn short(value: &Value) -> String {
    let text = if value.is_null() { "nothing".to_string() } else { value.to_string() };
    if text.chars().count() > 120 {
        format!("{}…", text.chars().take(120).collect::<String>())
    } else {
        text
    }
}

/// The records by model as one map, for comparing.
pub fn by_model(records: &Value) -> Map<String, Value> {
    records.as_object().cloned().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_moment_fits_however_a_language_writes_it() {
        assert!(fits(&json!("2026-01-15 09:00:00"), &json!("2026-01-15T09:00:00.000000Z")));
        assert!(fits(&json!("2026-01-15T09:00:00.000000Z"), &json!("2026-01-15T09:00:00Z")));
        assert!(fits(&json!("2026-01-15"), &json!("2026-01-15T00:00:00+00:00")));
        assert!(!fits(&json!("2026-01-15 09:00:00"), &json!("2026-01-15T09:00:01Z")));
        // A moment in another zone is not taken for UTC.
        assert!(!fits(&json!("2026-01-15 09:00:00"), &json!("2026-01-15T09:00:00+02:00")));
    }

    #[test]
    fn a_record_fits_on_what_the_dry_run_holds() {
        let want = json!({"id": 1, "total": "120.00", "customer": 1});
        assert!(fits(&want, &json!({"id": 1, "total": "120.00", "customer_id": 1, "note": "x"})));
        assert!(fits(&json!({"total": 120}), &json!({"total": "120.00"})));
        assert!(!fits(&want, &json!({"id": 1, "total": "120.01", "customer_id": 1})));
        assert!(!fits(&json!([1, 2]), &json!([1, 2, 3])));
        let mut out = Vec::new();
        difference(&json!({"data": {"status": "paid"}}), &json!({"data": {"status": "draft"}}), "", &mut out);
        assert_eq!(out, vec![r#"data.status: "draft" where "paid" was expected"#]);
    }

    #[test]
    fn an_address_fits_in_full_or_signed() {
        assert!(fits(&json!("/files/a.jpg"), &json!("http://127.0.0.1:8123/files/a.jpg")));
        assert!(fits(&json!("/files/a.jpg"), &json!("http://127.0.0.1:8123/files/a.jpg?expires=1&signature=ab")));
        assert!(!fits(&json!("/files/a.jpg"), &json!("http://127.0.0.1:8123/files/b.jpg")));
    }

    #[test]
    fn a_query_is_written_as_the_frameworks_read_it() {
        assert_eq!(query(&json!({"status": ["paid", "draft"], "sort": "-total", "search": "ada lovelace"})), "status[]=paid&status[]=draft&sort=-total&search=ada%20lovelace");
    }
}
