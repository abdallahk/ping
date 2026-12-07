//! `highlevel:user`, the console command every generated app has, in each
//! language: it makes a user, or changes the name, role or password of the
//! user with an email, from the command line. It is how an app's first admin
//! is made, where the pages have no sign-up, and how any user is given a role.
//!
//! PHP's is the reference: Go's and Rust's say the same words and exit with
//! the same codes, and the dry run (`highlevel try command highlevel:user …`)
//! says them too, so that `highlevel conform` can hold each app to it. The
//! words are here, once, for the dry run, and written out in each language.

use crate::app::AppManifest;
use crate::gen::GenFile;

/// What the command is run by: `php artisan highlevel:user`.
pub const NAME: &str = "highlevel:user";

/// What the list of commands says of it.
pub const ABOUT: &str = "Make a user, or change one's name, role or password";

/// The fewest characters a password has, as the kits' sign-up asks.
pub const SHORTEST: usize = 8;

/// The most bytes of a password bcrypt reads.
pub const LONGEST: usize = 72;

/// The letters and digits of a password made at random.
pub const RANDOM: usize = 20;

/// What ends each refusal.
pub const UNCHANGED: &str = " Nothing was changed.";

/// The help of each of its arguments.
pub const EMAIL_HELP: &str = "The user's email: the user with it is changed, or else made";
pub const NAME_HELP: &str = "The user's name (a new user: the part of the email before the @)";
pub const PASSWORD_HELP: &str = "The password to sign in with (a new user: one made at random, shown once)";

/// The help of `--role`: the roles it takes.
pub fn role_help(app: &AppManifest) -> String {
    let roles = app.roles();
    if roles.is_empty() {
        "The user's role (the app's policies name none)".to_string()
    } else {
        format!("The user's role: {}", joined(&roles, "or"))
    }
}

/// A list as a sentence says it: `admin`, `admin and staff`, `admin, owner and staff`.
pub fn joined(items: &[String], and: &str) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} {and} {last}", rest.join(", ")),
    }
}

/// When no email is given.
pub const NO_EMAIL: &str = "Give the user's email: `highlevel:user <email>`.";

/// When what is given is not an email address.
pub fn not_email(email: &str) -> String {
    format!("`{email}` is not an email address.")
}

/// When a role is given that the policies do not name; or any role, where they name none.
pub fn unknown_role(app: &AppManifest, role: &str) -> String {
    let roles = app.roles();
    if roles.is_empty() {
        NO_ROLES.to_string()
    } else {
        format!("`{role}` is not a role of the app: its policies name {}.", joined(&roles, "and"))
    }
}

/// Where the policies name no role.
pub const NO_ROLES: &str = "The app's policies name no roles, so a user has none: leave out --role.";

/// A password too short, or longer than bcrypt reads.
pub const SHORT: &str = "A password has 8 characters at least.";
pub const LONG: &str = "A password has 72 bytes at most, as much as bcrypt reads.";

/// What a new user is made with: `Made the user ada@example.com, with the name Ada and the role admin.`
pub fn made(app: &AppManifest, email: &str, name: &str, role: Option<&str>) -> String {
    let role = match role {
        _ if !app.uses_roles() => String::new(),
        Some(role) => format!(" and the role {role}"),
        None => " and no role".to_string(),
    };
    format!("Made the user {email}, with the name {name}{role}.")
}

/// The lines that give a password made at random, once.
pub fn random_password(password: &str) -> String {
    format!("{RANDOM_SAID}{password}\n{SHOWN_ONCE}")
}

/// What comes before a password made at random.
pub const RANDOM_SAID: &str = "Its password, made at random: ";

pub const SHOWN_ONCE: &str = "It is shown this once. Run the command again with --password to set another.";

/// What an existing user now has: `The user ada@example.com now has the role admin.`
pub fn changed(email: &str, name: Option<&str>, role: Option<&str>, password: bool) -> String {
    let mut parts = Vec::new();
    if let Some(name) = name {
        parts.push(format!("the name {name}"));
    }
    if let Some(role) = role {
        parts.push(format!("the role {role}"));
    }
    if password {
        parts.push("the password given".to_string());
    }
    format!("The user {email} now has {}.", joined(&parts, "and"))
}

/// An existing user, and nothing given to change.
pub fn nothing(app: &AppManifest, email: &str) -> String {
    let options = if app.uses_roles() { "--name, --role or --password" } else { "--name or --password" };
    format!("The user {email} is there already. Give {options} to change it.")
}

// ------------------------------------------------------------ PHP

/// The command in PHP: an artisan command of Highlevel's, registered by its
/// service provider. The password is hashed as the kit's sign-in checks it.
pub fn php(app: &AppManifest) -> GenFile {
    let roles = app.roles();
    let user = super::php::model_class(app, "User");
    let q = super::php::q;
    let list: Vec<String> = roles.iter().map(|r| q(r)).collect();
    let role_check = if app.uses_roles() {
        format!(
            "        if ($role !== null && ! in_array($role, self::ROLES, true)) {{\n            return $this->refuse('`'.$role.'` is not a role of the app: its policies name {}.');\n        }}\n",
            joined(&roles, "and").replace('\'', "\\'")
        )
    } else {
        format!("        if ($role !== null) {{\n            return $this->refuse({});\n        }}\n", q(NO_ROLES))
    };
    let roles_const = if app.uses_roles() { format!("    /** The roles the app's policies name. */\n    private const ROLES = [{}];\n\n", list.join(", ")) } else { String::new() };
    let (role_fill, role_made, role_change, options) = if app.uses_roles() {
        (
            ", 'role' => $role",
            ".($role === null ? ' and no role' : ' and the role '.$role)",
            "        if ($role !== null) {\n            $values['role'] = $role;\n            $now[] = 'the role '.$role;\n        }\n",
            "--name, --role or --password",
        )
    } else {
        ("", "", "", "--name or --password")
    };
    let content = format!(
        r#"<?php

// Generated by Highlevel. Do not edit this file.
// Change the entries in highlevel/ and run `highlevel apply`.

namespace App\Highlevel;

use {user};
use Illuminate\Console\Command;
use Illuminate\Support\Facades\Hash;
use Illuminate\Support\Str;

/**
 * `php artisan highlevel:user <email>`: makes a user, or changes the name,
 * role or password of the user with that email. It is how the first admin
 * is made where the pages have no sign-up, and how a user is given a role.
 * A new user given no password is given one made at random, shown once.
 */
final class UserCommand extends Command
{{
    protected $signature = 'highlevel:user
        {{email? : {email_help}}}
        {{--name= : {name_help}}}
        {{--role= : {role_help}}}
        {{--password= : {password_help}}}';

    protected $description = {about};

{roles_const}    public function handle(): int
    {{
        $email = $this->given($this->argument('email'));
        $name = $this->given($this->option('name'));
        $role = $this->given($this->option('role'));
        $password = $this->given($this->option('password'));
        if ($email === null) {{
            return $this->refuse({no_email});
        }}
        if (! Email::fits($email)) {{
            return $this->refuse('`'.$email.'` is not an email address.');
        }}
{role_check}        if ($password !== null && mb_strlen($password) < {shortest}) {{
            return $this->refuse({short});
        }}
        if ($password !== null && strlen($password) > {longest}) {{
            return $this->refuse({long});
        }}

        $user = User::where('email', $email)->first();
        if ($user === null) {{
            $made = $password === null;
            $password ??= Str::random({random});
            $name ??= Str::before($email, '@');
            $user = new User;
            $user->forceFill(['name' => $name, 'email' => $email, 'password' => Hash::make($password){role_fill}, 'email_verified_at' => now()])->save();
            $this->line('Made the user '.$email.', with the name '.$name{role_made}.'.');
            if ($made) {{
                $this->line('Its password, made at random: '.$password);
                $this->line({shown_once});
            }}

            return self::SUCCESS;
        }}

        $values = [];
        $now = [];
        if ($name !== null) {{
            $values['name'] = $name;
            $now[] = 'the name '.$name;
        }}
{role_change}        if ($password !== null) {{
            $values['password'] = Hash::make($password);
            $now[] = 'the password given';
        }}
        if ($values === []) {{
            $this->line('The user '.$email.' is there already. Give {options} to change it.');

            return self::SUCCESS;
        }}
        $user->forceFill($values)->save();
        $last = array_pop($now);
        $this->line('The user '.$email.' now has '.($now === [] ? $last : implode(', ', $now).' and '.$last).'.');

        return self::SUCCESS;
    }}

    /** What was given, or null for nothing. */
    private function given(mixed $value): ?string
    {{
        return is_string($value) && $value !== '' ? $value : null;
    }}

    /** Says why nothing was done, and fails. */
    private function refuse(string $why): int
    {{
        $this->line($why.{unchanged});

        return self::FAILURE;
    }}
}}
"#,
        email_help = EMAIL_HELP.replace('\'', "\\'"),
        name_help = NAME_HELP.replace('\'', "\\'"),
        role_help = role_help(app).replace('\'', "\\'"),
        password_help = PASSWORD_HELP.replace('\'', "\\'"),
        about = q(ABOUT),
        no_email = q(NO_EMAIL),
        shortest = SHORTEST,
        longest = LONGEST,
        random = RANDOM,
        short = q(SHORT),
        long = q(LONG),
        shown_once = q(SHOWN_ONCE),
        unchanged = q(UNCHANGED),
    );
    GenFile::new("app/Highlevel/UserCommand.php", content)
}

// ------------------------------------------------------------ Go

/// The command in Go: a command of the kit's `commands` package, which the
/// generated bootstrap adds to the kit's. The password is hashed with the
/// framework's `hash.Make`, which the kit's sign-in checks it with.
pub fn go(app: &AppManifest) -> GenFile {
    let quote = super::go::quote;
    let roles = app.roles();
    let list: Vec<String> = roles.iter().map(|r| quote(r)).collect();
    let (roles_var, role_check, role_change, role_made, options, imports) = if app.uses_roles() {
        (
            format!("// highlevelRoles are the roles the app's policies name.\nvar highlevelRoles = []string{{{}}}\n\n", list.join(", ")),
            format!(
                "\tcase c.role != \"\" && !slices.Contains(highlevelRoles, c.role):\n\t\treturn refuse(\"`\" + c.role + {})\n",
                quote(&format!("` is not a role of the app: its policies name {}.", joined(&roles, "and")))
            ),
            "\tif c.role != \"\" {\n\t\tvalues[\"role\"] = c.role\n\t\tnow = append(now, \"the role \"+c.role)\n\t}\n",
            "\trole := \" and no role\"\n\tif c.role != \"\" {\n\t\tuser.Role = &c.role\n\t\trole = \" and the role \" + c.role\n\t}\n",
            "--name, --role or --password",
            "\t\"context\"\n\t\"flag\"\n\t\"slices\"\n\t\"strings\"\n\t\"unicode/utf8\"\n",
        )
    } else {
        (
            String::new(),
            format!("\tcase c.role != \"\":\n\t\treturn refuse({})\n", quote(NO_ROLES)),
            "",
            "\trole := \"\"\n",
            "--name or --password",
            "\t\"context\"\n\t\"flag\"\n\t\"strings\"\n\t\"unicode/utf8\"\n",
        )
    };
    let header = super::go::HEADER;
    let content = format!(
        r#"{header}package commands

import (
{imports}
	laravel "go.laravel.com"
	"go.laravel.com/console"
	"go.laravel.com/date"
	"go.laravel.com/db"
	"go.laravel.com/hash"
	"go.laravel.com/model"
	"go.laravel.com/str"

	"app/internal/highlevel"
	"app/models"
)

{roles_var}// HighlevelUser is `go run . highlevel:user <email>`: it makes a user, or
// changes the name, role or password of the user with that email. It is how
// the first admin is made, where the pages have no sign-up, and how a user
// is given a role. A new user given no password is given one made at
// random, shown once.
type HighlevelUser struct {{
	name, role, password string
}}

// Name is what is typed to run it.
func (*HighlevelUser) Name() string {{ return "highlevel:user" }}

// Description is what the list of commands says of it.
func (*HighlevelUser) Description() string {{
	return {about}
}}

// Arguments are what it is given in order: the user's email.
func (*HighlevelUser) Arguments() []laravel.Argument {{
	return []laravel.Argument{{{{Name: "email", Description: {email_help}}}}}
}}

// Flags are what it may be asked.
func (c *HighlevelUser) Flags(flags *flag.FlagSet) {{
	flags.StringVar(&c.name, "name", "", {name_help})
	flags.StringVar(&c.role, "role", "", {role_help})
	flags.StringVar(&c.password, "password", "", {password_help})
}}

// Run makes the user, or changes the one with the email.
func (c *HighlevelUser) Run(ctx context.Context, out *console.Console) error {{
	refuse := func(why string) error {{
		out.Line(why + {unchanged})
		return console.Exit(1)
	}}
	email := ""
	if len(out.Args) > 0 {{
		email = out.Args[0]
	}}
	switch {{
	case email == "":
		return refuse({no_email})
	case !highlevel.IsEmail(email):
		return refuse("`" + email + "` is not an email address.")
{role_check}	case c.password != "" && utf8.RuneCountInString(c.password) < {shortest}:
		return refuse({short})
	case c.password != "" && len(c.password) > {longest}:
		return refuse({long})
	}}
	user, err := model.Query[models.User]().WhereEq("email", email).First(ctx)
	if db.IsNotFound(err) {{
		return c.make(ctx, out, email)
	}}
	if err != nil {{
		return err
	}}
	values := db.Values{{}}
	var now []string
	if c.name != "" {{
		values["name"] = c.name
		now = append(now, "the name "+c.name)
	}}
{role_change}	if c.password != "" {{
		hashed, err := hash.Make(ctx, c.password)
		if err != nil {{
			return err
		}}
		values["password"] = hashed
		now = append(now, "the password given")
	}}
	if len(values) == 0 {{
		out.Line("The user " + email + " is there already. Give {options} to change it.")
		return nil
	}}
	if err := model.Update(ctx, &user, values); err != nil {{
		return err
	}}
	said := now[len(now)-1]
	if len(now) > 1 {{
		said = strings.Join(now[:len(now)-1], ", ") + " and " + said
	}}
	out.Line("The user " + email + " now has " + said + ".")
	return nil
}}

// make makes a new user, with a password made at random where none is given.
func (c *HighlevelUser) make(ctx context.Context, out *console.Console, email string) error {{
	password, made := c.password, c.password == ""
	if made {{
		password = str.Random({random})
	}}
	name := c.name
	if name == "" {{
		name, _, _ = strings.Cut(email, "@")
	}}
	hashed, err := hash.Make(ctx, password)
	if err != nil {{
		return err
	}}
	verified := date.Now(ctx)
	user := models.User{{Name: name, Email: email, Password: hashed, EmailVerifiedAt: &verified}}
{role_made}	if err := model.Create(ctx, &user); err != nil {{
		return err
	}}
	out.Line("Made the user " + email + ", with the name " + name + role + ".")
	if made {{
		out.Line({random_said} + password)
		out.Line({shown_once})
	}}
	return nil
}}
"#,
        about = quote(ABOUT),
        email_help = quote(EMAIL_HELP),
        name_help = quote(NAME_HELP),
        role_help = quote(&role_help(app)),
        password_help = quote(PASSWORD_HELP),
        unchanged = quote(UNCHANGED),
        no_email = quote(NO_EMAIL),
        shortest = SHORTEST,
        longest = LONGEST,
        random = RANDOM,
        short = quote(SHORT),
        long = quote(LONG),
        random_said = quote(RANDOM_SAID),
        shown_once = quote(SHOWN_ONCE),
    );
    GenFile::new("commands/highlevel_user_gen.go", content)
}
