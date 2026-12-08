//! What arrived in each version of Highlevel, read from its changelog, which
//! is compiled into the binary: `upgrade` says what arrived between the
//! version that last wrote a project's state and this one.

use crate::project::version;
use serde::Serialize;

const CHANGELOG: &str = include_str!("../CHANGELOG.md");

/// A version's section of the changelog.
#[derive(Debug, Serialize)]
pub struct Section {
    /// As its heading gives it: `0.2.0`, `0.1`.
    pub version: String,
    /// The whole heading: `0.1.0 (8 December 2026)`.
    pub heading: String,
    /// What the version was about, in the words under its heading.
    pub about: String,
    pub items: Vec<Item>,
}

impl Section {
    /// The first sentence of what the version was about, without its full stop.
    pub fn lead(&self) -> &str {
        first_sentence(&self.about).trim_end_matches('.')
    }
}

/// One bullet of a section.
#[derive(Debug, Serialize)]
pub struct Item {
    /// Its bold lead, or its first sentence where it has none.
    pub headline: String,
    /// All it says.
    pub text: String,
}

/// The sections of the versions after `from`, up to and including `to`,
/// newest first, as the changelog lists them. A version with no section of
/// its own (a patch release with no notes) is fine; one that is not a version
/// is refused.
pub fn between(from: &str, to: &str) -> Result<Vec<Section>, String> {
    between_in(CHANGELOG, from, to)
}

fn between_in(text: &str, from: &str, to: &str) -> Result<Vec<Section>, String> {
    let known = |v: &str| version(v).ok_or_else(|| format!("`{v}` is not a version of Highlevel"));
    let (from, to) = (known(from)?, known(to)?);
    Ok(sections(text).into_iter().filter(|s| version(&s.version).is_some_and(|v| from < v && v <= to)).collect())
}

/// Every section headed by a version. Others, such as Planned, are left out.
fn sections(text: &str) -> Vec<Section> {
    let mut out: Vec<Section> = Vec::new();
    // Whether the lines read belong to a version's section.
    let mut within = false;
    for line in text.lines() {
        if let Some(heading) = line.strip_prefix("## ") {
            let named = heading.split_whitespace().next().unwrap_or_default();
            within = version(named).is_some();
            if within {
                out.push(Section { version: named.to_string(), heading: heading.trim().to_string(), about: String::new(), items: Vec::new() });
            }
            continue;
        }
        if line.starts_with("# ") {
            within = false;
        }
        let Some(section) = out.last_mut().filter(|_| within) else { continue };
        if let Some(item) = line.strip_prefix("- ") {
            section.items.push(Item { headline: String::new(), text: item.trim().to_string() });
        } else if line.trim().is_empty() {
            continue;
        } else if let Some(item) = section.items.last_mut().filter(|_| line.starts_with(' ')) {
            // A bullet carried on over the next line.
            item.text.push(' ');
            item.text.push_str(line.trim());
        } else if section.items.is_empty() {
            if !section.about.is_empty() {
                section.about.push(' ');
            }
            section.about.push_str(line.trim());
        }
    }
    for section in &mut out {
        section.about = plain(&section.about);
        for item in &mut section.items {
            item.headline = headline(&item.text);
            item.text = plain(&item.text);
        }
    }
    out
}

/// A bullet's headline: its bold lead, written as a title with its own
/// full stop (`**Go and Rust.**`); or else its first sentence. A lead that
/// is only a name (`**status** reports each language…`, `**init** and
/// **target**: the languages…`) says nothing alone, so the sentence it
/// begins is the headline.
fn headline(text: &str) -> String {
    let mut lead = String::new();
    if let Some(mut rest) = text.strip_prefix("**") {
        while let Some(end) = rest.find("**") {
            lead.push_str(&rest[..end]);
            rest = &rest[end + 2..];
            let Some((joint, more)) = [" and **", ", **"].iter().find_map(|joint| rest.strip_prefix(joint).map(|more| (joint, more))) else { break };
            lead.push_str(&joint[..joint.len() - 2]);
            rest = more;
        }
    }
    if !lead.trim_end().ends_with('.') {
        lead = first_sentence(text).to_string();
    }
    plain(lead.trim().trim_end_matches(['.', ':']))
}

/// Up to the first full stop that ends a sentence, outside code.
fn first_sentence(text: &str) -> &str {
    let mut code = false;
    for (i, c) in text.char_indices() {
        match c {
            '`' => code = !code,
            '.' if !code && text[i + 1..].starts_with(' ') => return &text[..i],
            _ => {}
        }
    }
    text
}

/// Markdown as it reads in a terminal: no bold, and a link as its text.
fn plain(text: &str) -> String {
    let text = text.replace("**", "");
    let mut out = String::new();
    let mut rest = text.as_str();
    while let Some(open) = rest.find('[') {
        let after = &rest[open + 1..];
        let link = after
            .find("](")
            .filter(|&close| !after[..close].contains(['[', ']']))
            .and_then(|close| after[close + 2..].find(')').map(|end| (close, close + 2 + end)));
        match link {
            Some((close, end)) => {
                out.push_str(&rest[..open]);
                out.push_str(&after[..close]);
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[..=open]);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::VERSION;

    const NOTES: &str = "# Changelog

What arrived in each version.

## Planned

- `highlevel deploy`: not yet.

## 0.7.0 (1 March 2027)

Pages in Vue.

- **Vue.** The pages on the kit's Vue version. See [the pages](docs/pages.md).
- **`init`** and **`target`**: the languages.
- **`plan`** lists more,
  over two lines.

## 0.6.0 (7 December 2026)

Go and Rust. Held to one suite.

- **Go and Rust.** From the same entries.

## 0.4

- A list, a form and a record page: `add ui`. More.
";

    fn versions(found: &[Section]) -> Vec<&str> {
        found.iter().map(|s| s.version.as_str()).collect()
    }

    #[test]
    fn what_arrived_between_two_versions_is_read_from_the_changelog() {
        // The versions in between, newest first; not the one already had.
        assert_eq!(versions(&between_in(NOTES, "0.3.0", "0.7.0").unwrap()), ["0.7.0", "0.6.0", "0.4"]);
        assert_eq!(versions(&between_in(NOTES, "0.6.0", "0.7.0").unwrap()), ["0.7.0"]);
        assert_eq!(versions(&between_in(NOTES, "0.4.0", "0.6.0").unwrap()), ["0.6.0"]);
        // A version with no section of its own: what came after it.
        assert_eq!(versions(&between_in(NOTES, "0.5.0", "0.7.0").unwrap()), ["0.7.0", "0.6.0"]);
        // This version with no section yet, and none since: nothing.
        assert!(between_in(NOTES, "0.7.0", "0.7.1").unwrap().is_empty());
        assert!(between_in(NOTES, "0.7.0", "0.7.0").unwrap().is_empty());
        // A version the changelog has not reached, or no version at all.
        assert!(between_in(NOTES, "0.9.0", "0.9.2").unwrap().is_empty());
        assert_eq!(between_in(NOTES, "next", "0.7.0").unwrap_err(), "`next` is not a version of Highlevel");

        let all = between_in(NOTES, "0.1.0", "1.0.0").unwrap();
        let seven = &all[0];
        assert_eq!((seven.heading.as_str(), seven.about.as_str()), ("0.7.0 (1 March 2027)", "Pages in Vue."));
        let headlines: Vec<&str> = seven.items.iter().map(|i| i.headline.as_str()).collect();
        // A lead that is only a name says nothing alone: it is given with the rest of its sentence.
        assert_eq!(headlines, ["Vue", "`init` and `target`: the languages", "`plan` lists more, over two lines"]);
        assert_eq!(seven.items[0].text, "Vue. The pages on the kit's Vue version. See the pages.");
        assert_eq!(seven.items[2].text, "`plan` lists more, over two lines.");
        assert_eq!(all[1].about, "Go and Rust. Held to one suite.");
        // A bullet with no bold lead is headed by its first sentence.
        assert_eq!(all[2].items[0].headline, "A list, a form and a record page: `add ui`");
        assert!(all[2].about.is_empty());
    }

    #[test]
    fn the_changelog_in_the_binary_has_this_version() {
        let all = between("0.0.0", VERSION).unwrap();
        assert!(all.iter().any(|s| s.version == VERSION), "CHANGELOG.md has no section for {VERSION}");
        assert!(all.iter().all(|s| !s.items.is_empty() && s.items.iter().all(|i| !i.headline.is_empty())));
        // No headline of any version is a bare name, such as `status` or "The docs".
        for section in &all {
            let headlines: Vec<&str> = section.items.iter().map(|i| i.headline.as_str()).collect();
            assert!(headlines.iter().all(|h| !(h.starts_with('`') && h.ends_with('`') && h.matches('`').count() == 2) && *h != "The docs"), "{}: {headlines:#?}", section.version);
        }
        // The first release's, as `upgrade` shows them.
        let first = all.iter().find(|s| s.version == "0.1.0").expect("the first release's section");
        let headlines: Vec<&str> = first.items.iter().map(|i| i.headline.as_str()).collect();
        assert!(headlines.contains(&"Go and Rust"), "{headlines:#?}");
        for begun in ["`highlevel conform` plays the dry runs", "`highlevel new` makes the app", "The docs are split by task"] {
            assert!(headlines.iter().any(|h| h.starts_with(begun)), "{begun}: {headlines:#?}");
        }
        // From a version with no notes of its own, this version's notes; from this version, none.
        assert!(versions(&between("0.0.9", VERSION).unwrap()).contains(&VERSION));
        assert!(between(VERSION, VERSION).unwrap().is_empty());
    }
}
