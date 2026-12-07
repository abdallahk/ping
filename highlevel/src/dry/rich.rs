//! Formatted text as the generated app keeps it: cleaned the way the
//! `RichText` cast cleans it, so a dry run writes what the app would.
//! Only paragraphs, headings, emphasis, lists, quotes, code and links stay,
//! links only to the web or to mail, and no attribute but a link's address.

/// The tags that are kept.
const KEPT: [&str; 20] = ["p", "br", "h2", "h3", "strong", "b", "em", "i", "u", "s", "strike", "del", "a", "ul", "ol", "li", "blockquote", "code", "pre", "hr"];

/// Tags taken out with all they hold.
const DROPPED: [&str; 17] = [
    "script", "style", "iframe", "object", "embed", "template", "svg", "math", "head", "title", "meta", "link", "form", "input", "button", "select", "textarea",
];

/// Tags that hold nothing, so they are never closed.
const EMPTY: [&str; 14] = ["br", "hr", "img", "input", "meta", "link", "area", "base", "col", "embed", "source", "track", "wbr", "param"];

/// Tags that start a block of their own, so a paragraph before them ends.
const BLOCKS: [&str; 15] = ["p", "div", "h1", "h2", "h3", "h4", "h5", "h6", "ul", "ol", "blockquote", "pre", "hr", "table", "form"];

/// Tags whose content is text, not more tags.
const RAW: [&str; 4] = ["script", "style", "textarea", "title"];

#[derive(Debug)]
enum Node {
    Text(String),
    Element { tag: String, href: Option<String>, kids: Vec<Node> },
}

/// HTML with only what formatted text needs left in it.
pub fn clean(html: &str) -> String {
    if html.trim().is_empty() {
        return String::new();
    }
    let mut kept = walk(parse(html));
    // What is left is written out the way it is shown.
    let mut out = String::new();
    for node in kept.drain(..) {
        write(&node, &mut out);
    }
    out.trim().to_string()
}

fn rename(tag: &str) -> &str {
    match tag {
        "div" => "p",
        "h1" => "h2",
        "h4" | "h5" | "h6" => "h3",
        other => other,
    }
}

/// The nodes as they are once cleaned: dropped tags gone with their content,
/// unknown ones gone with their content left in place.
fn walk(nodes: Vec<Node>) -> Vec<Node> {
    let mut out = Vec::new();
    for node in nodes {
        match node {
            Node::Text(text) => out.push(Node::Text(text)),
            Node::Element { tag, href, kids } => {
                if DROPPED.contains(&tag.as_str()) {
                    continue;
                }
                let tag = rename(&tag).to_string();
                let kids = walk(kids);
                if !KEPT.contains(&tag.as_str()) {
                    out.extend(kids);
                    continue;
                }
                // A paragraph with nothing in it, as a list leaves behind, goes.
                let blank = kids.iter().all(|k| matches!(k, Node::Text(t) if decode(t).trim().is_empty()));
                if tag == "p" && blank {
                    continue;
                }
                let href = if tag == "a" { href.map(|h| h.trim().to_string()).filter(|h| safe(h)) } else { None };
                out.push(Node::Element { tag, href, kids });
            }
        }
    }
    out
}

/// Whether a link goes to the web, to mail, or to a page of the app.
fn safe(href: &str) -> bool {
    let lower = href.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:") || lower.starts_with('#') || (lower.starts_with('/') && !lower.starts_with("//"))
}

fn write(node: &Node, out: &mut String) {
    match node {
        Node::Text(text) => out.push_str(&escape_text(text)),
        Node::Element { tag, href, kids } => {
            out.push('<');
            out.push_str(tag);
            if let Some(href) = href {
                out.push_str(" href=\"");
                out.push_str(&decode(href).replace('&', "&amp;").replace('"', "&quot;"));
                out.push_str("\" rel=\"noopener noreferrer nofollow\"");
            }
            out.push('>');
            if EMPTY.contains(&tag.as_str()) {
                return;
            }
            for kid in kids {
                write(kid, out);
            }
            out.push_str("</");
            out.push_str(tag);
            out.push('>');
        }
    }
}

/// Text as it is written back: the entities it came with stay, and a bare
/// `<`, `>` or `&` is escaped.
fn escape_text(text: &str) -> String {
    decode(text).replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('\u{a0}', "&nbsp;")
}

/// The common entities read as the characters they stand for.
fn decode(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let end = after.find(';').filter(|&e| e <= 10);
        let named = end.map(|e| &after[..e]);
        let ch = named.and_then(|name| match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" | "#039" => Some('\''),
            "nbsp" => Some('\u{a0}'),
            n if n.starts_with("#x") || n.starts_with("#X") => u32::from_str_radix(&n[2..], 16).ok().and_then(char::from_u32),
            n if n.starts_with('#') => n[1..].parse::<u32>().ok().and_then(char::from_u32),
            _ => None,
        });
        match (ch, end) {
            (Some(ch), Some(e)) => {
                out.push(ch);
                rest = &after[e + 1..];
            }
            _ => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// A forgiving read of HTML into nodes: tags left open are closed at the end,
/// a closing tag with nothing open to match is passed over, and comments go.
fn parse(html: &str) -> Vec<Node> {
    // Each open element: its tag, its link, and what it holds so far.
    let mut stack: Vec<(String, Option<String>, Vec<Node>)> = vec![(String::new(), None, Vec::new())];
    let bytes = html.as_bytes();
    let mut i = 0;
    let mut text = String::new();
    let flush = |text: &mut String, stack: &mut Vec<(String, Option<String>, Vec<Node>)>| {
        if !text.is_empty() {
            stack.last_mut().expect("the root is never closed").2.push(Node::Text(std::mem::take(text)));
        }
    };
    let close = |stack: &mut Vec<(String, Option<String>, Vec<Node>)>| {
        let (tag, href, kids) = stack.pop().expect("only opened elements are closed");
        stack.last_mut().expect("the root is never closed").2.push(Node::Element { tag, href, kids });
    };
    while i < bytes.len() {
        if bytes[i] != b'<' {
            let next = html[i..].find('<').map_or(html.len(), |n| i + n);
            text.push_str(&html[i..next]);
            i = next;
            continue;
        }
        let rest = &html[i..];
        if rest.starts_with("<!--") {
            flush(&mut text, &mut stack);
            i += rest.find("-->").map_or(rest.len(), |n| n + 3);
            continue;
        }
        if rest.starts_with("<!") || rest.starts_with("<?") {
            flush(&mut text, &mut stack);
            i += rest.find('>').map_or(rest.len(), |n| n + 1);
            continue;
        }
        let closing = rest.starts_with("</");
        let name_at = if closing { 2 } else { 1 };
        let name_len = rest[name_at..].find(|c: char| !(c.is_ascii_alphanumeric() || c == '-')).unwrap_or(rest.len() - name_at);
        if name_len == 0 || !rest[name_at..].starts_with(|c: char| c.is_ascii_alphabetic()) {
            // A `<` that starts no tag is text.
            text.push('<');
            i += 1;
            continue;
        }
        let tag = rest[name_at..name_at + name_len].to_ascii_lowercase();
        let end = tag_end(rest).unwrap_or(rest.len());
        let inside = &rest[name_at + name_len..end.saturating_sub(1).max(name_at + name_len)];
        flush(&mut text, &mut stack);
        i += end;
        if closing {
            if let Some(at) = stack.iter().rposition(|(open, _, _)| *open == tag) {
                if at > 0 {
                    while stack.len() > at {
                        close(&mut stack);
                    }
                }
            }
            continue;
        }
        let href = if tag == "a" { attribute(inside, "href") } else { None };
        // A block ends a paragraph left open, and an item ends the one before it.
        let top = stack.last().map(|(open, _, _)| open.as_str()).unwrap_or_default();
        if (top == "p" && BLOCKS.contains(&tag.as_str())) || (top == "li" && tag == "li") {
            close(&mut stack);
        }
        if EMPTY.contains(&tag.as_str()) {
            stack.last_mut().expect("the root is never closed").2.push(Node::Element { tag, href, kids: Vec::new() });
            continue;
        }
        if RAW.contains(&tag.as_str()) {
            // Its content runs to its own closing tag, whatever it holds.
            let lower = html[i..].to_ascii_lowercase();
            let shut = format!("</{tag}");
            let stop = lower.find(&shut).map_or(html.len(), |n| i + n);
            let body = html[i..stop].to_string();
            i = html[stop..].find('>').map_or(html.len(), |n| stop + n + 1);
            stack.last_mut().expect("the root is never closed").2.push(Node::Element { tag, href, kids: vec![Node::Text(body)] });
            continue;
        }
        stack.push((tag, href, Vec::new()));
    }
    flush(&mut text, &mut stack);
    while stack.len() > 1 {
        close(&mut stack);
    }
    stack.pop().map(|(_, _, kids)| kids).unwrap_or_default()
}

/// Where a tag ends, past its `>`, minding quoted attribute values.
fn tag_end(rest: &str) -> Option<usize> {
    let mut quote: Option<char> = None;
    for (at, c) in rest.char_indices().skip(1) {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '>') => return Some(at + 1),
            _ => {}
        }
    }
    None
}

/// One attribute's value from inside a tag.
fn attribute(inside: &str, name: &str) -> Option<String> {
    let lower = inside.to_ascii_lowercase();
    let mut from = 0;
    while let Some(at) = lower[from..].find(name).map(|n| from + n) {
        from = at + name.len();
        let before = lower[..at].chars().last();
        if before.is_some_and(|c| !c.is_whitespace()) {
            continue;
        }
        let after = inside[from..].trim_start();
        let Some(value) = after.strip_prefix('=') else { continue };
        let value = value.trim_start();
        return Some(match value.chars().next() {
            Some(q @ ('"' | '\'')) => value[1..].split(q).next().unwrap_or_default().to_string(),
            _ => value.split(|c: char| c.is_whitespace() || c == '>').next().unwrap_or_default().to_string(),
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::clean;

    #[test]
    fn it_keeps_formatting_and_drops_the_rest() {
        assert_eq!(clean(r#"<h1 onclick="steal()">Kept</h1><script>steal()</script><a href="javascript:steal()">link</a>"#), "<h2>Kept</h2><a>link</a>");
        assert_eq!(clean("<p>Wool<script>steal()</script></p>"), "<p>Wool</p>");
        assert_eq!(
            clean(r#"<div class="x">A <b>bold</b> &amp; <span style="color:red">red</span></div><p></p><ul><li>One</li></ul><a href="HTTPS://ok.com" target="_blank">ok</a>"#),
            r#"<p>A <b>bold</b> &amp; red</p><ul><li>One</li></ul><a href="HTTPS://ok.com" rel="noopener noreferrer nofollow">ok</a>"#
        );
        assert_eq!(clean("<p>a < b <img src=x onerror=alert(1)><br>c</p><!-- note -->"), "<p>a &lt; b <br>c</p>");
        assert_eq!(clean("<p>open <em>and never closed"), "<p>open <em>and never closed</em></p>");
        assert_eq!(clean("<p>one<p>two<ul><li>a<li>b</ul>"), "<p>one</p><p>two</p><ul><li>a</li><li>b</li></ul>");
        assert_eq!(clean(r#"<a href=/orders/1>order</a><p/>"#), r#"<a href="/orders/1" rel="noopener noreferrer nofollow">order</a>"#);
        assert_eq!(clean("  "), "");
        assert_eq!(clean("plain words"), "plain words");
    }
}
