//! `highlevel:user`, played as every app runs it: a user made, or the name,
//! role or password of the user with an email changed. See
//! `gen::user_command` for the command and its words.

use super::steps::Run;
pub use super::values::is_email;
use super::world::{id_of, USER};
pub use crate::gen::user_command::NAME;
use crate::gen::user_command as words;
use serde_json::{json, Value};

/// What the command is given: its email, and the name, role and password,
/// each none where it is not given or given empty.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Asked {
    pub email: Option<String>,
    pub name: Option<String>,
    pub role: Option<String>,
    pub password: Option<String>,
}

/// What the command is given, from the words after its name, as artisan reads
/// them: the email, then `--name=…`, `--role=…` and `--password=…`, each also
/// as `--role admin`.
pub fn asked(words: &[String]) -> Result<Asked, String> {
    let mut asked = Asked::default();
    let mut rest = words.iter();
    let takes = "It takes an email, then --name, --role and --password";
    while let Some(word) = rest.next() {
        let Some(option) = word.strip_prefix("--") else {
            if asked.email.is_some() {
                return Err(format!("`{NAME}` takes one email, and `{word}` is a second. {takes}."));
            }
            asked.email = Some(word.clone());
            continue;
        };
        let (key, value) = match option.split_once('=') {
            Some((key, value)) => (key, value.to_string()),
            None => (option, rest.next().filter(|next| !next.starts_with("--")).cloned().unwrap_or_default()),
        };
        let slot = match key {
            "name" => &mut asked.name,
            "role" => &mut asked.role,
            "password" => &mut asked.password,
            other => return Err(format!("`{NAME}` takes no `--{other}`. {takes}.")),
        };
        *slot = Some(value).filter(|v| !v.is_empty());
    }
    asked.email = asked.email.filter(|e| !e.is_empty());
    Ok(asked)
}

/// The command as it is typed, with the password left out: `highlevel:user ada@example.com --role=admin`.
pub fn line(asked: &Asked) -> String {
    let mut out = NAME.to_string();
    if let Some(email) = &asked.email {
        out.push_str(&format!(" {email}"));
    }
    for (key, value) in [("name", &asked.name), ("role", &asked.role)] {
        if let Some(value) = value {
            out.push_str(&format!(" --{key}={value}"));
        }
    }
    if asked.password.is_some() {
        out.push_str(" --password=…");
    }
    out
}

/// Play the command: what it exits with and what it prints.
pub fn play(run: &mut Run, asked: &Asked) -> (u8, String) {
    let app = run.app;
    let refused = |run: &mut Run, why: String| {
        run.say("input", "refused", json!({ "kind": "check", "step": "Checks what is given", "result": why }));
        (1, format!("{why}{}\n", words::UNCHANGED))
    };
    let Some(email) = asked.email.clone() else { return refused(run, words::NO_EMAIL.to_string()) };
    if !is_email(&email) {
        return refused(run, words::not_email(&email));
    }
    if let Some(role) = &asked.role {
        if !app.roles().contains(role) {
            return refused(run, words::unknown_role(app, role));
        }
    }
    if let Some(password) = &asked.password {
        if password.chars().count() < words::SHORTEST {
            return refused(run, words::SHORT.to_string());
        }
        if password.len() > words::LONGEST {
            return refused(run, words::LONG.to_string());
        }
    }
    run.say("input", "done", json!({ "kind": "check", "step": "Checks what is given", "result": "the email, and what is given with it, fit" }));
    let roles = app.uses_roles();
    let found = run.world.rows(USER).iter().find(|u| u.get("email").and_then(Value::as_str) == Some(email.as_str())).map(id_of);
    let Some(id) = found else {
        let name = asked.name.clone().unwrap_or_else(|| email.split('@').next().unwrap_or_default().to_string());
        let mut values = vec![("name".to_string(), json!(name)), ("email".to_string(), json!(email))];
        if roles {
            values.push(("role".to_string(), asked.role.as_ref().map(|r| json!(r)).unwrap_or(Value::Null)));
        }
        let id = match run.create(USER, values, "work") {
            Ok(id) => id,
            Err(failure) => return (1, format!("{}\n", failure.message)),
        };
        let kept = if asked.password.is_some() { "the password given, kept as a hash" } else { "a password made at random, shown once and kept as a hash" };
        run.say("work", "done", json!({ "kind": "write", "step": "Makes the user", "result": format!("User #{id} ({email}), with {kept}") }));
        let mut output = format!("{}\n", words::made(app, &email, &name, asked.role.as_deref()));
        if asked.password.is_none() {
            // The password is made at random: the dry run says where it would be.
            output.push_str(&format!("{}\n", words::random_password(RANDOM)));
        }
        return (0, output);
    };
    if asked.name.is_none() && asked.role.is_none() && asked.password.is_none() {
        run.say("work", "skipped", json!({ "kind": "write", "step": "Changes the user", "result": format!("User #{id} is there already, and nothing is given to change") }));
        return (0, format!("{}\n", words::nothing(app, &email)));
    }
    let mut values = Vec::new();
    if let Some(name) = &asked.name {
        values.push(("name".to_string(), json!(name)));
    }
    if let Some(role) = &asked.role {
        values.push(("role".to_string(), json!(role)));
    }
    let changes = match run.update(USER, id, values, "work") {
        Ok(changes) => changes,
        Err(failure) => return (1, format!("{}\n", failure.message)),
    };
    let quoted = |value: &Value| value.as_str().map(|text| format!("“{text}”")).unwrap_or_else(|| "none".to_string());
    let mut said: Vec<String> = changes.iter().map(|(key, change)| format!("{key} {} → {}", quoted(&change[0]), quoted(&change[1]))).collect();
    if asked.password.is_some() {
        said.push("the password given, kept as a hash".to_string());
    }
    let said = if said.is_empty() { "as it was".to_string() } else { said.join("; ") };
    run.say("work", "done", json!({ "kind": "write", "step": "Changes the user", "result": format!("User #{id} ({email}): {said}") }));
    (0, format!("{}\n", words::changed(&email, asked.name.as_deref(), asked.role.as_deref(), asked.password.is_some())))
}

/// What stands in a dry run for a password made at random. `conform` takes
/// any password of the letters and digits the apps make in its place.
pub const RANDOM: &str = "dry-run-password";

/// Whether a password said by an app is one it made at random: as many
/// letters and digits as the command makes.
pub fn made_at_random(text: &str) -> bool {
    text.len() == words::RANDOM && text.bytes().all(|b| b.is_ascii_alphanumeric())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &[&str]) -> Vec<String> {
        text.iter().map(|w| w.to_string()).collect()
    }

    #[test]
    fn what_the_command_is_given_is_read_as_artisan_reads_it() {
        let read = asked(&words(&["ada@example.com", "--name=Ada Lovelace", "--role", "admin", "--password="])).unwrap();
        assert_eq!(read, Asked { email: Some("ada@example.com".into()), name: Some("Ada Lovelace".into()), role: Some("admin".into()), password: None });
        assert_eq!(line(&read), "highlevel:user ada@example.com --name=Ada Lovelace --role=admin");
        assert!(asked(&words(&["a@b.c", "d@e.f"])).unwrap_err().contains("takes one email"));
        assert!(asked(&words(&["a@b.c", "--queue"])).unwrap_err().contains("takes no `--queue`"));
        assert!(made_at_random("onPZsRC0OaLP6mNEOYga"));
        assert!(!made_at_random(RANDOM));
    }
}
