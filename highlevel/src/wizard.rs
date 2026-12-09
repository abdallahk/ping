//! The questions `init` and `new` ask at a terminal when no flag answers
//! them: the app's language, its name, its database and whether it has
//! pages. Each has an answer in brackets, which Enter takes, and a flag that
//! gives it without asking. With `--yes`, `--json`, or away from a terminal,
//! nothing is asked, and the flags and their defaults decide.

use std::io::{BufRead, IsTerminal, Write};

/// The languages, in the order they are offered: key, name, framework.
pub const LANGS: [(&str, &str, &str); 3] = [("php", "PHP", "Laravel"), ("go", "Go", "Laravel for Go"), ("rust", "Rust", "Laravel for Rust")];

/// The databases `init` offers for the app's default connection. Others
/// that Laravel knows (mariadb, sqlsrv) are written into app.json by hand.
pub const DATABASES: [(&str, &str, &str); 3] = [
    ("sqlite", "SQLite", "a file in the app, with nothing to set up"),
    ("mysql", "MySQL", "a server, whose address goes in .env"),
    ("pgsql", "PostgreSQL", "a server, whose address goes in .env"),
];

/// Whether a person is there to answer: standard input and output are both a terminal.
pub fn terminal() -> bool {
    std::io::stdin().is_terminal() && std::io::stdout().is_terminal()
}

/// The input ended (Ctrl-D) before every question was answered.
#[derive(Debug, PartialEq)]
pub struct Ended;

/// What the questions settled.
#[derive(Debug, PartialEq)]
pub struct Answers {
    /// The app's name: `init`'s, as `new` takes the folder's.
    pub name: Option<String>,
    pub lang: String,
    /// The default connection's driver: `init`'s.
    pub database: Option<String>,
    pub pages: bool,
}

impl Answers {
    /// The command that does the same without asking.
    pub fn command(&self, init: bool) -> String {
        let mut out = String::from(if init { "highlevel init" } else { "highlevel new" });
        if let Some(name) = &self.name {
            out.push_str(&format!(" --name {name}"));
        }
        out.push_str(&format!(" --lang {}", self.lang));
        if let Some(database) = self.database.as_deref().filter(|d| *d != "sqlite") {
            out.push_str(&format!(" --database {database}"));
        }
        match (init, self.pages) {
            (true, true) => out.push_str(" --pages"),
            (false, false) => out.push_str(" --no-pages"),
            _ => {}
        }
        out
    }
}

pub struct Ask<'a> {
    input: &'a mut dyn BufRead,
    out: &'a mut dyn Write,
    /// The questions are asked at a terminal that shows colour: see `term`.
    painted: bool,
    /// The line before was blank: a few words alone head what follows.
    after_blank: bool,
}

impl<'a> Ask<'a> {
    pub fn new(input: &'a mut dyn BufRead, out: &'a mut dyn Write) -> Self {
        Ask { input, out, painted: false, after_blank: false }
    }

    /// At the terminal itself, the questions take its look: what is asked
    /// stands out, what Enter takes is quieter.
    pub fn at_terminal(mut self) -> Self {
        self.painted = crate::term::styled();
        self
    }

    pub fn say(&mut self, text: &str) {
        if self.painted {
            let look = crate::term::Look { after_blank: self.after_blank, marks: true, ..Default::default() };
            let _ = writeln!(self.out, "{}", crate::term::folded(text, crate::term::paint(text, &look)));
        } else {
            let _ = writeln!(self.out, "{text}");
        }
        self.after_blank = text.trim().is_empty();
    }

    /// A blank line, unless the line before is one already.
    pub fn gap(&mut self) {
        if !self.after_blank {
            self.say("");
        }
    }

    /// What a screen of the CLI's own starts with: the name and version, and what the screen is for.
    pub fn title(&mut self, brand: &str, about: &str) {
        let line = if self.painted { format!("{brand}  {}", crate::term::dim(about)) } else { format!("{brand}: {about}.") };
        let _ = writeln!(self.out, "{line}");
        self.say("");
    }

    /// A command that would be run, shown before it is: `$ curl … | sh`.
    pub fn command(&mut self, script: &str) {
        let line = if self.painted { format!("  {} {}", crate::term::dim("$"), crate::term::code(script)) } else { format!("  $ {script}") };
        let _ = writeln!(self.out, "{line}");
        self.after_blank = false;
    }

    /// A line another program printed, set apart from the guide's own.
    pub fn quoted(&mut self, line: &str) {
        let shown = if self.painted { format!("  {} {}", crate::term::dim("│"), crate::term::dim(line)) } else { format!("  | {line}") };
        let _ = writeln!(self.out, "{shown}");
        self.after_blank = false;
    }

    /// A question as it is asked: `Install pnpm? [Y/n]: `, the part in
    /// brackets being what Enter takes.
    fn prompt(&self, question: &str, taken: &str) -> String {
        if self.painted {
            format!("{}{} {}: ", crate::term::ask(), crate::term::bold(question), crate::term::dim(&format!("[{taken}]")))
        } else {
            format!("{question} [{taken}]: ")
        }
    }

    /// One answer, trimmed.
    fn line(&mut self, prompt: &str) -> Result<String, Ended> {
        let _ = write!(self.out, "{prompt}");
        let _ = self.out.flush();
        self.after_blank = false;
        let mut line = String::new();
        match self.input.read_line(&mut line) {
            Ok(0) | Err(_) => {
                self.say("");
                Err(Ended)
            }
            Ok(_) => Ok(line.trim().to_string()),
        }
    }

    /// One of a few, by its number, its key or its name; Enter takes `default`.
    pub fn choose(&mut self, question: &str, options: &[(&str, &str, &str)], default: usize) -> Result<String, Ended> {
        let width = options.iter().map(|(_, name, _)| name.chars().count()).max().unwrap_or(0);
        if self.painted {
            // Each question stands apart from the answer before it.
            self.gap();
            let _ = writeln!(self.out, "{}", crate::term::bold(question));
            for (i, (_, name, about)) in options.iter().enumerate() {
                let _ = writeln!(self.out, "  {}  {name:<width$}  {}", crate::term::code(&(i + 1).to_string()), crate::term::dim(&about.replace('`', "")));
            }
        } else {
            self.say(question);
            for (i, (_, name, about)) in options.iter().enumerate() {
                self.say(&format!("  {}  {name:<width$}  {about}", i + 1));
            }
        }
        let numbers = (1..=options.len()).map(|n| n.to_string()).collect::<Vec<_>>();
        let (last, first) = numbers.split_last().expect("options to choose from");
        let which = format!("{} or {last}", first.join(", "));
        loop {
            let prompt = self.prompt(&format!("Choose {which}"), &(default + 1).to_string());
            let answer = self.line(&prompt)?.to_lowercase();
            if answer.is_empty() {
                return Ok(options[default].0.to_string());
            }
            let chosen = answer.parse::<usize>().ok().and_then(|n| n.checked_sub(1)).and_then(|i| options.get(i));
            let chosen = chosen.or_else(|| options.iter().find(|(key, name, _)| *key == answer || name.to_lowercase() == answer));
            match chosen {
                Some((key, _, _)) => return Ok(key.to_string()),
                None => self.say(&format!("Answer {which}.")),
            }
        }
    }

    /// Yes or no; Enter takes `default`.
    pub fn yes(&mut self, question: &str, default: bool) -> Result<bool, Ended> {
        let shown = if default { "Y/n" } else { "y/N" };
        // A question may start on a line of its own, after a blank one.
        let (before, question) = match question.strip_prefix('\n') {
            Some(rest) => ("\n", rest),
            None => ("", question),
        };
        let prompt = format!("{before}{}", self.prompt(question, shown));
        loop {
            match self.line(&prompt)?.to_lowercase().as_str() {
                "" => return Ok(default),
                "y" | "yes" => return Ok(true),
                "n" | "no" => return Ok(false),
                _ => self.say("Answer y or n."),
            }
        }
    }

    /// Some text; Enter takes `default`. `check` turns an answer into the
    /// value, or says what is wrong with it, and the question is asked again.
    pub fn text(&mut self, question: &str, default: &str, check: impl Fn(&str) -> Result<String, String>) -> Result<String, Ended> {
        let prompt = self.prompt(question, default);
        loop {
            let answer = self.line(&prompt)?;
            match check(if answer.is_empty() { default } else { &answer }) {
                Ok(value) => return Ok(value),
                Err(why) => self.say(&why),
            }
        }
    }

    fn intro(&mut self, what: &str) {
        self.say(&format!("{what} A few questions first: Enter takes the answer in brackets, and `--yes` takes them all."));
        self.say("");
    }

    fn lang(&mut self) -> Result<String, Ended> {
        self.choose("The app's language:", &LANGS, 0)
    }

    fn pages(&mut self) -> Result<bool, Ended> {
        self.yes("Pages for the models, on the starter kit, beside the API?", true)
    }

    /// `init`'s questions: the name, the language, the database and the pages.
    pub fn for_init(&mut self, folder: &str) -> Result<Answers, Ended> {
        self.intro("Starting the app's entries in this folder.");
        let name = self.text("The app's name", &folder_app_name(folder), |answer| {
            let name = app_name(answer);
            if name.is_empty() || !name.starts_with(|c: char| c.is_ascii_alphabetic()) {
                Err(format!("`{answer}` is not a name an app can have: it begins with a letter (a to z), then letters, digits and _."))
            } else {
                Ok(name)
            }
        })?;
        let lang = self.lang()?;
        let database = self.choose("Its database:", &DATABASES, 0)?;
        let pages = self.pages()?;
        self.say("");
        Ok(Answers { name: Some(name), lang, database: Some(database), pages })
    }

    /// `new`'s questions: the language and the pages.
    pub fn for_new(&mut self, shown: &str) -> Result<Answers, Ended> {
        self.intro(&format!("Making a new app in {shown}."));
        let lang = self.lang()?;
        let pages = self.pages()?;
        self.say("");
        Ok(Answers { name: None, lang, database: None, pages })
    }
}

/// A name as `init` writes it: snake case, each run of anything but letters
/// and digits one `_`.
pub fn app_name(text: &str) -> String {
    let chars: Vec<char> = text.trim().chars().flat_map(unaccented).collect();
    let mut words: Vec<String> = Vec::new();
    let mut word = String::new();
    for (i, &c) in chars.iter().enumerate() {
        if !c.is_ascii_alphanumeric() {
            if !word.is_empty() {
                words.push(std::mem::take(&mut word));
            }
            continue;
        }
        // A capital starts a word after a small letter or a digit (BookShop, Web3App),
        // and the last of a run of capitals starts one before a small letter (HTTPServer).
        if c.is_ascii_uppercase() && !word.is_empty() {
            let before = chars[i - 1];
            let small_after = chars.get(i + 1).is_some_and(|n| n.is_ascii_lowercase());
            if before.is_ascii_lowercase() || before.is_ascii_digit() || (before.is_ascii_uppercase() && small_after) {
                words.push(std::mem::take(&mut word));
            }
        }
        word.push(c.to_ascii_lowercase());
    }
    if !word.is_empty() {
        words.push(word);
    }
    words.join("_")
}

/// The name an app is given from its folder's: as `app_name` makes it,
/// with `app_` before one that begins with a digit (a folder `2025 shop` is
/// `app_2025_shop`), and `app` where no letter or digit is left.
pub fn folder_app_name(folder: &str) -> String {
    let name = app_name(folder);
    if name.is_empty() {
        "app".to_string()
    } else if name.starts_with(|c: char| c.is_ascii_digit()) {
        format!("app_{name}")
    } else {
        name
    }
}

/// A letter without its accent, as a name is written in a–z: é is e, ß is ss.
/// Other letters, of other scripts, are left out.
fn unaccented(c: char) -> Vec<char> {
    let plain = match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => "a",
        'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' | 'Ā' | 'Ă' | 'Ą' => "A",
        'æ' => "ae",
        'Æ' => "Ae",
        'ç' | 'ć' | 'č' => "c",
        'Ç' | 'Ć' | 'Č' => "C",
        'ď' | 'đ' => "d",
        'Ď' | 'Đ' => "D",
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ę' | 'ě' => "e",
        'È' | 'É' | 'Ê' | 'Ë' | 'Ē' | 'Ę' | 'Ě' => "E",
        'ğ' => "g",
        'Ğ' => "G",
        'ì' | 'í' | 'î' | 'ï' | 'ī' | 'ı' => "i",
        'Ì' | 'Í' | 'Î' | 'Ï' | 'Ī' | 'İ' => "I",
        'ł' => "l",
        'Ł' => "L",
        'ñ' | 'ń' | 'ň' => "n",
        'Ñ' | 'Ń' | 'Ň' => "N",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ő' => "o",
        'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' | 'Ō' | 'Ő' => "O",
        'œ' => "oe",
        'Œ' => "Oe",
        'ř' => "r",
        'Ř' => "R",
        'ś' | 'š' | 'ş' => "s",
        'Ś' | 'Š' | 'Ş' => "S",
        'ß' => "ss",
        'ť' | 'ţ' => "t",
        'Ť' | 'Ţ' => "T",
        'ù' | 'ú' | 'û' | 'ü' | 'ū' | 'ů' | 'ű' => "u",
        'Ù' | 'Ú' | 'Û' | 'Ü' | 'Ū' | 'Ů' | 'Ű' => "U",
        'ý' | 'ÿ' => "y",
        'Ý' | 'Ÿ' => "Y",
        'ź' | 'ż' | 'ž' => "z",
        'Ź' | 'Ż' | 'Ž' => "Z",
        c if c.is_ascii() => return vec![c],
        _ => " ",
    };
    plain.chars().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The answers given and what was printed, for `input` typed line by line.
    fn asked(input: &str, ask: impl FnOnce(&mut Ask) -> Result<Answers, Ended>) -> (Result<Answers, Ended>, String) {
        let mut input = std::io::Cursor::new(input.as_bytes().to_vec());
        let mut out = Vec::new();
        let answers = ask(&mut Ask::new(&mut input, &mut out));
        (answers, String::from_utf8(out).unwrap())
    }

    #[test]
    fn names_are_made_as_a_person_would_spell_them() {
        for (text, name) in [
            ("Book Shop", "book_shop"),
            ("BookShop", "book_shop"),
            ("CRM", "crm"),
            ("AI Notes", "ai_notes"),
            ("HR Portal", "hr_portal"),
            ("HTTPServer", "http_server"),
            ("Web3App", "web3_app"),
            ("Café Olé", "cafe_ole"),
            ("Straße", "strasse"),
            ("yoga-studio", "yoga_studio"),
            ("Магазин", ""),
        ] {
            assert_eq!(app_name(text), name, "{text}");
        }
        assert_eq!(folder_app_name("2025 shop"), "app_2025_shop");
        assert_eq!(folder_app_name("Магазин"), "app");
        assert_eq!(folder_app_name("Shop"), "shop");
    }

    #[test]
    fn enter_takes_every_answer_in_brackets() {
        let (answers, said) = asked("\n\n\n\n", |a| a.for_init("Book Shop"));
        let answers = answers.unwrap();
        assert_eq!(answers, Answers { name: Some("book_shop".into()), lang: "php".into(), database: Some("sqlite".into()), pages: true });
        assert_eq!(answers.command(true), "highlevel init --name book_shop --lang php --pages");
        assert!(said.contains("The app's name [book_shop]: "), "{said}");
        assert!(said.contains("  1  PHP   Laravel\n  2  Go    Laravel for Go\n  3  Rust  Laravel for Rust\nChoose 1, 2 or 3 [1]: "), "{said}");
        assert!(said.contains("  3  PostgreSQL  a server, whose address goes in .env\n"), "{said}");
        assert!(said.contains("Pages for the models, on the starter kit, beside the API? [Y/n]: "), "{said}");
    }

    #[test]
    fn a_choice_is_taken_by_its_number_key_or_name_and_asked_again_until_it_is_one() {
        let (answers, said) = asked("shop\nruby\n4\nRust\npgsql\nmaybe\nn\n", |a| a.for_init("x"));
        let answers = answers.unwrap();
        assert_eq!((answers.lang.as_str(), answers.database.as_deref(), answers.pages), ("rust", Some("pgsql"), false));
        assert_eq!(said.matches("Answer 1, 2 or 3.").count(), 2, "{said}");
        assert_eq!(said.matches("Answer y or n.").count(), 1, "{said}");
        assert_eq!(answers.command(true), "highlevel init --name shop --lang rust --database pgsql");
        let (answers, _) = asked("2\n\n", |a| a.for_new("this folder"));
        let answers = answers.unwrap();
        assert_eq!(answers, Answers { name: None, lang: "go".into(), database: None, pages: true });
        assert_eq!(answers.command(false), "highlevel new --lang go");
        let (answers, said) = asked("go\nno\n", |a| a.for_new("./shop"));
        assert_eq!(answers.unwrap().command(false), "highlevel new --lang go --no-pages");
        assert!(said.starts_with("Making a new app in ./shop. A few questions first"), "{said}");
    }

    #[test]
    fn a_name_that_is_no_name_is_asked_again() {
        let (answers, said) = asked("2shop\n---\nMy Shop\n\n\n\n", |a| a.for_init("x"));
        assert_eq!(answers.unwrap().name.as_deref(), Some("my_shop"));
        assert!(said.contains("`2shop` is not a name an app can have"), "{said}");
        assert_eq!(said.matches("is not a name").count(), 2, "{said}");
    }

    #[test]
    fn the_end_of_input_asks_no_more() {
        let (answers, said) = asked("shop\n", |a| a.for_init("x"));
        assert_eq!(answers, Err(Ended));
        assert!(said.ends_with("Choose 1, 2 or 3 [1]: \n"), "{said}");
    }
}
