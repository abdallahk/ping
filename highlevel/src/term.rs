//! How the CLI looks at a terminal: weight, a little colour and a few marks,
//! added to the lines the commands print.
//!
//! Away from a terminal nothing is added: in a pipe, a file, a test, under
//! `--json` or `NO_COLOR`, every line is written as it was made, so scripts
//! and agents read the same plain text they always have. At a terminal the
//! same line is painted on its way out: `error` in red, what `plan` adds in
//! green, a command in backticks as a command. The colours are the
//! terminal's own sixteen, so each theme shows them in its own shades.

use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering};
use std::sync::OnceLock;

const RESET: &str = "\x1b[0m";
const BOLD: &str = "\x1b[1m";
const DIM: &str = "\x1b[2m";
const RED: &str = "\x1b[31m";
const GREEN: &str = "\x1b[32m";
const YELLOW: &str = "\x1b[33m";
const BLUE: &str = "\x1b[34m";
const MAGENTA: &str = "\x1b[35m";
const CYAN: &str = "\x1b[36m";
const BOLD_RED: &str = "\x1b[1;31m";
const BOLD_YELLOW: &str = "\x1b[1;33m";
const BOLD_GREEN: &str = "\x1b[1;32m";

/// Set by `--json`: what is printed is data, and stays as it is.
static DATA: AtomicBool = AtomicBool::new(false);
/// Whether standard output and standard error are painted: 0 not asked yet, 1 yes, 2 no.
static OUT: AtomicU8 = AtomicU8::new(0);
static ERR: AtomicU8 = AtomicU8::new(0);
/// The line before this one was blank, or there was none: a few words alone here head what follows.
static AFTER_BLANK: AtomicBool = AtomicBool::new(true);
/// The lines now printed are under a step: 1 under one that is done, 2 under one that is not.
static UNDER: AtomicU8 = AtomicU8::new(0);
/// How far in that step's mark is: what is further in is under it.
static UNDER_AT: AtomicUsize = AtomicUsize::new(0);
/// The lines now printed are the facts under a title: `folder`, `pinned`, each with what it is.
static FACTS: AtomicBool = AtomicBool::new(false);
/// The lines now printed are a diff's: `+` and `-` start what was added and taken away.
static IN_DIFF: AtomicBool = AtomicBool::new(false);

/// What is printed from here on is data: no line is painted.
pub fn data() {
    DATA.store(true, Ordering::Relaxed);
}

fn asked(kept: &AtomicU8, choice: impl Fn() -> anstream::ColorChoice) -> bool {
    if DATA.load(Ordering::Relaxed) {
        return false;
    }
    match kept.load(Ordering::Relaxed) {
        1 => true,
        2 => false,
        _ => {
            let yes = choice() != anstream::ColorChoice::Never;
            kept.store(if yes { 1 } else { 2 }, Ordering::Relaxed);
            yes
        }
    }
}

/// Whether what is printed is painted: a person is reading it at a terminal
/// that shows colour, and has not asked for none with `NO_COLOR`.
pub fn styled() -> bool {
    asked(&OUT, || anstream::AutoStream::choice(&std::io::stdout()))
}

fn styled_err() -> bool {
    asked(&ERR, || anstream::AutoStream::choice(&std::io::stderr()))
}

/// Whether the terminal shows marks such as ✓: any but an old Windows console.
fn marks() -> bool {
    !cfg!(windows) || std::env::var_os("WT_SESSION").is_some() || std::env::var_os("TERM_PROGRAM").is_some()
}

// ----------------------------------------------------------------- words

fn wrap(code: &str, text: &str) -> String {
    if styled() {
        format!("{code}{text}{RESET}")
    } else {
        text.to_string()
    }
}

/// A heading, or a name that the rest is about.
pub fn bold(text: &str) -> String {
    wrap(BOLD, text)
}

/// What can be read past: a default, a path, a note.
pub fn dim(text: &str) -> String {
    wrap(DIM, text)
}

/// A command to run, or something to type.
pub fn code(text: &str) -> String {
    wrap(CYAN, text)
}

/// Before the answer to a question.
pub fn ask() -> String {
    if styled() && marks() {
        format!("{CYAN}›{RESET} ")
    } else {
        String::new()
    }
}

/// The name and version, as each screen of the CLI's own starts.
pub fn brand(version: &str) -> String {
    if styled() {
        let mark = if marks() { "≋ " } else { "" };
        format!("{CYAN}{mark}{RESET}{BOLD}Highlevel{RESET} {DIM}{version}{RESET}")
    } else {
        format!("Highlevel {version}")
    }
}

// ---------------------------------------------------------------- lines

/// One line to standard output: painted at a terminal, as it is elsewhere.
pub fn line(text: &str) {
    if !styled() {
        // A line nobody reads any more is let go, as `dev` needs: it has processes to stop before it ends.
        let _ = writeln!(std::io::stdout().lock(), "{text}");
        return;
    }
    let mut out = anstream::stdout().lock();
    for each in text.split('\n') {
        let _ = writeln!(out, "{}", shown(each));
    }
}

/// Text to standard output that may hold several lines, or end part-way
/// through one: each whole line is painted, and what is left after the last
/// is written as it is, as a question waiting for its answer is.
pub fn part(text: &str) {
    if !styled() {
        let mut out = std::io::stdout().lock();
        let _ = write!(out, "{text}");
        let _ = out.flush();
        return;
    }
    let mut out = anstream::stdout().lock();
    let mut rest = text;
    while let Some(at) = rest.find('\n') {
        let _ = writeln!(out, "{}", shown(&rest[..at]));
        rest = &rest[at + 1..];
    }
    let _ = write!(out, "{rest}");
    let _ = out.flush();
}

/// A line of standard output as the terminal shows it: painted by what it
/// is and by the lines before it, and folded where the terminal is narrower.
fn shown(each: &str) -> String {
    let after_blank = AFTER_BLANK.swap(each.trim().is_empty(), Ordering::Relaxed);
    let diff = in_diff(each);
    let under_done = under(each);
    let fact = fact(each, after_blank);
    let painted = paint(each, &Look { after_blank, marks: marks(), diff, under_done, fact });
    if diff {
        return painted;
    }
    folded(each, painted)
}

/// Whether a line is under a step that is done: further in than its mark,
/// with no blank line between. What a step done says of itself can be read past.
fn under(line: &str) -> bool {
    if line.trim().is_empty() {
        UNDER.store(0, Ordering::Relaxed);
        return false;
    }
    let indent = line.len() - line.trim_start().len();
    let rest = &line[indent..];
    if let Some(done) = step(rest) {
        UNDER.store(if done { 1 } else { 2 }, Ordering::Relaxed);
        UNDER_AT.store(indent, Ordering::Relaxed);
        return false;
    }
    let state = UNDER.load(Ordering::Relaxed);
    if state != 0 && indent > UNDER_AT.load(Ordering::Relaxed) {
        return state == 1;
    }
    UNDER.store(0, Ordering::Relaxed);
    false
}

/// Whether a line is one of the facts under a title: the lines two spaces
/// in from a title to the first blank line.
fn fact(line: &str, after_blank: bool) -> bool {
    if line.trim().is_empty() {
        FACTS.store(false, Ordering::Relaxed);
        return false;
    }
    if after_blank && title(line).is_some() {
        FACTS.store(true, Ordering::Relaxed);
        return false;
    }
    FACTS.load(Ordering::Relaxed) && line.starts_with("  ") && !line.starts_with("   ")
}

/// A title: a name, and in brackets what kind of thing it names. `shop (php)`.
fn title(line: &str) -> Option<(&str, &str)> {
    let (name, about) = line.split_once(" (")?;
    let fits = !line.starts_with(' ')
        && line.ends_with(')')
        && line.len() <= 72
        && !name.is_empty()
        && !name.contains(": ")
        && !name.contains('`')
        && !name.ends_with(['.', ',', ';']);
    fits.then_some((name, about))
}

/// A step's line: `Some(true)` for one that is done, `Some(false)` for one that is not.
fn step(rest: &str) -> Option<bool> {
    if rest.starts_with("✓ ") {
        Some(true)
    } else if rest.starts_with("✗ ") || rest.starts_with("? ") || rest.starts_with("– ") {
        Some(false)
    } else {
        None
    }
}

// ---------------------------------------------------------------- width

/// How many columns the terminal has, when it says.
fn width() -> Option<usize> {
    static WIDTH: OnceLock<Option<usize>> = OnceLock::new();
    *WIDTH.get_or_init(|| {
        if let Some(columns) = std::env::var("COLUMNS").ok().and_then(|c| c.parse::<usize>().ok()) {
            return Some(columns);
        }
        columns()
    })
}

#[cfg(unix)]
fn columns() -> Option<usize> {
    for fd in [libc::STDOUT_FILENO, libc::STDERR_FILENO] {
        let mut size: libc::winsize = unsafe { std::mem::zeroed() };
        // The terminal answers with its size; anything else answers with an error.
        if unsafe { libc::ioctl(fd, libc::TIOCGWINSZ, &mut size) } == 0 && size.ws_col > 0 {
            return Some(size.ws_col as usize);
        }
    }
    None
}

#[cfg(not(unix))]
fn columns() -> Option<usize> {
    None
}

/// A painted text without its colours.
fn plain(painted: &str) -> String {
    let mut out = String::new();
    let mut rest = painted;
    while let Some(at) = rest.find('\x1b') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        rest = &rest[rest.find('m').map(|m| m + 1).unwrap_or(rest.len())..];
    }
    out.push_str(rest);
    out
}

/// How many columns a painted text takes: its characters, without its colours.
fn wide(painted: &str) -> usize {
    let mut count = 0;
    let mut rest = painted;
    while let Some(at) = rest.find('\x1b') {
        count += rest[..at].chars().count();
        rest = &rest[at..];
        rest = &rest[rest.find('m').map(|m| m + 1).unwrap_or(rest.len())..];
    }
    count + rest.chars().count()
}

/// A painted line, folded between words when it is wider than the terminal:
/// what runs over starts under the words it goes on from, not at the edge.
pub fn folded(line: &str, painted: String) -> String {
    match width() {
        Some(width) if width >= 40 && wide(&painted) > width => match hang(&plain(line)) {
            Some(hang) if hang + 20 <= width => fold(&painted, width, hang),
            _ => painted,
        },
        _ => painted,
    }
}

/// Where the lines after the first start, for a line too wide to show in
/// one: under the second column of a row, after a mark, or under its first
/// word. `None` for a line that is kept whole: data, and a command to copy.
fn hang(line: &str) -> Option<usize> {
    if is_data(line) {
        return None;
    }
    let indent = line.len() - line.trim_start().len();
    let rest = &line[indent..];
    if rest.starts_with("$ ") || !rest.contains(' ') {
        return None;
    }
    let mut chars = rest.chars();
    let first = chars.next()?;
    if matches!(first, '✓' | '✗' | '!' | '?' | '–' | '*' | '+' | '~' | '-' | '=') && chars.next() == Some(' ') {
        return Some(indent + 2);
    }
    // A row: a name, a gap, and what is said of it.
    if let Some(gap) = rest.find("  ") {
        let name = &rest[..gap];
        let after = rest[gap..].len() - rest[gap..].trim_start().len();
        let column = line[..indent + gap].chars().count() + after;
        if !name.contains(' ') && column <= 32 {
            return Some(column);
        }
    }
    Some(indent)
}

/// Fold a painted line at `width`, each line after the first starting at
/// `hang`. The colour in force where it folds is taken up again on the next line.
fn fold(painted: &str, width: usize, hang: usize) -> String {
    let mut out = String::new();
    let mut column = 0;
    let mut on: Vec<&str> = Vec::new();
    for (i, word) in painted.split(' ').enumerate() {
        let takes = wide(word);
        if i > 0 {
            if takes > 0 && column > hang && column + 1 + takes > width {
                if !on.is_empty() {
                    out.push_str(RESET);
                }
                out.push('\n');
                out.push_str(&" ".repeat(hang));
                for code in &on {
                    out.push_str(code);
                }
                column = hang;
            } else {
                out.push(' ');
                column += 1;
            }
        }
        out.push_str(word);
        column += takes;
        let mut rest = word;
        while let Some(at) = rest.find('\x1b') {
            rest = &rest[at..];
            let end = rest.find('m').map(|m| m + 1).unwrap_or(rest.len());
            if &rest[..end] == RESET {
                on.clear();
            } else {
                on.push(&rest[..end]);
            }
            rest = &rest[end..];
        }
    }
    out
}

/// Whether a line is a diff's: from its first `@@` or `---` to the first
/// line that is neither kept, added nor taken away.
fn in_diff(line: &str) -> bool {
    let starts = line.starts_with("@@") || line.starts_with("--- ") || line.starts_with("+++ ");
    let goes_on = line.starts_with([' ', '+', '-', '\\']);
    let now = starts || (IN_DIFF.load(Ordering::Relaxed) && goes_on);
    IN_DIFF.store(now, Ordering::Relaxed);
    now
}

/// What a line is painted by, beside its own words.
#[derive(Clone, Copy, Default)]
pub struct Look {
    /// The line before was blank.
    pub after_blank: bool,
    /// The terminal shows ✓ and ✗.
    pub marks: bool,
    /// The line is one of a diff.
    pub diff: bool,
    /// The line is under a step that is done.
    pub under_done: bool,
    /// The line is a fact under a title: a word, and what it is.
    pub fact: bool,
}

/// One line to standard error: painted at a terminal, as it is elsewhere.
pub fn error_line(text: &str) {
    if !styled_err() {
        let _ = writeln!(std::io::stderr().lock(), "{text}");
        return;
    }
    let mut out = anstream::stderr().lock();
    for each in text.split('\n') {
        let _ = writeln!(out, "{}", shown_error(each));
    }
}

/// Text to standard error that may hold several lines, or end part-way through one.
pub fn error_part(text: &str) {
    if !styled_err() {
        let mut out = std::io::stderr().lock();
        let _ = write!(out, "{text}");
        let _ = out.flush();
        return;
    }
    let mut out = anstream::stderr().lock();
    let mut rest = text;
    while let Some(at) = rest.find('\n') {
        let _ = writeln!(out, "{}", shown_error(&rest[..at]));
        rest = &rest[at + 1..];
    }
    let _ = write!(out, "{rest}");
    let _ = out.flush();
}

fn shown_error(each: &str) -> String {
    folded(each, paint(each, &Look { marks: marks(), ..Look::default() }))
}

/// Text with what it has in backticks shown as a command: the backticks go,
/// and the words between them take the command's colour. `base` is the style
/// of the text around, taken up again after each.
fn inline(text: &str, base: &str) -> String {
    let ticks = text.matches('`').count();
    if ticks == 0 || ticks % 2 != 0 {
        return if base.is_empty() { text.to_string() } else { format!("{base}{text}{RESET}") };
    }
    let mut out = String::from(base);
    for (i, part) in text.split('`').enumerate() {
        if i % 2 == 1 {
            out.push_str(&format!("{RESET}{CYAN}{part}{RESET}{base}"));
        } else {
            out.push_str(part);
        }
    }
    if !base.is_empty() {
        out.push_str(RESET);
    }
    out
}

/// A line that is data, not words: JSON, or a row of it.
fn is_data(line: &str) -> bool {
    let t = line.trim_start();
    t.starts_with(['{', '}', '[', ']', '"']) || t.starts_with("<?") || t.starts_with("//")
}

/// The colour of an HTTP method, as API tools show them.
fn method(word: &str) -> Option<&'static str> {
    Some(match word {
        "GET" => GREEN,
        "POST" => BLUE,
        "PUT" | "PATCH" => YELLOW,
        "DELETE" => RED,
        _ => return None,
    })
}

/// The colour of a status an endpoint answers with.
fn status(word: &str) -> Option<&'static str> {
    if word.len() != 3 {
        return None;
    }
    Some(match word.parse::<u16>().ok()? {
        200..=299 => GREEN,
        300..=399 => CYAN,
        400..=499 => YELLOW,
        500..=599 => RED,
        _ => return None,
    })
}

/// A line as a terminal shows it.
pub fn paint(line: &str, look: &Look) -> String {
    if line.trim().is_empty() || is_data(line) {
        return line.to_string();
    }
    let Look { after_blank, marks, diff, under_done, fact } = *look;
    let indent = line.len() - line.trim_start().len();
    let (pad, rest) = line.split_at(indent);

    // A diff, as `diff` and `upgrade` print one.
    if diff {
        return match line.as_bytes()[0] {
            b'@' => format!("{CYAN}{line}{RESET}"),
            b'+' | b'-' if line.starts_with("+++ ") || line.starts_with("--- ") => format!("{BOLD}{line}{RESET}"),
            b'+' => format!("{GREEN}{line}{RESET}"),
            b'-' => format!("{RED}{line}{RESET}"),
            _ => line.to_string(),
        };
    }

    // A step that is done, and one that is not; what a step done says under it can be read past.
    for (mark, colour) in [("✓ ", GREEN), ("✗ ", RED), ("? ", YELLOW), ("– ", DIM)] {
        if let Some(after) = rest.strip_prefix(mark) {
            return format!("{pad}{colour}{}{RESET} {}", mark.trim_end(), inline(after, ""));
        }
    }
    if under_done {
        return format!("{pad}{DIM}{rest}{RESET}");
    }
    // A fact under a title: the word that names it can be read past.
    if fact {
        if let Some(gap) = rest.find("  ") {
            let key = &rest[..gap];
            if !key.is_empty() && key.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
                return format!("{pad}{DIM}{key}{RESET}{}", inline(&rest[gap..], ""));
            }
        }
    }
    // A command to copy, as `setup` shows what it is about to run.
    if let Some(command) = rest.strip_prefix("$ ") {
        return format!("{pad}{DIM}${RESET} {CYAN}{command}{RESET}");
    }

    // A problem, as `check` reports each: `error[page]: unknown component`.
    for (word, colour) in [("error", BOLD_RED), ("warning", BOLD_YELLOW)] {
        if let Some(after) = rest.strip_prefix(word) {
            if let Some(message) = after.strip_prefix(": ") {
                return format!("{pad}{colour}{word}{RESET}{BOLD}:{RESET} {}", inline(message, ""));
            }
            if let Some((kind, message)) = after.strip_prefix('[').and_then(|a| a.split_once("]: ")) {
                return format!("{pad}{colour}{word}{RESET}{DIM}[{kind}]{RESET}{BOLD}:{RESET} {}", inline(message, BOLD));
            }
        }
    }
    // Where a problem is, and what to do about it.
    if let Some(at) = rest.strip_prefix("--> ") {
        return match at.split_once(": ") {
            Some((file, place)) => format!("{pad}{BLUE}-->{RESET} {file}{DIM}: {place}{RESET}"),
            None => format!("{pad}{BLUE}-->{RESET} {at}"),
        };
    }
    if let Some(help) = rest.strip_prefix("= help: ") {
        return format!("{pad}{BLUE}={RESET} {CYAN}help{RESET}: {}", inline(help, ""));
    }
    if let Some(note) = rest.strip_prefix("= note: ") {
        return format!("{pad}{BLUE}={RESET} {BOLD}note{RESET}: {}", inline(note, ""));
    }

    // What `plan` and `apply` do to a file, and what they change in the API.
    if indent == 2 {
        let marker = rest.chars().next().unwrap_or(' ');
        let colour = match marker {
            '+' => Some(GREEN),
            '~' => Some(YELLOW),
            '-' => Some(RED),
            '!' => Some(BOLD_RED),
            '=' => Some(DIM),
            _ => None,
        };
        if let (Some(colour), Some(what)) = (colour, rest.get(1..).and_then(|r| r.strip_prefix(' '))) {
            // A note after the path: `(yours from now on)`.
            let (path, note) = match what.split_once("   (") {
                Some((path, note)) => (path, format!("   {DIM}({note}{RESET}")),
                None => (what, String::new()),
            };
            if !path.contains(' ') {
                // A file: its folders can be read past, its name is what is looked for.
                let (folders, name) = path.rsplit_once('/').map(|(f, n)| (format!("{f}/"), n)).unwrap_or((String::new(), path));
                return if marker == '=' {
                    format!("{pad}{DIM}= {path}{RESET}{note}")
                } else {
                    format!("{pad}{colour}{marker}{RESET} {DIM}{folders}{RESET}{name}{note}")
                };
            }
            // Words after a dash are one of a list.
            if marker == '-' {
                return format!("{pad}{DIM}-{RESET} {}", inline(what, ""));
            }
            return format!("{pad}{colour}{marker}{RESET} {}", inline(what, ""));
        }
        for (verb, colour) in [("add", GREEN), ("remove", RED), ("change", YELLOW), ("keep", DIM)] {
            if let Some(what) = rest.strip_prefix(verb).and_then(|r| r.strip_prefix(' ')) {
                let (first, path) = what.split_once(' ').unwrap_or((what, ""));
                return match method(first) {
                    Some(m) => format!("{pad}{colour}{verb}{RESET} {m}{first}{RESET} {path}"),
                    None => format!("{pad}{colour}{verb}{RESET} {}", inline(what, "")),
                };
            }
        }
    }
    if let Some(after) = rest.strip_prefix("! ") {
        return format!("{pad}{YELLOW}!{RESET} {}", inline(after, ""));
    }
    // A command of Highlevel's own, alone or beside what it does, as the first screen lists them.
    if indent >= 2 && rest.starts_with("highlevel ") {
        return match rest.find("  ") {
            Some(gap) => format!("{pad}{CYAN}{}{RESET}{}", &rest[..gap], inline(&rest[gap..], "")),
            None => format!("{pad}{CYAN}{rest}{RESET}"),
        };
    }
    // And one that ends a line: `The same, without asking: highlevel init --lang go`.
    if !rest.contains('`') {
        if let Some((before, command)) = rest.split_once(": highlevel ") {
            return format!("{pad}{before}: {CYAN}highlevel {command}{RESET}");
        }
    }

    // An endpoint: its method, as `routes` lists them, or what it answered, as `try` says.
    if indent == 0 {
        let (first, after) = rest.split_once(' ').unwrap_or((rest, ""));
        if let Some(colour) = method(first) {
            // The path, then what it is and who may call it.
            let lead = after.len() - after.trim_start().len();
            let body = &after[lead..];
            return match body.find("  ") {
                // An endpoint anyone may call is the one to notice.
                Some(gap) => match body[gap..].strip_suffix("public") {
                    Some(what) if what.ends_with(' ') => format!("{colour}{first}{RESET} {}{}{DIM}{what}{RESET}{YELLOW}public{RESET}", &after[..lead], &body[..gap]),
                    _ => format!("{colour}{first}{RESET} {}{}{DIM}{}{RESET}", &after[..lead], &body[..gap], &body[gap..]),
                },
                None => format!("{colour}{first}{RESET} {after}"),
            };
        }
        if let Some(colour) = status(first) {
            let (second, tail) = after.split_once(' ').unwrap_or((after, ""));
            if let Some(m) = method(second) {
                return match tail.split_once("   ") {
                    Some((path, who)) => format!("{colour}{BOLD}{first}{RESET} {m}{second}{RESET} {BOLD}{path}{RESET}   {DIM}{who}{RESET}"),
                    None => format!("{colour}{BOLD}{first}{RESET} {m}{second}{RESET} {BOLD}{tail}{RESET}"),
                };
            }
        }
    }

    // What to do next, and what a list is marked with.
    for lead in ["Next:", "Then:", "Later:", "Or:"] {
        if let Some(after) = rest.strip_prefix(lead) {
            return format!("{pad}{BOLD}{lead}{RESET}{}", inline(after, ""));
        }
    }
    if let Some(after) = rest.strip_prefix("* ") {
        return format!("{pad}{CYAN}*{RESET} {}", inline(after, ""));
    }
    if rest.starts_with("(* = ") || (rest.starts_with('(') && rest.ends_with(')') && indent > 0) {
        return format!("{pad}{DIM}{rest}{RESET}");
    }

    // How it went, in a line: a check that passed, a count of problems.
    if indent == 0 {
        if let Some(after) = rest.strip_prefix("The app is valid") {
            let mark = if marks { format!("{GREEN}✓{RESET} ") } else { String::new() };
            return format!("{mark}{BOLD_GREEN}The app is valid{RESET}{}", inline(after, ""));
        }
        let counted = rest.split_once(' ').is_some_and(|(n, after)| n.parse::<u32>().is_ok() && (after.starts_with("problem found.") || after.starts_with("problems found.")));
        if counted {
            let (count, after) = rest.split_once(". ").unwrap_or((rest.trim_end_matches('.'), ""));
            let mark = if marks { format!("{RED}✗{RESET} ") } else { String::new() };
            return format!("{mark}{BOLD_RED}{count}.{RESET}{}{}", if after.is_empty() { "" } else { " " }, inline(after, ""));
        }
    }

    // A title: what the lines under it are about, and in brackets what kind of thing it is.
    if after_blank {
        if let Some((name, about)) = title(line) {
            return format!("{BOLD}{name}{RESET} {DIM}({about}{RESET}");
        }
    }
    // A few words alone after a blank line head what follows: `Languages`.
    let heads = indent == 0
        && after_blank
        && rest.len() <= 48
        && rest.split_whitespace().count() <= 5
        && !rest.contains('`')
        && !rest.contains(": ")
        && !rest.contains("  ")
        && !rest.ends_with(['.', '?', '!', ',', ';'])
        && rest.chars().next().is_some_and(char::is_uppercase);
    if heads {
        return format!("{BOLD}{}{RESET}", rest.strip_suffix(':').unwrap_or(rest)) + if rest.ends_with(':') { ":" } else { "" };
    }
    // And a word or two before a colon name what the line is about: `Features: parts of the app`.
    if indent == 0 && after_blank {
        if let Some((lead, after)) = rest.split_once(": ") {
            let names = lead.split(' ').count() <= 3
                && lead.chars().all(|c| c.is_alphabetic() || c == ' ')
                && lead.chars().next().is_some_and(char::is_uppercase);
            if names {
                return format!("{BOLD}{lead}{RESET}: {}", inline(after, ""));
            }
        }
    }

    format!("{pad}{}", inline(rest, ""))
}

/// A label before each line of what `dev` runs: `web   | `.
pub fn label(label: &str, painted: bool) -> String {
    if !painted {
        return format!("{label:<6}| ");
    }
    let colour = match label {
        "web" => CYAN,
        "queue" => MAGENTA,
        "cron" => YELLOW,
        "vite" | "app" => BLUE,
        "apply" | "db" => GREEN,
        _ => BOLD,
    };
    format!("{colour}{label:<6}{RESET}{DIM}│{RESET} ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_painted_line_says_what_the_line_said() {
        // Colour is added; but for the backticks of a command and a mark before a verdict, no word changes.
        for line in [
            "error[page]: unknown component `stta`",
            "  --> highlevel/pages/Catalog.json: Catalog: blocks.1.blocks.0.type",
            "  = help: did you mean `stat`?",
            "  + app/Models/Order.php   (yours from now on)",
            "  ~ routes/highlevel/api.php",
            "  - app/Models/Old.php",
            "  add GET /api/v1/products",
            "  remove DELETE /api/v1/products/{id}",
            "Languages",
            "  folder     /tmp/shop",
            "173 to create, 0 to update, 0 to delete, 0 unchanged.",
            "Next: highlevel dev",
            "  ✓ PHP 8.3 or later: 8.3.6",
            "  ✗ A Laravel app in this folder",
            "POST   /api/v1/auth/login            User login        public",
            "200 GET /api/v1/products   as nobody signed in",
        ] {
            assert_eq!(plain(&paint(line, &after_blank())), line.replace('`', ""), "{line}");
        }
        for line in ["+added line", "-removed line", "@@ -1,3 +1,4 @@", " kept", "--- a/file", "+++ b/file"] {
            assert_eq!(plain(&paint(line, &Look { diff: true, ..Look::default() })), line);
        }
        let marked = Look { marks: true, ..Look::default() };
        assert_eq!(plain(&paint("The app is valid: 5 models.", &marked)), "✓ The app is valid: 5 models.");
        assert_eq!(plain(&paint("2 problems found. Nothing was changed.", &marked)), "✗ 2 problems found. Nothing was changed.");
        assert_eq!(plain(&paint("2 problems found. Nothing was changed.", &Look::default())), "2 problems found. Nothing was changed.");
    }

    fn after_blank() -> Look {
        Look { after_blank: true, ..Look::default() }
    }

    fn once(line: &str) -> String {
        paint(line, &Look { marks: true, ..Look::default() })
    }

    #[test]
    fn a_diff_runs_from_its_first_mark_to_the_first_line_that_is_not_its_own() {
        IN_DIFF.store(false, Ordering::Relaxed);
        // A list item is not a line taken away.
        assert!(!in_diff("- a list item"));
        assert!(in_diff("--- a/routes/web.php"));
        assert!(in_diff("@@ -1 +1 @@"));
        assert!(in_diff("-old"));
        assert!(in_diff(" kept"));
        assert!(!in_diff("Then something else."));
        assert!(!in_diff("-not a diff any more"));
    }

    #[test]
    fn data_is_left_as_it_is() {
        for line in ["{\"ok\": true}", "  \"name\": \"Order\",", "[", "  ]", "<?php", ""] {
            assert_eq!(paint(line, &after_blank()), line);
        }
        // A backtick with no pair is not a command.
        assert_eq!(once("  the ` key"), "  the ` key");
    }

    #[test]
    fn a_heading_is_a_few_words_alone_after_a_blank_line() {
        assert!(paint("Database connections", &after_blank()).starts_with(BOLD));
        assert!(!once("Database connections").contains(BOLD));
        assert!(!paint("Nothing was changed.", &after_blank()).contains(BOLD));
        assert!(!paint("highlevel dev runs the app", &after_blank()).contains(BOLD));
        assert!(!paint("  indented words", &after_blank()).contains(BOLD));
    }

    #[test]
    fn each_kind_of_line_takes_its_colour() {
        assert!(once("error: no project here").starts_with(BOLD_RED));
        assert!(once("warning[model]: unused").starts_with(BOLD_YELLOW));
        assert!(once("  + app/Models/Order.php").contains(GREEN));
        assert!(once("  ~ app/Models/Order.php").contains(YELLOW));
        assert!(once("  - app/Models/Order.php").contains(RED));
        assert!(once("  add POST /api/v1/orders").contains(BLUE));
        assert!(once("DELETE /api/v1/orders/{id}   Order delete").starts_with(RED));
        assert!(once("404 GET /api/v1/orders/9   as Ada").starts_with(YELLOW));
        assert!(once("  ✓ Node.js, which builds the pages").contains(GREEN));
        assert!(once("Run `highlevel plan` to see them.").contains(&format!("{CYAN}highlevel plan{RESET}")));
        // A command inside a bold message gives the weight back after it.
        let nested = once("error[page]: unknown component `stta` here");
        assert!(nested.contains(&format!("{CYAN}stta{RESET}{BOLD} here")), "{nested:?}");
    }
}
