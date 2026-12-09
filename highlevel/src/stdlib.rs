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
    /// A returned type that ends in `?` may be nothing, and one that ends in
    /// `[]` is a list of them.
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
const A: Option<&str> = Some("any");

pub const FUNCTIONS: &[StdFn] = &[
    // Text
    f("str.upper", &[("text", "text")], T, None, said!("Upper case"), "\\Illuminate\\Support\\Str::upper({0})"),
    f("str.lower", &[("text", "text")], T, None, said!("Lower case"), "\\Illuminate\\Support\\Str::lower({0})"),
    f("str.title", &[("text", "text")], T, None, said!("Capitalise each word"), "\\Illuminate\\Support\\Str::title({0})"),
    f("str.slug", &[("text", "text")], T, None, said!("A URL-safe form: `Hello World` to `hello-world`"), "\\Illuminate\\Support\\Str::slug({0})"),
    f("str.trim", &[("text", "text")], T, None, said!("Remove spaces at both ends"), "trim((string) {0})"),
    f("str.length", &[("text", "text")], I, None, said!("Number of characters"), "mb_strlen((string) {0})"),
    f("str.limit", &[("text", "text"), ("length", "integer")], T, None, said!("Cut to a length, ending in `...`"), "\\Illuminate\\Support\\Str::limit({0}, {1})"),
    f("str.contains", &[("text", "text"), ("part", "text")], B, None, said!("Whether the text contains the part"), "str_contains((string) {0}, (string) {1})"),
    f("str.starts_with", &[("text", "text"), ("part", "text")], B, None, said!("Whether the text starts with the part"), "str_starts_with((string) {0}, (string) {1})"),
    f("str.ends_with", &[("text", "text"), ("part", "text")], B, None, said!("Whether the text ends with the part"), "str_ends_with((string) {0}, (string) {1})"),
    f("str.replace", &[("text", "text"), ("search", "text"), ("with", "text")], T, None, said!("Replace every occurrence"), "str_replace((string) {1}, (string) {2}, (string) {0})"),
    f("str.join", &[("first", "any"), ("second", "any")], T, None, said!("Two values as one text"), "{0} . {1}"),
    f("str.uuid", &[], T, None, said!("A new unique id"), "(string) \\Illuminate\\Support\\Str::uuid()"),
    f("str.random", &[("length", "integer")], T, None, said!("Random letters and digits"), "\\Illuminate\\Support\\Str::random({0})"),
    f("str.split", &[("text", "text"), ("separator", "text")], Some("text[]"), None, said!("The parts of a text between each separator: `a,b` by `,` to `a` and `b`"), "\\Highlevel\\split({0}, {1})"),
    f("str.pad_left", &[("text", "text"), ("length", "integer"), ("pad", "text")], T, None, said!("Made a length by adding the pad in front: `7` to `007`"), "\\Highlevel\\pad_left({0}, {1}, {2})"),
    f("str.base64_encode", &[("text", "text")], T, None, said!("As base64"), "base64_encode((string) {0})"),
    f("str.base64_decode", &[("text", "text")], T, None, said!("Base64 read back to its text; empty when it is not base64"), "(string) base64_decode((string) {0}, true)"),
    f("str.url_encode", &[("text", "text")], T, None, said!("Made safe to put in a URL: a space as `%20`"), "rawurlencode((string) {0})"),
    // Numbers
    f("num.add", &[("a", "decimal"), ("b", "decimal")], D, None, said!("a + b"), "{0} + {1}"),
    f("num.subtract", &[("a", "decimal"), ("b", "decimal")], D, None, said!("a - b"), "{0} - {1}"),
    f("num.multiply", &[("a", "decimal"), ("b", "decimal")], D, None, said!("a * b"), "{0} * {1}"),
    f("num.divide", &[("a", "decimal"), ("b", "decimal")], D, None, said!("a / b"), "{0} / {1}"),
    f("num.round", &[("number", "decimal"), ("places", "integer")], D, None, said!("Round to decimal places"), "round((float) {0}, {1})"),
    f("num.min", &[("a", "decimal"), ("b", "decimal")], D, None, said!("The smaller of two"), "min({0}, {1})"),
    f("num.max", &[("a", "decimal"), ("b", "decimal")], D, None, said!("The larger of two"), "max({0}, {1})"),
    f("num.abs", &[("number", "decimal")], D, None, said!("Without its sign"), "abs({0})"),
    f("num.floor", &[("number", "decimal")], I, None, said!("The whole number at or below"), "(int) floor((float) {0})"),
    f("num.ceil", &[("number", "decimal")], I, None, said!("The whole number at or above"), "(int) ceil((float) {0})"),
    f("num.format", &[("number", "decimal"), ("places", "integer")], T, None, said!("As text with thousands separators: `1,234.50`"), "number_format((float) {0}, {1})"),
    // Tests, for `when`
    f("is.equal", &[("a", "any"), ("b", "any")], B, None, said!("Whether two values are equal"), "{0} == {1}"),
    f("is.empty", &[("value", "any")], B, None, said!("Whether a value is missing or blank"), "blank({0})"),
    f("is.present", &[("value", "any")], B, None, said!("Whether a value is there and not blank"), "filled({0})"),
    f("is.greater", &[("a", "decimal"), ("b", "decimal")], B, None, said!("a > b"), "{0} > {1}"),
    f("is.less", &[("a", "decimal"), ("b", "decimal")], B, None, said!("a < b"), "{0} < {1}"),
    f("is.at_least", &[("a", "decimal"), ("b", "decimal")], B, None, said!("a >= b"), "{0} >= {1}"),
    f("is.at_most", &[("a", "decimal"), ("b", "decimal")], B, None, said!("a <= b"), "{0} <= {1}"),
    f("is.not", &[("value", "boolean")], B, None, said!("The opposite"), "! {0}"),
    f("is.both", &[("a", "boolean"), ("b", "boolean")], B, None, said!("Whether both are true"), "{0} && {1}"),
    f("is.either", &[("a", "boolean"), ("b", "boolean")], B, None, said!("Whether at least one is true"), "{0} || {1}"),
    // Lists
    f("list.count", &[("list", "list")], I, None, said!("How many there are in a list"), "collect({0})->count()"),
    f("list.is_empty", &[("list", "list")], B, None, said!("Whether a list has nothing in it"), "collect({0})->isEmpty()"),
    f("list.first", &[("list", "list")], Some("any?"), None, said!("The first item of a list; nothing when it is empty"), "collect({0})->first()"),
    f("list.last", &[("list", "list")], Some("any?"), None, said!("The last item of a list; nothing when it is empty"), "collect({0})->last()"),
    f("list.contains", &[("list", "list"), ("value", "any")], B, None, said!("Whether a list has the value in it"), "\\Highlevel\\contains({0}, {1})"),
    f("list.join", &[("list", "list"), ("separator", "text")], T, None, said!("The items as one text, the separator between each"), "collect({0})->implode((string) {1})"),
    f("list.pluck", &[("list", "list"), ("field", "text")], Some("any[]"), None, said!("One field of each item: the `id` of every object"), "collect({0})->pluck((string) {1})->all()"),
    f("list.sum", &[("list", "list")], D, None, said!("The numbers of a list added up"), "collect({0})->sum()"),
    // Who is calling
    f("auth.user", &[], Some("User?"), None, said!("The signed-in user, when the work is done for a request"), "\\Illuminate\\Support\\Facades\\Auth::user()"),
    // Dates
    f("date.now", &[], DT, None, said!("The current moment"), "now()"),
    f("date.today", &[], DT, None, said!("The start of today"), "today()"),
    f("date.add_days", &[("date", "datetime"), ("days", "integer")], DT, None, said!("A date moved by a number of days"), "\\Illuminate\\Support\\Carbon::parse({0})->addDays({1})"),
    f("date.format", &[("date", "datetime"), ("format", "text")], T, None, said!("A date as text, in PHP's date format letters"), "\\Illuminate\\Support\\Carbon::parse({0})->format({1})"),
    f("date.add_hours", &[("date", "datetime"), ("hours", "integer")], DT, None, said!("A date moved by a number of hours"), "\\Illuminate\\Support\\Carbon::parse({0})->addHours({1})"),
    f("date.add_months", &[("date", "datetime"), ("months", "integer")], DT, None, said!("A date moved by a number of months; 31 January and a month is 3 March, as Carbon counts"), "\\Illuminate\\Support\\Carbon::parse({0})->addMonths({1})"),
    f("date.start_of_month", &[("date", "datetime")], DT, None, said!("Midnight on the first of the date's month"), "\\Illuminate\\Support\\Carbon::parse({0})->startOfMonth()"),
    f("date.is_past", &[("date", "datetime")], B, None, said!("Whether the date is before now"), "\\Illuminate\\Support\\Carbon::parse({0})->isPast()"),
    f("date.timestamp", &[("date", "datetime")], I, None, said!("Seconds since 1 January 1970, as Unix counts them"), "\\Illuminate\\Support\\Carbon::parse({0})->getTimestamp()"),
    f("date.diff_days", &[("from", "datetime"), ("to", "datetime")], I, None, said!("Whole days between two dates"), "(int) \\Illuminate\\Support\\Carbon::parse({0})->diffInDays(\\Illuminate\\Support\\Carbon::parse({1}))"),
    // JSON
    f("json.encode", &[("value", "any")], T, None, said!("A value as JSON text"), "json_encode({0}, JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE)"),
    f("json.decode", &[("text", "text")], A, None, said!("JSON text read back to a value; nothing when it is not JSON"), "json_decode((string) {0})"),
    f("json.get", &[("value", "any"), ("path", "text")], A, None, said!("What is at a dot path inside a value: `data.0.id`"), "data_get({0}, (string) {1})"),
    // Hashes
    f("hash.sha256", &[("text", "text")], T, None, said!("The SHA-256 hash, as 64 hex digits"), "hash('sha256', (string) {0})"),
    f("hash.hmac_sha256", &[("text", "text"), ("key", "text")], T, None, said!("The HMAC of a text with SHA-256 and a key, as hex digits, as webhooks are signed"), "hash_hmac('sha256', (string) {0}, (string) {1})"),
    // Secrets
    f("secret.get", &[("name", "text")], T, None, said!("A secret the app is given in `.env`, by its name: `STRIPE_SECRET`"), "(string) config('highlevel.secrets.'.{0})"),
    // Log
    f("log.info", &[("message", "text")], None, None, said!("Write to the app log"), "\\Illuminate\\Support\\Facades\\Log::info({0})"),
    f("log.warning", &[("message", "text")], None, None, said!("Write a warning to the app log"), "\\Illuminate\\Support\\Facades\\Log::warning({0})"),
    f("log.error", &[("message", "text")], None, None, said!("Write an error to the app log"), "\\Illuminate\\Support\\Facades\\Log::error({0})"),
    // Primitives
    f("mail.send", &[("to", "text"), ("subject", "text"), ("body", "text")], None, Some("mail"), said!("Send a plain-text email"), "\\Illuminate\\Support\\Facades\\Mail::raw({2}, fn ($message) => $message->to({0})->subject({1}))"),
    f("cache.get", &[("key", "text")], Some("any"), Some("cache"), said!("Read a cached value"), "\\Illuminate\\Support\\Facades\\Cache::get({0})"),
    f("cache.put", &[("key", "text"), ("value", "any"), ("seconds", "integer")], None, Some("cache"), said!("Cache a value for a time"), "\\Illuminate\\Support\\Facades\\Cache::put({0}, {1}, {2})"),
    f("cache.forget", &[("key", "text")], None, Some("cache"), said!("Remove a cached value"), "\\Illuminate\\Support\\Facades\\Cache::forget({0})"),
    f("http.get", &[("url", "text")], T, Some("http"), said!("Fetch a URL and return its body"), "\\Illuminate\\Support\\Facades\\Http::get({0})->body()"),
    f("http.post", &[("url", "text"), ("body", "text")], T, Some("http"), said!("Post a body to a URL and return the reply"), "\\Illuminate\\Support\\Facades\\Http::withBody({1})->post({0})->body()"),
    f("http.send", &[("method", "text"), ("url", "text"), ("headers", "any"), ("body", "any")], A, Some("http"), said!("Send a request; its reply's `status`, `ok`, `body` and `json`"), "\\Highlevel\\http_send({0}, {1}, {2}, {3})"),
    f("storage.put", &[("path", "text"), ("contents", "text")], None, Some("storage"), said!("Write a file"), "\\Illuminate\\Support\\Facades\\Storage::put({0}, {1})"),
    f("storage.get", &[("path", "text")], T, Some("storage"), said!("Read a file"), "\\Illuminate\\Support\\Facades\\Storage::get({0})"),
    f("storage.exists", &[("path", "text")], B, Some("storage"), said!("Whether a file exists"), "\\Illuminate\\Support\\Facades\\Storage::exists({0})"),
    f("storage.delete", &[("path", "text")], None, Some("storage"), said!("Delete a file"), "\\Illuminate\\Support\\Facades\\Storage::delete({0})"),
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
    ("list.implode", "list.join"),
    ("list.includes", "list.contains"),
    ("list.has", "list.contains"),
    ("str.explode", "str.split"),
    ("str.base64", "str.base64_encode"),
    ("str.urlencode", "str.url_encode"),
    ("json.parse", "json.decode"),
    ("json.stringify", "json.encode"),
    ("hash.hmac", "hash.hmac_sha256"),
    ("env.get", "secret.get"),
    ("http.request", "http.send"),
    ("date.add_hour", "date.add_hours"),
    ("date.add_month", "date.add_months"),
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
