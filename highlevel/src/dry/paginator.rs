//! A page of a list, as Laravel's paginator writes it into an API resource
//! collection, which every language Highlevel writes answers with: `links`
//! to the first, last, previous and next pages, and in `meta` the pages a
//! page bar shows. A link keeps what was asked (the search, the filters, the
//! sort), in the order it was asked, then the page.
//!
//! The dry run writes a link as its path and query, `/api/v1/orders?page=2`;
//! an app writes it with its scheme and host, which a case does not hold.

use serde_json::{json, Map, Value};

/// How many pages a page bar shows on each side of the current one.
const ON_EACH_SIDE: usize = 3;

/// The `links` and `meta` of a page: `current` of `last`, holding `count`
/// records from `per_page` a page, `total` in all.
pub fn paginated(path: &str, asked: &Map<String, Value>, current: usize, per_page: usize, count: usize, total: usize) -> (Value, Value) {
    let last = total.div_ceil(per_page).max(1);
    let url = |page: usize| format!("{path}?{}", link_query(asked, page.max(1)));
    let previous = (current > 1).then(|| url(current - 1));
    let next = (current < last).then(|| url(current + 1));
    let mut bar = vec![json!({"url": previous, "label": "&laquo; Previous", "page": (current > 1).then(|| current - 1), "active": false})];
    for element in window(current, last) {
        bar.push(match element {
            Some(page) => json!({"url": url(page), "label": page.to_string(), "page": page, "active": page == current}),
            None => json!({"url": null, "label": "...", "active": false}),
        });
    }
    bar.push(json!({"url": next, "label": "Next &raquo;", "page": (current < last).then(|| current + 1), "active": false}));
    let first_item = (count > 0).then(|| (current - 1) * per_page + 1);
    let links = json!({"first": url(1), "last": url(last), "prev": previous, "next": next});
    let meta = json!({
        "current_page": current,
        "from": first_item,
        "last_page": last,
        "links": bar,
        "path": path,
        "per_page": per_page,
        "to": first_item.map(|first| first + count - 1),
        "total": total,
    });
    (links, meta)
}

/// The pages a page bar shows, as Laravel's `UrlWindow` lays them out: every
/// page of a short list; of a long one the first pages, a gap (`None`), the
/// pages around the current one, a gap, and the last pages.
pub fn window(current: usize, last: usize) -> Vec<Option<usize>> {
    let range = |from: usize, to: usize| (from..=to).map(Some).collect::<Vec<_>>();
    if last < ON_EACH_SIDE * 2 + 8 {
        return range(1, last);
    }
    let window = ON_EACH_SIDE + 4;
    let (start, slider, finish) = if current <= window {
        (range(1, window + ON_EACH_SIDE), None, range(last - 1, last))
    } else if current > last - window {
        (range(1, 2), None, range(last - (window + ON_EACH_SIDE - 1), last))
    } else {
        (range(1, 2), Some(range(current - ON_EACH_SIDE, current + ON_EACH_SIDE)), range(last - 1, last))
    };
    let mut out = start;
    if let Some(slider) = slider {
        out.push(None);
        out.extend(slider);
    }
    out.push(None);
    out.extend(finish);
    out
}

/// The query of a link, as Laravel writes it (`Arr::query`, RFC 3986): what
/// was asked, in its order, a list as `key[0]=…`, with what is blank left
/// out as Laravel's middleware leaves it out; then the page.
pub fn link_query(asked: &Map<String, Value>, page: usize) -> String {
    let mut parts = Vec::new();
    for (key, value) in asked.iter().filter(|(key, _)| *key != "page") {
        pairs(key, value, &mut parts);
    }
    parts.push(format!("page={page}"));
    parts.join("&")
}

fn pairs(key: &str, value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Null => {}
        Value::Array(items) => {
            for (at, item) in items.iter().enumerate() {
                pairs(&format!("{key}[{at}]"), item, out);
            }
        }
        Value::Object(map) => {
            for (inner, item) in map {
                pairs(&format!("{key}[{inner}]"), item, out);
            }
        }
        Value::Bool(yes) => out.push(format!("{}={}", encode(key), u8::from(*yes))),
        Value::Number(n) => out.push(format!("{}={}", encode(key), n)),
        Value::String(text) => {
            // Laravel trims what is sent, and takes an empty text as nothing.
            let text = text.trim();
            if !text.is_empty() {
                out.push(format!("{}={}", encode(key), encode(text)));
            }
        }
    }
}

/// PHP's `rawurlencode`.
fn encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_bar_is_laid_out_as_laravel_lays_it_out() {
        let shown = |current, last| window(current, last).iter().map(|p| p.map_or("…".to_string(), |p| p.to_string())).collect::<Vec<_>>().join(" ");
        assert_eq!(shown(1, 1), "1");
        assert_eq!(shown(2, 13), "1 2 3 4 5 6 7 8 9 10 11 12 13");
        assert_eq!(shown(1, 20), "1 2 3 4 5 6 7 8 9 10 … 19 20");
        assert_eq!(shown(7, 20), "1 2 3 4 5 6 7 8 9 10 … 19 20");
        assert_eq!(shown(10, 20), "1 2 … 7 8 9 10 11 12 13 … 19 20");
        assert_eq!(shown(14, 20), "1 2 … 11 12 13 14 15 16 17 18 19 20");
    }

    #[test]
    fn a_link_keeps_what_was_asked_then_the_page() {
        let asked = json!({"search": " ada ", "page": "3", "status": ["paid", "shipped"], "records": {"sort": "-total"}, "note": "", "per_page": 2, "x y": "a&b"});
        assert_eq!(
            link_query(asked.as_object().unwrap(), 2),
            "search=ada&status%5B0%5D=paid&status%5B1%5D=shipped&records%5Bsort%5D=-total&per_page=2&x%20y=a%26b&page=2"
        );
        let (links, meta) = paginated("/api/v1/orders", &Map::new(), 2, 2, 1, 3);
        assert_eq!(links, json!({"first": "/api/v1/orders?page=1", "last": "/api/v1/orders?page=2", "prev": "/api/v1/orders?page=1", "next": null}));
        assert_eq!((meta["from"].as_u64(), meta["to"].as_u64(), meta["last_page"].as_u64()), (Some(3), Some(3), Some(2)));
        assert_eq!(meta["links"][0], json!({"url": "/api/v1/orders?page=1", "label": "&laquo; Previous", "page": 1, "active": false}));
        assert_eq!(meta["links"][2], json!({"url": "/api/v1/orders?page=2", "label": "2", "page": 2, "active": true}));
        assert_eq!(meta["links"][3], json!({"url": null, "label": "Next &raquo;", "page": null, "active": false}));
        // A page past the last has nothing on it, and still links back.
        let (links, meta) = paginated("/api/v1/orders", &Map::new(), 9, 2, 0, 3);
        assert_eq!((links["prev"].as_str(), meta["from"].is_null(), meta["to"].is_null()), (Some("/api/v1/orders?page=8"), true, true));
    }
}
