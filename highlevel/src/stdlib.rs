//! The standard functions: what a step can call directly, with nothing to
//! declare and nothing to write. Highlevel implements each one in every
//! target language.
//!
//! Anything this list does not cover is a native function: declared as a
//! service, written by hand, and called by name in the same way.

use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct StdFn {
    pub name: &'static str,
    /// (name, type). Types: text, integer, decimal, boolean, datetime, any, list.
    /// A returned type that ends in `?` may be nothing.
    pub params: &'static [(&'static str, &'static str)],
    pub returns: Option<&'static str>,
    /// The primitive the app must declare to call it.
    pub uses: Option<&'static str>,
    pub about: &'static str,
    /// The PHP it becomes; `{0}` is the first argument.
    #[serde(skip)]
    pub php: &'static str,
}

const fn f(
    name: &'static str,
    params: &'static [(&'static str, &'static str)],
    returns: Option<&'static str>,
    uses: Option<&'static str>,
    about: &'static str,
    php: &'static str,
) -> StdFn {
    StdFn { name, params, returns, uses, about, php }
}

const T: Option<&str> = Some("text");
const I: Option<&str> = Some("integer");
const D: Option<&str> = Some("decimal");
const B: Option<&str> = Some("boolean");
const DT: Option<&str> = Some("datetime");

pub const FUNCTIONS: &[StdFn] = &[
    // Text
    f("str.upper", &[("text", "text")], T, None, "Upper case", "\\Illuminate\\Support\\Str::upper({0})"),
    f("str.lower", &[("text", "text")], T, None, "Lower case", "\\Illuminate\\Support\\Str::lower({0})"),
    f("str.title", &[("text", "text")], T, None, "Capitalise each word", "\\Illuminate\\Support\\Str::title({0})"),
    f("str.slug", &[("text", "text")], T, None, "A URL-safe form: `Hello World` to `hello-world`", "\\Illuminate\\Support\\Str::slug({0})"),
    f("str.trim", &[("text", "text")], T, None, "Remove spaces at both ends", "trim((string) {0})"),
    f("str.length", &[("text", "text")], I, None, "Number of characters", "mb_strlen((string) {0})"),
    f("str.limit", &[("text", "text"), ("length", "integer")], T, None, "Cut to a length, ending in `...`", "\\Illuminate\\Support\\Str::limit({0}, {1})"),
    f("str.contains", &[("text", "text"), ("part", "text")], B, None, "Whether the text contains the part", "str_contains((string) {0}, (string) {1})"),
    f("str.starts_with", &[("text", "text"), ("part", "text")], B, None, "Whether the text starts with the part", "str_starts_with((string) {0}, (string) {1})"),
    f("str.ends_with", &[("text", "text"), ("part", "text")], B, None, "Whether the text ends with the part", "str_ends_with((string) {0}, (string) {1})"),
    f("str.replace", &[("text", "text"), ("search", "text"), ("with", "text")], T, None, "Replace every occurrence", "str_replace((string) {1}, (string) {2}, (string) {0})"),
    f("str.join", &[("first", "any"), ("second", "any")], T, None, "Two values as one text", "{0} . {1}"),
    f("str.uuid", &[], T, None, "A new unique id", "(string) \\Illuminate\\Support\\Str::uuid()"),
    f("str.random", &[("length", "integer")], T, None, "Random letters and digits", "\\Illuminate\\Support\\Str::random({0})"),
    // Numbers
    f("num.add", &[("a", "decimal"), ("b", "decimal")], D, None, "a + b", "{0} + {1}"),
    f("num.subtract", &[("a", "decimal"), ("b", "decimal")], D, None, "a - b", "{0} - {1}"),
    f("num.multiply", &[("a", "decimal"), ("b", "decimal")], D, None, "a * b", "{0} * {1}"),
    f("num.divide", &[("a", "decimal"), ("b", "decimal")], D, None, "a / b", "{0} / {1}"),
    f("num.round", &[("number", "decimal"), ("places", "integer")], D, None, "Round to decimal places", "round((float) {0}, {1})"),
    f("num.min", &[("a", "decimal"), ("b", "decimal")], D, None, "The smaller of two", "min({0}, {1})"),
    f("num.max", &[("a", "decimal"), ("b", "decimal")], D, None, "The larger of two", "max({0}, {1})"),
    f("num.abs", &[("number", "decimal")], D, None, "Without its sign", "abs({0})"),
    f("num.format", &[("number", "decimal"), ("places", "integer")], T, None, "As text with thousands separators: `1,234.50`", "number_format((float) {0}, {1})"),
    // Tests, for `when`
    f("is.equal", &[("a", "any"), ("b", "any")], B, None, "Whether two values are equal", "{0} == {1}"),
    f("is.empty", &[("value", "any")], B, None, "Whether a value is missing or blank", "blank({0})"),
    f("is.present", &[("value", "any")], B, None, "Whether a value is there and not blank", "filled({0})"),
    f("is.greater", &[("a", "decimal"), ("b", "decimal")], B, None, "a > b", "{0} > {1}"),
    f("is.less", &[("a", "decimal"), ("b", "decimal")], B, None, "a < b", "{0} < {1}"),
    f("is.at_least", &[("a", "decimal"), ("b", "decimal")], B, None, "a >= b", "{0} >= {1}"),
    f("is.at_most", &[("a", "decimal"), ("b", "decimal")], B, None, "a <= b", "{0} <= {1}"),
    f("is.not", &[("value", "boolean")], B, None, "The opposite", "! {0}"),
    f("is.both", &[("a", "boolean"), ("b", "boolean")], B, None, "Whether both are true", "{0} && {1}"),
    f("is.either", &[("a", "boolean"), ("b", "boolean")], B, None, "Whether at least one is true", "{0} || {1}"),
    // Lists
    f("list.count", &[("list", "list")], I, None, "How many there are in a list", "collect({0})->count()"),
    f("list.is_empty", &[("list", "list")], B, None, "Whether a list has nothing in it", "collect({0})->isEmpty()"),
    // Who is calling
    f("auth.user", &[], Some("User?"), None, "The signed-in user, when the work is done for a request", "\\Illuminate\\Support\\Facades\\Auth::user()"),
    // Dates
    f("date.now", &[], DT, None, "The current moment", "now()"),
    f("date.today", &[], DT, None, "The start of today", "today()"),
    f("date.add_days", &[("date", "datetime"), ("days", "integer")], DT, None, "A date moved by a number of days", "\\Illuminate\\Support\\Carbon::parse({0})->addDays({1})"),
    f("date.format", &[("date", "datetime"), ("format", "text")], T, None, "A date as text, in PHP's date format letters", "\\Illuminate\\Support\\Carbon::parse({0})->format({1})"),
    f("date.diff_days", &[("from", "datetime"), ("to", "datetime")], I, None, "Whole days between two dates", "(int) \\Illuminate\\Support\\Carbon::parse({0})->diffInDays(\\Illuminate\\Support\\Carbon::parse({1}))"),
    // Log
    f("log.info", &[("message", "text")], None, None, "Write to the app log", "\\Illuminate\\Support\\Facades\\Log::info({0})"),
    f("log.warning", &[("message", "text")], None, None, "Write a warning to the app log", "\\Illuminate\\Support\\Facades\\Log::warning({0})"),
    f("log.error", &[("message", "text")], None, None, "Write an error to the app log", "\\Illuminate\\Support\\Facades\\Log::error({0})"),
    // Primitives
    f("mail.send", &[("to", "text"), ("subject", "text"), ("body", "text")], None, Some("mail"), "Send a plain-text email", "\\Illuminate\\Support\\Facades\\Mail::raw({2}, fn ($message) => $message->to({0})->subject({1}))"),
    f("cache.get", &[("key", "text")], Some("any"), Some("cache"), "Read a cached value", "\\Illuminate\\Support\\Facades\\Cache::get({0})"),
    f("cache.put", &[("key", "text"), ("value", "any"), ("seconds", "integer")], None, Some("cache"), "Cache a value for a time", "\\Illuminate\\Support\\Facades\\Cache::put({0}, {1}, {2})"),
    f("cache.forget", &[("key", "text")], None, Some("cache"), "Remove a cached value", "\\Illuminate\\Support\\Facades\\Cache::forget({0})"),
    f("http.get", &[("url", "text")], T, Some("http"), "Fetch a URL and return its body", "\\Illuminate\\Support\\Facades\\Http::get({0})->body()"),
    f("http.post", &[("url", "text"), ("body", "text")], T, Some("http"), "Post a body to a URL and return the reply", "\\Illuminate\\Support\\Facades\\Http::withBody({1})->post({0})->body()"),
    f("storage.put", &[("path", "text"), ("contents", "text")], None, Some("storage"), "Write a file", "\\Illuminate\\Support\\Facades\\Storage::put({0}, {1})"),
    f("storage.get", &[("path", "text")], T, Some("storage"), "Read a file", "\\Illuminate\\Support\\Facades\\Storage::get({0})"),
    f("storage.exists", &[("path", "text")], B, Some("storage"), "Whether a file exists", "\\Illuminate\\Support\\Facades\\Storage::exists({0})"),
    f("storage.delete", &[("path", "text")], None, Some("storage"), "Delete a file", "\\Illuminate\\Support\\Facades\\Storage::delete({0})"),
];

pub fn find(name: &str) -> Option<&'static StdFn> {
    FUNCTIONS.iter().find(|f| f.name == name)
}

/// What other languages call some of these, and what they are called here.
const OTHER_NAMES: &[(&str, &str)] = &[
    ("is.eq", "is.equal"),
    ("is.same", "is.equal"),
    ("is.gt", "is.greater"),
    ("is.greater_than", "is.greater"),
    ("is.lt", "is.less"),
    ("is.less_than", "is.less"),
    ("is.gte", "is.at_least"),
    ("is.lte", "is.at_most"),
    ("is.and", "is.both"),
    ("is.or", "is.either"),
    ("is.blank", "is.empty"),
    ("is.null", "is.empty"),
    ("is.filled", "is.present"),
    ("is.set", "is.present"),
    ("str.concat", "str.join"),
    ("num.sum", "num.add"),
    ("num.plus", "num.add"),
    ("num.minus", "num.subtract"),
    ("num.times", "num.multiply"),
    ("list.length", "list.count"),
    ("list.size", "list.count"),
];

/// Help for a standard function there is not: the one meant, or how to
/// write it with the ones there are.
pub fn near(name: &str) -> Option<String> {
    // `is.not_equal`: no such function, but `is.not` of `is.equal` says it.
    let negated = ["not_", "not"].iter().find_map(|not| {
        let (space, rest) = name.split_once('.')?;
        let inner = format!("{space}.{}", rest.strip_prefix(not)?);
        let inner = find(&inner).map(|f| f.name).or_else(|| OTHER_NAMES.iter().find(|(o, _)| *o == inner).map(|(_, f)| *f))?;
        Some(inner)
    });
    if let Some(inner) = negated.filter(|_| find("is.not").is_some()) {
        return Some(format!(
            "there is no `{name}`: put `{inner}` inside `is.not`, as in `{{\"call\": \"is.not\", \"args\": [{{\"call\": \"{inner}\", \"args\": [\"$order.status\", \"draft\"]}}]}}`"
        ));
    }
    if let Some((_, meant)) = OTHER_NAMES.iter().find(|(other, _)| *other == name) {
        return Some(format!("did you mean `{meant}`?"));
    }
    crate::check::suggest(name, FUNCTIONS.iter().map(|f| f.name))
}

/// Whether a value of type `actual` can be passed where `expected` is asked for.
pub fn fits(actual: &str, expected: &str) -> bool {
    let class = |t: &str| {
        match t {
            "integer" | "decimal" | "money" => "number",
            // A file is its path on the disk; rich text is HTML.
            "text" | "longtext" | "richtext" | "email" | "enum" | "file" | "image" => "text",
            "date" | "datetime" => "date",
            other => other,
        }
        .to_string()
    };
    if actual == "any" || expected == "any" || actual == expected {
        return true;
    }
    // A whole number is asked for by name; any number passes for a decimal.
    if expected == "integer" {
        return false;
    }
    class(actual) == class(expected)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalogue_is_well_formed() {
        let mut seen = std::collections::HashSet::new();
        for function in FUNCTIONS {
            assert!(seen.insert(function.name), "{} is listed twice", function.name);
            // A native function has no dot in its name, so the two can never collide.
            assert!(function.name.contains('.'), "{}", function.name);
            for (i, _) in function.params.iter().enumerate() {
                assert!(function.php.contains(&format!("{{{i}}}")), "{} never uses argument {i}", function.name);
            }
            assert!(!function.php.contains(&format!("{{{}}}", function.params.len())), "{}", function.name);
        }
    }

    #[test]
    fn types_fit_by_class() {
        assert!(fits("money", "decimal"));
        assert!(fits("email", "text"));
        assert!(fits("date", "datetime"));
        assert!(fits("Order", "any"));
        assert!(!fits("decimal", "integer"));
        assert!(!fits("text", "decimal"));
        assert!(!fits("Order", "Customer"));
    }
}
