//! What a step holds while a dry run plays it: a plain value, a record of the
//! pretend database, or a list. The conversions follow PHP, because the
//! generated code is PHP: what is blank, what counts as true, how two values
//! compare and how a value reads as text.

use serde_json::{Number, Value};
use std::cmp::Ordering;

#[derive(Clone, Debug, PartialEq)]
pub enum V {
    /// A text, a number, true or false, nothing, or a plain object.
    J(Value),
    /// A record: its model and its id.
    Rec(String, u64),
    List(Vec<V>),
}

impl V {
    pub fn nothing() -> V {
        V::J(Value::Null)
    }

    pub fn is_nothing(&self) -> bool {
        matches!(self, V::J(Value::Null))
    }

    pub fn text(text: impl Into<String>) -> V {
        V::J(Value::String(text.into()))
    }

    pub fn bool(yes: bool) -> V {
        V::J(Value::Bool(yes))
    }

    pub fn num(n: f64) -> V {
        V::J(number_json(n))
    }
}

/// A number as JSON: whole when it is whole, and without the noise binary
/// fractions leave behind (0.1 + 0.2 is 0.3, as PHP prints it).
pub fn number_json(n: f64) -> Value {
    if !n.is_finite() {
        return Value::Null;
    }
    let n = (n * 1e10).round() / 1e10;
    if n.fract() == 0.0 && n.abs() < 9e15 {
        Value::Number(Number::from(n as i64))
    } else {
        Number::from_f64(n).map(Value::Number).unwrap_or(Value::Null)
    }
}

fn numeric_text(text: &str) -> Option<f64> {
    let text = text.trim();
    if text.is_empty() || !text.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E')) {
        return None;
    }
    text.parse::<f64>().ok()
}

/// A value as a number, the way PHP's arithmetic reads it. A text that is not
/// a number is not one.
pub fn number(v: &V) -> Option<f64> {
    match v {
        V::J(Value::Number(n)) => n.as_f64(),
        V::J(Value::String(s)) => numeric_text(s),
        V::J(Value::Bool(b)) => Some(f64::from(u8::from(*b))),
        V::J(Value::Null) => Some(0.0),
        _ => None,
    }
}

/// Only what is a number already, or a text that reads as one.
fn numeric(v: &V) -> Option<f64> {
    match v {
        V::J(Value::Number(n)) => n.as_f64(),
        V::J(Value::String(s)) => numeric_text(s),
        _ => None,
    }
}

/// What an `if` takes for true: PHP's rule.
pub fn truthy(v: &V) -> bool {
    match v {
        V::J(Value::Null) => false,
        V::J(Value::Bool(b)) => *b,
        V::J(Value::Number(n)) => n.as_f64() != Some(0.0),
        V::J(Value::String(s)) => !s.is_empty() && s != "0",
        V::J(Value::Array(a)) => !a.is_empty(),
        V::J(Value::Object(_)) => true,
        V::Rec(..) => true,
        V::List(items) => !items.is_empty(),
    }
}

/// Laravel's `blank()`: nothing, a text of spaces, an empty list.
pub fn blank(v: &V) -> bool {
    match v {
        V::J(Value::Null) => true,
        V::J(Value::String(s)) => s.trim().is_empty(),
        V::J(Value::Array(a)) => a.is_empty(),
        V::List(items) => items.is_empty(),
        _ => false,
    }
}

/// A value put into a text, as PHP does it: nothing and false are empty, true is `1`.
pub fn as_text(v: &V) -> String {
    match v {
        V::J(Value::Null) | V::J(Value::Bool(false)) => String::new(),
        V::J(Value::Bool(true)) => "1".to_string(),
        V::J(Value::String(s)) => s.clone(),
        V::J(other) => other.to_string(),
        V::Rec(model, id) => format!("{model} #{id}"),
        V::List(items) => items.iter().map(as_text).collect::<Vec<_>>().join(", "),
    }
}

/// PHP's `==`.
pub fn loose_eq(a: &V, b: &V) -> bool {
    match (a, b) {
        (V::Rec(m, i), V::Rec(n, j)) => m == n && i == j,
        (V::List(x), V::List(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| loose_eq(p, q)),
        (V::J(Value::Null), other) | (other, V::J(Value::Null)) => !truthy(other) && !matches!(other, V::J(Value::String(s)) if s == "0"),
        (V::J(Value::Bool(x)), other) | (other, V::J(Value::Bool(x))) => *x == truthy(other),
        (V::J(x), V::J(y)) => match (numeric(a), numeric(b)) {
            (Some(p), Some(q)) => p == q,
            _ => match (x, y) {
                (Value::String(p), Value::String(q)) => p == q,
                (Value::String(p), other) | (other, Value::String(p)) => {
                    let text = other.to_string();
                    *p == text
                }
                _ => x == y,
            },
        },
        _ => false,
    }
}

/// Which of two values comes first: as numbers, as moments, or as texts.
pub fn compare(a: &V, b: &V) -> Option<Ordering> {
    if a.is_nothing() || b.is_nothing() {
        return match (a.is_nothing(), b.is_nothing()) {
            (true, true) => Some(Ordering::Equal),
            (true, false) => Some(Ordering::Less),
            _ => Some(Ordering::Greater),
        };
    }
    if let (Some(x), Some(y)) = (numeric(a), numeric(b)) {
        return x.partial_cmp(&y);
    }
    if let (V::J(Value::String(x)), V::J(Value::String(y))) = (a, b) {
        if let (Some(p), Some(q)) = (parse_date(x), parse_date(y)) {
            return Some(p.cmp(&q));
        }
        return Some(x.cmp(y));
    }
    match (number(a), number(b)) {
        (Some(x), Some(y)) => x.partial_cmp(&y),
        _ => Some(as_text(a).cmp(&as_text(b))),
    }
}

/// A value as a person reads it in the trace.
pub fn show(v: &V) -> String {
    match v {
        V::J(Value::Null) => "nothing".to_string(),
        V::J(Value::String(s)) => format!("“{s}”"),
        V::J(other) => other.to_string(),
        V::Rec(model, id) => format!("{model} #{id}"),
        V::List(items) if items.is_empty() => "none".to_string(),
        V::List(items) => {
            let mut shown: Vec<String> = items.iter().take(4).map(show).collect();
            if items.len() > 4 {
                shown.push(format!("… {} in all", items.len()));
            }
            shown.join(", ")
        }
    }
}

// ------------------------------------------------------------------ dates

const DAY: i64 = 86_400;

pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// A moment, in seconds, as the app reads one in every language Highlevel
/// writes: ISO 8601, a day (`2026-03-14`) or a day and a time of day
/// (`2026-03-14 09:12`, `2026-03-14T09:12:30.000000Z`), then `Z`, an offset
/// (`+02:00`, `-0530`) or nothing, which is UTC. A day that is not on the
/// calendar, and words such as `tomorrow`, are none.
pub fn parse_date(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    let digits = |from: usize, to: usize| -> Option<i64> {
        let part = bytes.get(from..to)?;
        part.iter().all(u8::is_ascii_digit).then(|| text[from..to].parse().ok()).flatten()
    };
    if bytes.len() < 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let (y, m, d) = (digits(0, 4)?, digits(5, 7)?, digits(8, 10)?);
    // A day on the calendar: no 30 February, a 29th only in a leap year.
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    if !(1..=12).contains(&m) || d < 1 || d > days[(m - 1) as usize] {
        return None;
    }
    let mut secs = days_from_civil(y, m, d) * DAY;
    if bytes.len() == 10 {
        return Some(secs);
    }
    // A time of day: `09:30`, `09:30:15`, `09:30:15.123`.
    if !matches!(bytes[10], b' ' | b'T') || bytes.get(13) != Some(&b':') {
        return None;
    }
    let (h, i) = (digits(11, 13)?, digits(14, 16)?);
    let mut at = 16;
    let mut s = 0;
    if bytes.get(at) == Some(&b':') {
        s = digits(17, 19)?;
        at = 19;
        if bytes.get(at) == Some(&b'.') {
            let fraction = bytes[at + 1..].iter().take_while(|b| b.is_ascii_digit()).count();
            if !(1..=9).contains(&fraction) {
                return None;
            }
            at += 1 + fraction;
        }
    }
    if h > 23 || i > 59 || s > 59 {
        return None;
    }
    secs += h * 3600 + i * 60 + s;
    // Then UTC, an offset from it, or nothing, which is UTC.
    match &text[at..] {
        "" | "Z" => Some(secs),
        offset => {
            let sign = match offset.as_bytes()[0] {
                b'+' => 1,
                b'-' => -1,
                _ => return None,
            };
            let rest = offset[1..].replace(':', "");
            if rest.len() != 4 || offset[1..].len() > 5 || (offset.len() == 6 && offset.as_bytes()[3] != b':') || !rest.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let (oh, om) = (rest[..2].parse::<i64>().ok()?, rest[2..].parse::<i64>().ok()?);
            if oh > 23 || om > 59 {
                return None;
            }
            Some(secs - sign * (oh * 3600 + om * 60))
        }
    }
}

fn clock(secs: i64) -> (i64, i64, i64, i64, i64, i64) {
    let (y, m, d) = civil(secs.div_euclid(DAY));
    let rest = secs.rem_euclid(DAY);
    (y, m, d, rest / 3600, rest % 3600 / 60, rest % 60)
}

/// `2026-03-14 09:12:30`: how a moment is stored.
pub fn date_text(secs: i64) -> String {
    let (y, m, d, h, i, s) = clock(secs);
    format!("{y:04}-{m:02}-{d:02} {h:02}:{i:02}:{s:02}")
}

/// `2026-03-14`.
pub fn day_text(secs: i64) -> String {
    let (y, m, d, ..) = clock(secs);
    format!("{y:04}-{m:02}-{d:02}")
}

/// `2026-03-14T09:12:30.000000Z`: how Laravel answers a moment.
pub fn iso_text(secs: i64) -> String {
    let (y, m, d, h, i, s) = clock(secs);
    format!("{y:04}-{m:02}-{d:02}T{h:02}:{i:02}:{s:02}.000000Z")
}

/// A moment in PHP's `date()` letters.
pub fn php_format(secs: i64, format: &str) -> String {
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
    let (y, m, d, h, i, s) = clock(secs);
    let weekday = (secs.div_euclid(DAY) + 3).rem_euclid(7) as usize;
    let twelve = if h % 12 == 0 { 12 } else { h % 12 };
    let mut out = String::new();
    let mut chars = format.chars();
    while let Some(c) = chars.next() {
        match c {
            'Y' => out.push_str(&format!("{y:04}")),
            'y' => out.push_str(&format!("{:02}", y % 100)),
            'm' => out.push_str(&format!("{m:02}")),
            'n' => out.push_str(&m.to_string()),
            'd' => out.push_str(&format!("{d:02}")),
            'j' => out.push_str(&d.to_string()),
            'H' => out.push_str(&format!("{h:02}")),
            'G' => out.push_str(&h.to_string()),
            'h' => out.push_str(&format!("{twelve:02}")),
            'g' => out.push_str(&twelve.to_string()),
            'i' => out.push_str(&format!("{i:02}")),
            's' => out.push_str(&format!("{s:02}")),
            'A' => out.push_str(if h < 12 { "AM" } else { "PM" }),
            'a' => out.push_str(if h < 12 { "am" } else { "pm" }),
            'F' => out.push_str(MONTHS[(m - 1) as usize]),
            'M' => out.push_str(&MONTHS[(m - 1) as usize][..3]),
            'l' => out.push_str(DAYS[weekday]),
            'D' => out.push_str(&DAYS[weekday][..3]),
            'N' => out.push_str(&(weekday + 1).to_string()),
            'U' => out.push_str(&secs.to_string()),
            '\\' => out.extend(chars.next()),
            other => out.push(other),
        }
    }
    out
}

// ------------------------------------------------------------------ text

/// Laravel's `Str::ascii($text, 'en')`: each letter past ASCII as Laravel
/// spells it in ASCII, from the table read from Laravel itself, and any it
/// has no spelling for dropped.
pub fn ascii(text: &str) -> String {
    static TABLE: std::sync::OnceLock<std::collections::HashMap<char, &'static str>> = std::sync::OnceLock::new();
    let table = TABLE.get_or_init(|| {
        include_str!("../gen/kit/shared/ascii.tsv")
            .lines()
            .filter(|line| !line.starts_with('#'))
            .filter_map(|line| line.split_once('\t'))
            .filter_map(|(code, with)| u32::from_str_radix(code, 16).ok().and_then(char::from_u32).map(|c| (c, with)))
            .collect()
    });
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_ascii() {
            out.push(c);
        } else if let Some(with) = table.get(&c) {
            out.push_str(with);
        }
    }
    out
}

/// Laravel's `Str::slug`: the text in ASCII, `_` as `-` and `@` as `at`,
/// small letters, any other mark dropped, and each run of spaces and
/// hyphens one hyphen: `It's Ça_va (2)` is `its-ca-va-2`.
pub fn slug(text: &str) -> String {
    let text = ascii(text).replace('_', "-").replace('@', "-at-").to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut gap = false;
    for c in text.chars() {
        if c.is_ascii_alphanumeric() {
            if gap && !out.is_empty() {
                out.push('-');
            }
            gap = false;
            out.push(c);
        } else if c == '-' || matches!(c, ' ' | '\t' | '\n' | '\x0B' | '\x0C' | '\r') {
            gap = true;
        }
    }
    out
}

/// Each word with a capital, the rest small.
pub fn title(text: &str) -> String {
    let mut out = String::new();
    let mut start = true;
    for c in text.chars() {
        if c.is_alphanumeric() {
            if start {
                out.extend(c.to_uppercase());
            } else {
                out.extend(c.to_lowercase());
            }
            start = false;
        } else {
            out.push(c);
            start = true;
        }
    }
    out
}

/// PHP's `number_format`: `1,234.50`.
pub fn number_format(n: f64, places: usize) -> String {
    let fixed = format!("{:.*}", places, n.abs());
    let (whole, fraction) = fixed.split_once('.').unwrap_or((fixed.as_str(), ""));
    let mut grouped = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(c);
    }
    let sign = if n < 0.0 && fixed.chars().any(|c| c.is_ascii_digit() && c != '0') { "-" } else { "" };
    if fraction.is_empty() {
        format!("{sign}{grouped}")
    } else {
        format!("{sign}{grouped}.{fraction}")
    }
}

/// A number written at a number of places, as every language Highlevel
/// writes gives one: text, rounded half away from zero, as Laravel's
/// `decimal:` cast writes a column (`"1347.50"`). A binary fraction is read
/// as the shortest text that names it first, so a sum of `1347.4999999999998`
/// is `"1347.50"`, as PHP's `Decimal::at` reads it.
pub fn at_places(n: f64, places: usize) -> String {
    decimal_at(&format!("{n}"), places).unwrap_or_default()
}

/// A number written as text, at a number of places, rounded half away from
/// zero; nothing where the text is not a number.
pub fn decimal_at(text: &str, places: usize) -> Option<String> {
    let text = text.trim();
    let (negative, rest) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let (whole, fraction) = rest.split_once('.').unwrap_or((rest, ""));
    if (whole.is_empty() && fraction.is_empty()) || !whole.bytes().chain(fraction.bytes()).all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut digits: Vec<u8> = whole.bytes().chain(fraction.bytes().chain(std::iter::repeat(b'0')).take(places)).collect();
    if fraction.as_bytes().get(places).is_some_and(|d| *d >= b'5') {
        let mut at = digits.len();
        loop {
            if at == 0 {
                digits.insert(0, b'1');
                break;
            }
            at -= 1;
            if digits[at] == b'9' {
                digits[at] = b'0';
            } else {
                digits[at] += 1;
                break;
            }
        }
    }
    let point = digits.len() - places;
    let whole = String::from_utf8_lossy(&digits[..point]).trim_start_matches('0').to_string();
    let whole = if whole.is_empty() { "0".to_string() } else { whole };
    let kept = String::from_utf8_lossy(&digits[point..]).to_string();
    let zero = whole == "0" && kept.bytes().all(|b| b == b'0');
    let sign = if negative && !zero { "-" } else { "" };
    Some(if kept.is_empty() { format!("{sign}{whole}") } else { format!("{sign}{whole}.{kept}") })
}

/// An email address, as every language Highlevel writes takes one (PHP's
/// `App\Highlevel\Email`): a name of letters, digits and
/// `!#$%&'*+/=?^_`{|}~-` in parts joined by single dots, an `@`, and a host
/// of labels joined by dots, each of letters, digits and hyphens, at most 63
/// bytes, neither starting nor ending with a hyphen. Letters beyond ASCII
/// are letters. A name in quotes, a comment or an address in brackets is not one.
pub fn is_email(text: &str) -> bool {
    let Some((name, host)) = text.rsplit_once('@') else { return false };
    let named = |c: char| !c.is_ascii() || c.is_ascii_alphanumeric() || "!#$%&'*+/=?^_`{|}~-".contains(c);
    let label = |part: &str| {
        let letter = |c: char| !c.is_ascii() || c.is_ascii_alphanumeric();
        !part.is_empty() && part.len() <= 63 && part.chars().all(|c| letter(c) || c == '-') && !part.starts_with('-') && !part.ends_with('-')
    };
    name.split('.').all(|part| !part.is_empty() && part.chars().all(named)) && host.split('.').all(label)
}

/// PHP's `round`: halves go away from zero.
pub fn round(n: f64, places: i32) -> f64 {
    let scale = 10f64.powi(places);
    let scaled = n * scale;
    // What is a hair under a half because of binary fractions still rounds up.
    (scaled + scaled.signum() * 1e-9).round() / scale
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn values_compare_and_read_the_way_php_does() {
        let j = |v: Value| V::J(v);
        assert!(loose_eq(&j(json!("48.50")), &j(json!(48.5))));
        assert!(loose_eq(&j(json!(null)), &j(json!(""))));
        assert!(loose_eq(&j(json!(0)), &j(json!(null))));
        assert!(!loose_eq(&j(json!("draft")), &j(json!("paid"))));
        assert!(!loose_eq(&j(json!("abc")), &j(json!(0))));
        assert!(loose_eq(&V::Rec("Order".into(), 2), &V::Rec("Order".into(), 2)));
        assert!(!truthy(&j(json!("0"))) && truthy(&j(json!("no"))) && !truthy(&V::List(vec![])));
        assert!(blank(&j(json!("  "))) && !blank(&j(json!(0))) && !blank(&j(json!(false))));
        assert_eq!(as_text(&j(json!(true))), "1");
        assert_eq!(as_text(&j(json!(null))), "");
        assert_eq!(as_text(&V::num(0.1 + 0.2)), "0.3");
        assert_eq!(V::num(6.0 / 3.0), j(json!(2)));
        assert_eq!(compare(&j(json!("10")), &j(json!(9))), Some(Ordering::Greater));
        assert_eq!(compare(&j(json!("2026-03-14 09:00:00")), &j(json!("2026-03-02"))), Some(Ordering::Greater));
        assert_eq!(compare(&j(json!("apple")), &j(json!("pear"))), Some(Ordering::Less));
    }

    #[test]
    fn dates_are_read_written_and_formatted() {
        let at = parse_date("2026-03-14 09:12:30").unwrap();
        assert_eq!(date_text(at), "2026-03-14 09:12:30");
        assert_eq!(parse_date("2026-03-14T09:12:30.000000Z"), Some(at));
        assert_eq!(day_text(at + 20 * DAY), "2026-04-03");
        assert_eq!(iso_text(at), "2026-03-14T09:12:30.000000Z");
        assert_eq!(php_format(at, "D j M Y, g:i a"), "Sat 14 Mar 2026, 9:12 am");
        assert_eq!(php_format(parse_date("2024-02-29").unwrap(), "l, F jS"), "Thursday, February 29S");
        assert_eq!(date_text(parse_date("1999-12-31 23:59").unwrap() + 60), "2000-01-01 00:00:00");
        assert_eq!(parse_date("soon"), None);
        assert_eq!(parse_date("2026-13-01"), None);
    }

    #[test]
    fn a_decimal_is_written_at_its_places_as_every_language_writes_it() {
        for (n, places, want) in [(1347.4999999999998, 2, "1347.50"), (0.1 + 0.2, 2, "0.30"), (0.00005, 4, "0.0001"), (0.00015, 4, "0.0002"), (1e25, 2, "10000000000000000000000000.00"), (99.999, 2, "100.00"), (449.166_666_666_666_7, 4, "449.1667"), (35.0, 2, "35.00"), (-0.0, 2, "0.00"), (1.5, 0, "2"), (2.5, 0, "3")] {
            assert_eq!(at_places(n, places), want, "{n} at {places}");
        }
        for (text, places, want) in [("19.995", 2, Some("20.00")), ("-19.995", 2, Some("-20.00")), ("-0.001", 2, Some("0.00")), (".5", 0, Some("1")), ("9.99", 4, Some("9.9900")), ("ten", 2, None), ("", 2, None)] {
            assert_eq!(decimal_at(text, places).as_deref(), want, "{text} at {places}");
        }
    }

    #[test]
    fn an_email_address_is_read_as_every_language_reads_it() {
        let long = |n: usize| format!("a@{}.c", "b".repeat(n));
        for fine in ["a@localhost", "a.b@c", "a@b.c", "é@c.d", "a@b", "a+b@c.d", "A@B.C", "a@1.2.3.4", "a@xn--bcher-kva.ch", "a@bücher.ch", "a!#$%&'*+/=?^_`{|}~@c.d", "Ab@C-d.E1", "a@b-c.d", &long(63)] {
            assert!(is_email(fine), "{fine}");
        }
        for wrong in ["a b@c.d", "\"a b\"@c.d", "a@-c.d", "a..b@c.d", "a@c.d.", "a@[127.0.0.1]", ".a@b.c", "a.@b.c", "a@b_c.d", "a@b..c", "a@b.c-", "a@b-.c", "a(b)@c.d", "a@@c.d", "@c.d", "a@", "a@c.d\n", "a\"b@c.d", "", "abc", &long(64)] {
            assert!(!is_email(wrong), "{wrong}");
        }
    }

    #[test]
    fn texts_and_numbers_are_shaped_as_laravel_shapes_them() {
        assert_eq!(slug("Hello,  World!"), "hello-world");
        // As Laravel's Str::slug: marks dropped, letters spelled in ASCII.
        assert_eq!(slug("Résumé Final (2)"), "resume-final-2");
        assert_eq!(slug("it's a test"), "its-a-test");
        assert_eq!(slug("receipt.v2"), "receiptv2");
        assert_eq!(slug("a@b.com"), "a-at-bcom");
        assert_eq!(slug("Straße x—y–z"), "strasse-x-y-z");
        assert_eq!(slug("Привет мир 日本語"), "privet-mir");
        assert_eq!(slug("--Hello_World--"), "hello-world");
        assert_eq!(slug("C++ & C#"), "c-c");
        assert_eq!(title("the quick-brown FOX"), "The Quick-Brown Fox");
        assert_eq!(number_format(1234.5, 2), "1,234.50");
        assert_eq!(number_format(-1234567.891, 0), "-1,234,568");
        assert_eq!(number_format(12.0, 0), "12");
        assert_eq!(round(2.5, 0), 3.0);
        assert_eq!(round(1.005, 2), 1.01);
        assert_eq!(round(-2.5, 0), -3.0);
    }
}

#[cfg(test)]
mod moments {
    use super::*;

    #[test]
    fn a_moment_is_read_as_iso_8601_in_utc() {
        let read = |text: &str| parse_date(text).map(date_text);
        assert_eq!(read("2026-01-15").as_deref(), Some("2026-01-15 00:00:00"));
        assert_eq!(read("2026-01-15T09:30").as_deref(), Some("2026-01-15 09:30:00"));
        assert_eq!(read("2026-01-15T09:30:00.123456789Z").as_deref(), Some("2026-01-15 09:30:00"));
        assert_eq!(read("2026-01-15T09:30Z").as_deref(), Some("2026-01-15 09:30:00"));
        assert_eq!(read("2026-01-15T09:30:00+02:00").as_deref(), Some("2026-01-15 07:30:00"));
        assert_eq!(read("2026-01-15T09:30:00-0530").as_deref(), Some("2026-01-15 15:00:00"));
        assert_eq!(read("2026-01-15T23:30:00-05:00").as_deref(), Some("2026-01-16 04:30:00"));
        assert_eq!(read("2024-02-29").as_deref(), Some("2024-02-29 00:00:00"));
        // As the app refuses them: no such day, words, no such hour, not ISO 8601.
        for text in ["2026-02-29", "2026-02-30", "tomorrow", "2026-01-15 24:00", " 2026-01-15", "2026-1-5", "2026-01-15T09", "2026-01-15T09:30:00+2:00", "2026-01-15T09:30:00 UTC"] {
            assert_eq!(read(text), None, "{text}");
        }
    }
}

// ------------------------------------------------------------------ the standard library's own

/// A moment moved by months as Carbon moves it: the day kept, and a day the
/// month has not runs on into the next (31 January and a month is 3 March).
pub fn add_months(secs: i64, months: i64) -> i64 {
    let (days, time) = (secs.div_euclid(DAY), secs.rem_euclid(DAY));
    let (y, m, d) = civil(days);
    let index = y * 12 + (m - 1) + months;
    let (year, month) = (index.div_euclid(12), index.rem_euclid(12) + 1);
    (days_from_civil(year, month, 1) + d - 1) * DAY + time
}

/// Midnight on the first of a moment's month.
pub fn start_of_month(secs: i64) -> i64 {
    let (y, m, _) = civil(secs.div_euclid(DAY));
    days_from_civil(y, m, 1) * DAY
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Bytes as base64, padded, as PHP's `base64_encode` writes them.
pub fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, b)| n | (u32::from(*b) << (16 - 8 * i)));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(BASE64[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Base64 read back, as PHP's strict `base64_decode` reads it: nothing when
/// it holds anything but base64 (spaces and line breaks aside).
pub fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let mut bits = 0u32;
    let (mut held, mut out, mut padding) = (0, Vec::new(), 0);
    for c in text.bytes().filter(|c| !c.is_ascii_whitespace()) {
        if c == b'=' {
            padding += 1;
            continue;
        }
        if padding > 0 {
            return None;
        }
        let value = BASE64.iter().position(|b| *b == c)? as u32;
        bits = (bits << 6) | value;
        held += 6;
        if held >= 8 {
            held -= 8;
            out.push((bits >> held) as u8);
            bits &= (1 << held) - 1;
        }
    }
    (padding <= 2).then_some(out)
}

/// A text made safe for a URL as PHP's `rawurlencode` makes it: letters,
/// digits and `-_.~` kept, every other byte as `%XX`.
pub fn url_encode(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The SHA-256 hash of a text, as hex digits.
pub fn sha256_hex(text: &str) -> String {
    use sha2::{Digest, Sha256};
    hex(&Sha256::digest(text.as_bytes()))
}

/// The HMAC of a text with SHA-256 and a key, as hex digits.
pub fn hmac_sha256_hex(text: &str, key: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut block = [0u8; 64];
    if key.len() > 64 {
        block[..32].copy_from_slice(&Sha256::digest(key.as_bytes()));
    } else {
        block[..key.len()].copy_from_slice(key.as_bytes());
    }
    let pad = |with: u8| block.iter().map(|b| b ^ with).collect::<Vec<u8>>();
    let inner = Sha256::new().chain_update(pad(0x36)).chain_update(text.as_bytes()).finalize();
    hex(&Sha256::new().chain_update(pad(0x5c)).chain_update(inner).finalize())
}

/// A value as JSON text, as `json_encode` writes it with slashes and Unicode
/// unescaped: the line and paragraph separators are still escaped.
pub fn json_text(value: &Value) -> String {
    serde_json::to_string(&whole_numbers(value.clone())).unwrap_or_default().replace('\u{2028}', "\\u2028").replace('\u{2029}', "\\u2029")
}

/// A reply stood in for a request, as the app reads one: `{status, ok,
/// body, json}`. A body given as text is sent as it is and its JSON read
/// from it; given as a value, or left out for `json`, it is that value's
/// JSON. `ok` is a 2xx status, whatever is said of it. Nothing given is a
/// reply that went well, with nothing in it.
pub fn http_reply(given: Option<&Value>) -> Value {
    let status = given.and_then(|g| g.get("status")).and_then(Value::as_u64).unwrap_or(200);
    let body = match given.and_then(|g| g.get("body")) {
        Some(Value::String(text)) if !text.is_empty() => text.clone(),
        Some(value) if !value.is_null() && !value.is_string() => json_text(value),
        _ => given.and_then(|g| g.get("json")).filter(|json| !json.is_null()).map(json_text).unwrap_or_default(),
    };
    let json = serde_json::from_str::<Value>(&body).unwrap_or(Value::Null);
    serde_json::json!({ "status": status, "ok": (200..300).contains(&status), "body": body, "json": json })
}

/// A number with nothing after its point, as `json_encode` writes it: `5`,
/// not `5.0`.
fn whole_numbers(value: Value) -> Value {
    match value {
        #[allow(clippy::cast_possible_truncation, clippy::float_cmp)]
        Value::Number(n) if !n.is_i64() && !n.is_u64() => match n.as_f64() {
            Some(f) if f == f.trunc() && f.abs() < 9e15 => Value::from(f as i64),
            _ => Value::Number(n),
        },
        Value::Array(items) => Value::Array(items.into_iter().map(whole_numbers).collect()),
        Value::Object(map) => Value::Object(map.into_iter().map(|(key, value)| (key, whole_numbers(value))).collect()),
        other => other,
    }
}

/// What is at a dot path inside a value, as `data_get` reads it: a name in
/// an object, a number in a list; nothing where the path goes nowhere.
pub fn data_get(value: &Value, path: &str) -> Value {
    let mut at = value;
    for part in path.split('.') {
        let next = match at {
            Value::Object(map) => map.get(part),
            Value::Array(items) => part.parse::<usize>().ok().and_then(|i| items.get(i)),
            _ => None,
        };
        match next {
            Some(next) => at = next,
            None => return Value::Null,
        }
    }
    at.clone()
}

#[cfg(test)]
mod library_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_standard_library_reads_as_php_does() {
        // 31 January and a month is 3 March, as Carbon counts; a leap year's is 2 March.
        let at = |y, m, d| days_from_civil(y, m, d) * DAY;
        assert_eq!(add_months(at(2025, 1, 31), 1), at(2025, 3, 3));
        assert_eq!(add_months(at(2024, 1, 31), 1), at(2024, 3, 2));
        assert_eq!(add_months(at(2025, 3, 15) + 3600, -14), at(2024, 1, 15) + 3600);
        assert_eq!(start_of_month(at(2025, 2, 17) + 999), at(2025, 2, 1));
        for text in ["", "f", "fo", "foo", "foob", "fooba", "foobar", "é ü"] {
            assert_eq!(base64_decode(&base64_encode(text.as_bytes())).unwrap(), text.as_bytes());
        }
        assert_eq!(json_text(&json!({"a": 5.0, "b": [2.5, -3.0], "c": "é/<x>\u{2028}"})), "{\"a\":5,\"b\":[2.5,-3],\"c\":\"é/<x>\\u2028\"}");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_decode("Zm9v!"), None);
        assert_eq!(url_encode("a b&c/é~"), "a%20b%26c%2F%C3%A9~");
        assert_eq!(sha256_hex("abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        // RFC 4231, test case 2.
        assert_eq!(hmac_sha256_hex("what do ya want for nothing?", "Jefe"), "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
        assert_eq!(json_text(&json!({"url": "a/b", "name": "é", "sep": "\u{2028}"})), "{\"url\":\"a/b\",\"name\":\"é\",\"sep\":\"\\u2028\"}");
        let value = json!({"data": [{"id": "cus_1"}, {"id": "cus_2"}]});
        assert_eq!(data_get(&value, "data.1.id"), json!("cus_2"));
        assert_eq!(data_get(&value, "data.9.id"), Value::Null);
    }

    #[test]
    fn a_reply_stood_in_for_is_whole_from_what_is_given_of_it() {
        assert_eq!(http_reply(None), json!({"status": 200, "ok": true, "body": "", "json": null}));
        assert_eq!(http_reply(Some(&json!({"status": 404, "json": {"id": 7}}))), json!({"status": 404, "ok": false, "body": "{\"id\":7}", "json": {"id": 7}}));
        assert_eq!(http_reply(Some(&json!({"body": "[1,2]"}))), json!({"status": 200, "ok": true, "body": "[1,2]", "json": [1, 2]}));
        assert_eq!(http_reply(Some(&json!({"status": 201, "body": "made"}))), json!({"status": 201, "ok": true, "body": "made", "json": null}));
    }
}
