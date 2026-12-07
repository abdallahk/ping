//! The bell in the app's header, played as the dry run plays a page: the
//! notifications Laravel keeps for users in its `notifications` table, and
//! what the bell's routes answer and keep, as PHP's `NotificationsController`
//! serves them (and Go's and Rust's bell, after it).
//!
//! A user reaches only their own notifications: those kept under Laravel's
//! name for a user and the user's id. The list is the newest first, twenty
//! at a time, the next page after a cursor; one can be marked read or unread
//! again, all of them read, or one deleted. Each write answers with how many
//! are unread, and one that is not the user's is not found.

use super::values::{date_text, parse_date};
use crate::app::AppManifest;
use serde_json::{json, Map, Value};

/// The records' name for the notifications kept, as PHP names their model in
/// its messages: `No query results for model [DatabaseNotification] …`.
pub const STORED: &str = "DatabaseNotification";

/// The table Laravel keeps them in.
pub const TABLE: &str = "notifications";

/// What a user's notifications are kept under: Laravel's name for a user.
pub const USER_TYPE: &str = "App\\Models\\User";

/// How many the bell lists a page.
pub const PER_PAGE: usize = 20;

/// The tones a notice can have, as the app's callouts have them.
const TONES: [&str; 4] = ["info", "success", "warning", "danger"];

const HOUR: i64 = 3_600;

/// How many notifications the first user has: more than a page, so that the
/// list is held to its size and its cursor.
const FIRST_USERS: usize = 23;

// ---------------------------------------------------------------- records

/// The notifications kept when the pages' tests start, by id as a database
/// gives them back: more than a page of them for the first user, read and
/// unread, a few for the second, none for the others, and one kept for a
/// record of another kind that has the first user's id. Most carry the notice
/// the app's own notifications give the bell; some carry none, or a title
/// that is blank, a link that runs, one that goes nowhere and a tone the bell
/// does not have, so that each is listed as the bell lists it; one is of a
/// class whose name has an acronym. Two are made at the same moment, at the
/// edge of the first page. Nothing where the app keeps no notice for a user.
pub fn sample(app: &AppManifest, records: &Value, now: i64) -> Vec<Value> {
    let classes: Vec<(String, String)> = app
        .notifications
        .iter()
        .filter(|n| n.to == super::USER && n.notice.is_some() && n.via.iter().any(|v| v == "database"))
        .map(|n| (crate::gen::php::notification_class_name(n), headline(&n.name)))
        .collect();
    let users: Vec<u64> = records[super::USER].as_array().into_iter().flatten().filter_map(|u| u["id"].as_u64()).collect();
    if classes.is_empty() || users.is_empty() {
        return Vec::new();
    }
    let mut rows = Vec::new();
    let mut seed = 0u64;
    let mut kept = |to_type: &str, to: u64, class: &str, data: Value, made: i64, read: Option<i64>| {
        seed += 1;
        let made = date_text(made);
        let read = read.map(date_text);
        rows.push(json!({
            "id": uuid(seed),
            "type": class,
            "notifiable_type": to_type,
            "notifiable_id": to,
            "data": data,
            "read_at": read,
            "created_at": made,
            "updated_at": read.clone().unwrap_or_else(|| made.clone()),
        }));
    };
    let notice = |title: &str, n: usize, tone: &str| {
        json!({"id": n, "notice": {"title": format!("{title} #{n}"), "body": format!("Number {n} is ready to see."), "url": format!("/notices/{n}"), "tone": tone}})
    };
    let first = users[0];
    let at = |i: usize| now - (i as i64 + 1) * 3 * HOUR - (i as i64 * 7 % 5) * 60;
    for i in 0..FIRST_USERS {
        let n = i + 1;
        let (class, title) = &classes[i % classes.len()];
        // The twentieth and twenty-first are made at the same moment: the cursor tells them apart by id.
        let made = if i == PER_PAGE { at(PER_PAGE - 1) } else { at(i) };
        let read = (i % 3 == 1).then(|| (made + HOUR).min(now));
        let (class, data) = match i {
            // Kept by code of the app's own, without a notice: called after its class.
            2 => (class.clone(), json!({"id": n})),
            // A class of no notice, with an acronym in its name, and nothing kept with it.
            5 => ("App\\Notifications\\InvoicePaidHTMLNotice".to_string(), json!({})),
            8 => (class.clone(), json!({"notice": {"title": "  ", "body": "Crème brûlée is on its way.", "url": "javascript:alert(1)", "tone": "loud"}})),
            11 => (class.clone(), json!({"notice": {"title": format!("{title} #{n}"), "url": format!("https://shop.test/notices/{n}"), "tone": "warning"}})),
            14 => (class.clone(), json!({"notice": {"title": format!("{title} #{n}"), "body": "", "url": format!("notices/{n}"), "tone": "info"}})),
            _ => (class.clone(), notice(title, n, "success")),
        };
        kept(USER_TYPE, first, &class, data, made, read);
    }
    if let Some(&second) = users.get(1) {
        let (class, title) = &classes[0];
        kept(USER_TYPE, second, class, notice(title, 31, "success"), now - 2 * HOUR, None);
        kept(USER_TYPE, second, class, notice(title, 32, "danger"), now - 5 * HOUR, Some(now - 4 * HOUR));
        kept(USER_TYPE, second, class, notice(title, 33, "info"), now - 30 * HOUR, None);
    }
    // The newest of all, kept for a record of another kind with the first user's id: no user's.
    let other = other_kind(app);
    let (class, title) = &classes[0];
    kept(&other, first, class, notice(title, 41, "success"), now - HOUR, None);
    sorted(rows)
}

/// The rows by id, as a database gives them back.
pub fn sorted(mut rows: Vec<Value>) -> Vec<Value> {
    rows.sort_by(|a, b| text(&a["id"]).cmp(text(&b["id"])));
    rows
}

/// A model of the app's that is notified, other than a user, as Laravel names
/// it; else the first model, or a model the app has not.
fn other_kind(app: &AppManifest) -> String {
    let entity = app
        .notifications
        .iter()
        .find(|n| n.to != super::USER)
        .and_then(|n| app.entity(&n.to))
        .or_else(|| app.entities.first());
    match entity {
        Some(e) => match &e.domain {
            Some(domain) => format!("App\\Domains\\{domain}\\Models\\{}", e.name),
            None => format!("App\\Models\\{}", e.name),
        },
        None => "App\\Models\\Team".to_string(),
    }
}

/// A UUID as Laravel makes one, lowercase, made from a number: the same each
/// run, and in no order of the number's.
fn uuid(seed: u64) -> String {
    // SplitMix64, twice.
    let mix = |mut z: u64| {
        z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };
    let (high, low) = (mix(seed), mix(seed ^ 0xA5A5_A5A5_A5A5_A5A5));
    let version = (high & !0xF000) | 0x4000;
    let variant = (low & 0x3FFF_FFFF_FFFF_FFFF) | 0x8000_0000_0000_0000;
    format!("{:08x}-{:04x}-{:04x}-{:04x}-{:012x}", version >> 32, (version >> 16) & 0xFFFF, version & 0xFFFF, variant >> 48, variant & 0xFFFF_FFFF_FFFF)
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

/// The users of the records, each with their id and as a case names them:
/// `Ada Lovelace (admin)`.
pub fn users(records: &Value) -> Vec<(u64, String)> {
    records[super::USER]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|u| Some((u["id"].as_u64()?, super::person(u.as_object()?))))
        .collect()
}

// ---------------------------------------------------------------- answers

/// A user's own notifications: those kept under a user's name and their id.
fn mine(row: &Value, user: u64) -> bool {
    row["notifiable_type"] == USER_TYPE && row["notifiable_id"].as_u64() == Some(user)
}

fn unread(rows: &[Value], user: u64) -> usize {
    rows.iter().filter(|r| mine(r, user) && r["read_at"].is_null()).count()
}

/// How many are unread, as each write answers.
fn unread_answer(rows: &[Value], user: u64) -> (u16, Value) {
    (200, json!({"unread": unread(rows, user)}))
}

/// One that is not the user's, or not there.
fn missing(id: &str) -> (u16, Value) {
    (404, json!({"message": format!("No query results for model [{STORED}] {id}")}))
}

/// What Laravel's `boolean` rule takes: true or false, and 1 or 0 as a whole
/// number or as text; not the words `true` and `false`, not `1.0`, and not
/// nothing.
fn boolean(value: &Value) -> bool {
    match value {
        Value::Bool(_) => true,
        Value::Number(n) => matches!(n.as_i64(), Some(0 | 1)),
        Value::String(text) => matches!(text.as_str(), "0" | "1"),
        _ => false,
    }
}

/// A value the `boolean` rule took, as PHP reads it as a yes.
fn yes(value: &Value) -> bool {
    match value {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_i64() == Some(1),
        Value::String(text) => text == "1",
        _ => false,
    }
}

/// The page of the user's notifications the bell is given: newest first (the
/// last made first among those made at once), `unread` for the unread ones
/// only, `cursor` for the page after one; and how many of all are unread.
pub fn list(rows: &[Value], user: u64, query: &Value) -> (u16, Value) {
    if query.get("unread").is_some_and(|v| !boolean(v)) {
        return super::invalid(Map::from_iter([("unread".to_string(), json!(["The unread field must be true or false."]))]));
    }
    let unread_only = query.get("unread").is_some_and(yes);
    let mut listed: Vec<&Value> = rows.iter().filter(|r| mine(r, user) && !(unread_only && !r["read_at"].is_null())).collect();
    listed.sort_by(|a, b| (text(&b["created_at"]), text(&b["id"])).cmp(&(text(&a["created_at"]), text(&a["id"]))));
    if let Some((at, id)) = query.get("cursor").and_then(Value::as_str).and_then(read_cursor) {
        listed.retain(|r| (text(&r["created_at"]), text(&r["id"])) < (at.as_str(), id.as_str()));
    }
    let items: Vec<Value> = listed.iter().take(PER_PAGE).map(|r| item(r)).collect();
    let next = if listed.len() > PER_PAGE { json!(cursor_of(listed[PER_PAGE - 1])) } else { Value::Null };
    (200, json!({"items": items, "next": next, "unread": unread(rows, user)}))
}

/// Marks one of the user's read, or unread again, as `read` says: when it is
/// read already, or unread already, it is left as it is.
pub fn mark(rows: &mut [Value], user: u64, id: &str, sent: &Value, now: i64) -> (u16, Value) {
    let wrong = match sent.get("read") {
        None | Some(Value::Null) => Some("The read field is required."),
        Some(Value::String(t)) if t.trim().is_empty() => Some("The read field is required."),
        Some(v) if !boolean(v) => Some("The read field must be true or false."),
        Some(_) => None,
    };
    if let Some(wrong) = wrong {
        return super::invalid(Map::from_iter([("read".to_string(), json!([wrong]))]));
    }
    let read = yes(&sent["read"]);
    let Some(row) = rows.iter_mut().find(|r| mine(r, user) && r["id"] == id) else { return missing(id) };
    let now = date_text(now);
    if read && row["read_at"].is_null() {
        row["read_at"] = json!(now);
        row["updated_at"] = json!(now);
    } else if !read && !row["read_at"].is_null() {
        row["read_at"] = Value::Null;
        row["updated_at"] = json!(now);
    }
    unread_answer(rows, user)
}

/// Marks every one of the user's that is unread read.
pub fn read_all(rows: &mut [Value], user: u64, now: i64) -> (u16, Value) {
    let now = date_text(now);
    for row in rows.iter_mut().filter(|r| mine(r, user) && r["read_at"].is_null()) {
        row["read_at"] = json!(now);
        row["updated_at"] = json!(now);
    }
    unread_answer(rows, user)
}

/// Deletes one of the user's.
pub fn forget(rows: &mut Vec<Value>, user: u64, id: &str) -> (u16, Value) {
    let Some(at) = rows.iter().position(|r| mine(r, user) && r["id"] == id) else { return missing(id) };
    rows.remove(at);
    unread_answer(rows, user)
}

/// What every page is given for the bell: where the notifications are, and
/// how many of the user's are unread; nothing for a guest.
pub fn shared(rows: &[Value], user: Option<u64>, url: &str) -> Value {
    match user {
        Some(user) => json!({"url": url, "unread": unread(rows, user)}),
        None => Value::Null,
    }
}

/// A moment as the dry run counts it, from the text it is written as:
/// `2026-01-15 09:00:00`.
pub fn moment(text: &str) -> i64 {
    parse_date(text).unwrap_or(0)
}

/// Where the bell's routes are: `/_notifications`, under the pages' prefix.
pub fn url(app: &AppManifest) -> String {
    match app.ui.as_ref().and_then(|ui| ui.prefix.as_deref()) {
        Some(prefix) => format!("/{prefix}/_notifications"),
        None => "/_notifications".to_string(),
    }
}

// ---------------------------------------------------------------- items

/// A notification as the bell lists it. One kept without a notice, by code
/// of the app's own, is called after its class: `Order shipped`.
fn item(row: &Value) -> Value {
    let notice = row["data"].get("notice").filter(|n| n.is_object()).cloned().unwrap_or(json!({}));
    let title = filled(&notice["title"]).unwrap_or_else(|| headline(text(&row["type"]).rsplit('\\').next().unwrap_or_default()));
    let tone = notice["tone"].as_str().filter(|t| TONES.contains(t));
    let at = text(&row["created_at"]);
    let at = parse_date(at).map(|secs| format!("{}+00:00", date_text(secs).replacen(' ', "T", 1)));
    json!({
        "id": row["id"],
        "title": title,
        "body": filled(&notice["body"]),
        "url": link(&notice["url"]),
        "tone": tone,
        "read": !row["read_at"].is_null(),
        "at": at,
    })
}

/// A text with something in it, else nothing; space is what PHP's `trim`
/// takes away.
fn filled(value: &Value) -> Option<String> {
    let text = value.as_str()?;
    (!text.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0B']).is_empty()).then(|| text.to_string())
}

/// A path on this site, or a web address: nothing that runs. A scheme is
/// what comes before the first `:`, as PHP's `parse_url` reads the
/// addresses a notice is given: a path, an address, or a text that is
/// neither.
fn link(value: &Value) -> Option<String> {
    let text = filled(value)?;
    let scheme = text.split_once(':').map(|(s, _)| s).filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)));
    match scheme {
        None => text.starts_with('/').then_some(text),
        Some(s) => (s.eq_ignore_ascii_case("http") || s.eq_ignore_ascii_case("https")).then_some(text),
    }
}

/// A class's name as words, the first one capitalised, as PHP's
/// `Str::ucfirst(Str::lower(Str::headline($name)))` writes it: split before
/// each capital, so `OrderShipped` is `Order shipped` and
/// `InvoicePaidHTMLNotice` is `Invoice paid h t m l notice`; or at its
/// spaces, where it has them; and at `-` and `_`.
pub fn headline(name: &str) -> String {
    let spaced: Vec<&str> = name.split_whitespace().collect();
    let mut parts: Vec<String> = Vec::new();
    if spaced.len() > 1 {
        parts.extend(spaced.iter().map(|part| (*part).to_string()));
    } else {
        for c in spaced.concat().chars() {
            match parts.last_mut() {
                Some(part) if !c.is_uppercase() => part.push(c),
                _ => parts.push(c.to_string()),
            }
        }
    }
    let joined = parts.join("_").replace(['-', ' '], "_");
    // PHP's `array_filter` drops a word that is `0`, as it drops an empty one.
    let words: Vec<&str> = joined.split('_').filter(|w| !w.is_empty() && *w != "0").collect();
    let text = words.join(" ").to_lowercase();
    let mut letters = text.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => text,
    }
}

// ---------------------------------------------------------------- cursors

/// Where the page after a notification starts, as Laravel writes a cursor:
/// its fields as JSON, in base64 for an address, unpadded.
pub fn cursor_of(row: &Value) -> String {
    let fields = format!("{{\"created_at\":{},\"id\":{},\"_pointsToNextItems\":true}}", json!(text(&row["created_at"])), json!(text(&row["id"])));
    crate::brand::base64(fields.as_bytes()).replace('+', "-").replace('/', "_").trim_end_matches('=').to_string()
}

/// The moment and the id a cursor starts after, if it is one.
fn read_cursor(cursor: &str) -> Option<(String, String)> {
    let bytes = crate::brand::unbase64(&cursor.replace('-', "+").replace('_', "/")).ok()?;
    let fields: Value = serde_json::from_slice(&bytes).ok()?;
    Some((fields["created_at"].as_str()?.to_string(), fields["id"].as_str()?.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shop() -> AppManifest {
        let project = crate::project::Project::locate(Some(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/shop")))).unwrap();
        let (source, diags) = crate::source::load(&project.sources().unwrap());
        assert!(diags.is_empty(), "{diags:?}");
        crate::app::from_source(&source).unwrap()
    }

    fn now() -> i64 {
        parse_date(super::super::TEST_MOMENT).unwrap()
    }

    #[test]
    fn a_class_is_named_as_php_names_it() {
        // PHP's own: Str::ucfirst(Str::lower(Str::headline($name))).
        for (name, said) in [("OrderShipped", "Order shipped"), ("InvoicePaidHTMLNotice", "Invoice paid h t m l notice"), ("order_shipped", "Order shipped"), ("Order_0", "Order"), ("", "")] {
            assert_eq!(headline(name), said, "{name}");
        }
        assert_eq!(link(&json!("/orders/5")).as_deref(), Some("/orders/5"));
        assert_eq!(link(&json!("HTTPS://shop.test/x")).as_deref(), Some("HTTPS://shop.test/x"));
        assert_eq!(link(&json!("javascript:alert(1)")), None);
        assert_eq!(link(&json!("orders/5")), None);
        assert_eq!(filled(&json!(" \t")), None);
    }

    #[test]
    fn a_cursor_is_written_and_read_as_laravel_writes_it() {
        let row = json!({"created_at": "2026-01-15 09:30:00", "id": "9d0c3b6e-0000-4000-8000-000000000001"});
        let cursor = cursor_of(&row);
        // Laravel's own, as the Go and Rust bells write it.
        assert_eq!(cursor, "eyJjcmVhdGVkX2F0IjoiMjAyNi0wMS0xNSAwOTozMDowMCIsImlkIjoiOWQwYzNiNmUtMDAwMC00MDAwLTgwMDAtMDAwMDAwMDAwMDAxIiwiX3BvaW50c1RvTmV4dEl0ZW1zIjp0cnVlfQ");
        assert_eq!(read_cursor(&cursor), Some(("2026-01-15 09:30:00".into(), "9d0c3b6e-0000-4000-8000-000000000001".into())));
        assert_eq!(read_cursor("not a cursor"), None);
    }

    #[test]
    fn the_sample_has_more_than_a_page_for_the_first_user() {
        let app = shop();
        let records = crate::dry::page::test_records(&app);
        let rows = sample(&app, &records, now());
        assert_eq!(rows.len(), FIRST_USERS + 3 + 1);
        let ids: Vec<&str> = rows.iter().map(|r| text(&r["id"])).collect();
        assert!(ids.windows(2).all(|w| w[0] < w[1]), "by id, each once: {ids:?}");
        assert!(ids.iter().all(|id| id.len() == 36 && id.as_bytes()[14] == b'4'), "{ids:?}");

        let (status, page) = list(&rows, 1, &json!({}));
        assert_eq!(status, 200);
        let items = page["items"].as_array().unwrap();
        assert_eq!(items.len(), PER_PAGE);
        // The newest of the user's first; the other kind's, newer still, is not theirs.
        assert_eq!(items[0]["title"], "Order shipped #1");
        assert_eq!(items[0]["at"], "2026-01-15T06:00:00+00:00");
        assert_eq!(items[2]["title"], "Order shipped");
        assert_eq!((items[5]["title"].as_str(), items[5]["body"].is_null()), (Some("Invoice paid h t m l notice"), true));
        let odd = &items[8];
        assert_eq!((odd["title"].as_str(), odd["url"].is_null(), odd["tone"].is_null()), (Some("Order shipped"), true, true));
        assert_eq!(items[11]["url"], "https://shop.test/notices/12");
        assert!(items[14]["url"].is_null() && items[14]["body"].is_null());
        assert_eq!(page["unread"], 15);

        // The second page starts after the first's last, the one made at the same moment among them.
        let (_, second) = list(&rows, 1, &json!({"cursor": page["next"]}));
        let rest = second["items"].as_array().unwrap();
        assert_eq!(rest.len(), FIRST_USERS - PER_PAGE);
        assert_eq!(rest[0]["at"], items[PER_PAGE - 1]["at"]);
        assert!(text(&rest[0]["id"]) < text(&items[PER_PAGE - 1]["id"]));
        assert!(second["next"].is_null());

        let (_, unread_only) = list(&rows, 1, &json!({"unread": "1"}));
        assert_eq!(unread_only["items"].as_array().unwrap().len(), 15);
        assert!(unread_only["items"].as_array().unwrap().iter().all(|i| i["read"] == false));
        assert_eq!(list(&rows, 1, &json!({"unread": "yes"})).0, 422);
        assert_eq!(list(&rows, 2, &json!({})).1["items"].as_array().map(Vec::len), Some(3));
        assert_eq!(list(&rows, 3, &json!({})).1, json!({"items": [], "next": null, "unread": 0}));
    }

    #[test]
    fn a_notification_is_marked_read_and_deleted_by_its_user_alone() {
        let app = shop();
        let records = crate::dry::page::test_records(&app);
        let mut rows = sample(&app, &records, now());
        let (_, page) = list(&rows, 1, &json!({}));
        let unread_one = page["items"].as_array().unwrap().iter().find(|i| i["read"] == false).unwrap()["id"].as_str().unwrap().to_string();
        let read_one = page["items"].as_array().unwrap().iter().find(|i| i["read"] == true).unwrap()["id"].as_str().unwrap().to_string();

        assert_eq!(mark(&mut rows, 2, &unread_one, &json!({"read": true}), now()).0, 404);
        assert_eq!(mark(&mut rows, 1, &unread_one, &json!({}), now()), (422, json!({"message": "The read field is required.", "errors": {"read": ["The read field is required."]}})));
        assert_eq!(mark(&mut rows, 1, &unread_one, &json!({"read": true}), now()), (200, json!({"unread": 14})));
        let marked = rows.iter().find(|r| r["id"] == unread_one.as_str()).unwrap();
        assert_eq!((marked["read_at"].as_str(), marked["updated_at"].as_str()), (Some("2026-01-15 09:00:00"), Some("2026-01-15 09:00:00")));
        let before = rows.iter().find(|r| r["id"] == read_one.as_str()).unwrap().clone();
        assert_eq!(mark(&mut rows, 1, &read_one, &json!({"read": true}), now()).1, json!({"unread": 14}));
        assert_eq!(rows.iter().find(|r| r["id"] == read_one.as_str()).unwrap(), &before, "read already: left as it is");
        assert_eq!(mark(&mut rows, 1, &read_one, &json!({"read": false}), now()).1, json!({"unread": 15}));

        assert_eq!(forget(&mut rows, 2, &unread_one).1, json!({"message": format!("No query results for model [DatabaseNotification] {unread_one}")}));
        assert_eq!(forget(&mut rows, 1, &unread_one), (200, json!({"unread": 15})));
        assert_eq!(rows.len(), FIRST_USERS + 3);
        assert_eq!(read_all(&mut rows, 1, now()), (200, json!({"unread": 0})));
        assert_eq!(unread(&rows, 2), 2, "the second user's stay unread");
        assert_eq!(shared(&rows, Some(2), "/_notifications"), json!({"url": "/_notifications", "unread": 2}));
        assert_eq!(shared(&rows, None, "/_notifications"), Value::Null);
    }
}
