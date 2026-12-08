# Users and roles: signing in, and becoming admin

A policy lets users in by their role: `role:admin` lets in the users whose `role` is `admin` (see [policy](spec.md#policy)). This page says where users come from, how a user is given a role, and how you become the first admin of your own app.

- [Users, and their roles](#users-and-their-roles)
- [Signing up: what each kit offers](#signing-up-what-each-kit-offers)
- [`highlevel:user`](#highleveluser): make a user, or give one a role, from the command line.
- [Becoming admin](#becoming-admin)
- [Trying it without the app](#trying-it-without-the-app)

## Users, and their roles

The users are the kit's own: the `users` table, with a name, an email, a password kept as a bcrypt hash, and the moment the email was verified. Once a policy names a role, `apply` adds a `role` column to the table, which holds one role or nothing, and a `role` field to the User model in Go and Rust ([files of yours that `apply` edits](change.md#files-of-yours-that-apply-edits)).

The roles there are, are the ones the policies name: there is no list of them anywhere else. A user with a role the policies do not name is let in by none of them. A user with no role is let in only where a rule says `authenticated` or `public`, or by `owner:<field>`.

Nobody gives themselves a role. No page and no endpoint sets one: a user who signs up has none. A role is given from the command line, by [`highlevel:user`](#highleveluser), by whoever runs the app.

## Signing up: what each kit offers

| | PHP (php-react) | Go (go-react) | Rust (rust-react) |
| --- | --- | --- | --- |
| A sign-in page, `/login` | the kit's | Highlevel's, with the pages | Highlevel's, with the pages |
| A sign-up page, `/register` | the kit's | none | none |
| Signing in to the API (`"auth": "token"`) | `POST /api/v1/auth/login` | the same | the same |
| Signing up through the API | `POST /api/v1/auth/register`, with `"register": true` | the same | the same |

So in Go and Rust the first user, at least, is made with `highlevel:user`: the pages have no sign-up. The API's endpoints are in [Signing in](spec.md#signing-in).

## `highlevel:user`

```
php artisan highlevel:user <email> [--name=<name>] [--role=<role>] [--password=<password>]
go run . highlevel:user <email> [--name=<name>] [--role=<role>] [--password=<password>]
cargo run -- highlevel:user <email> [--name=<name>] [--role=<role>] [--password=<password>]
```

Every app Highlevel writes has this command, registered as each language registers its commands: in `app/Highlevel/UserCommand.php` (by `HighlevelServiceProvider`), `commands/highlevel_user_gen.go` and `src/highlevel/users.rs`. It is run in the app's folder.

```console
$ php artisan highlevel:user margaret@example.com --name="Margaret Hamilton" --role=admin
Made the user margaret@example.com, with the name Margaret Hamilton and the role admin.
Its password, made at random: onPZsRC0OaLP6mNEOYga
It is shown this once. Run the command again with --password to set another.
$ php artisan highlevel:user margaret@example.com --role=staff
The user margaret@example.com now has the role staff.
$ php artisan highlevel:user margaret@example.com --role=owner
`owner` is not a role of the app: its policies name admin and staff. Nothing was changed.
```

**A new user.** Where no user has the email, it makes one. The name is `--name`, or the part of the email before the `@`. The role is `--role`, or none. The password is `--password`, or one of 20 letters and digits made at random, which it prints once and keeps only as a hash. The email counts as verified, so the pages that ask for a verified email open to the user.

**A user who is there.** Where a user has the email, it changes only what is given: `--name`, `--role`, `--password`, or any of them together. Given none, it says so and changes nothing.

**What it refuses.** It exits with 1, says why, and changes nothing, when it is given no email, something that is not an email address, a role the policies do not name (it lists those they do; where they name none, any role), or a password shorter than 8 characters or longer than 72 bytes, as much as bcrypt reads. Otherwise it exits with 0.

**The password.** It is hashed as the app's sign-in checks it: with Laravel's `Hash::make` in PHP, the framework's `hash.Make` in Go, and the `PasswordHash` column of the User model in Rust, each a bcrypt hash that the others read. A user made in one language signs in to the app of another on the same database.

The three say the same words and exit with the same codes. [`highlevel conform`](conformance.md#commands-and-the-scheduler) holds each app to it: an admin made with a password, who then signs in to the API; a sample user given another role; a user made with a password at random; and a role the policies do not name, refused. An option the command does not take, or a second email, is refused as artisan refuses it (`The "--x" option does not exist.`), with exit code 1, in PHP and Rust. Go's framework refuses it before the command runs, in its own words (``unexpected argument `--x` ``), with exit code 2.

## Becoming admin

**With `new`.** Where the entries' policies name roles when [`highlevel new`](start.md#new) runs, as when it makes the app around entries from the console's wizard or `new --bare`, it makes the first admin last, and ends with how to sign in:

```console
$ highlevel new shop --admin you@example.com
…
==> php artisan highlevel:user you@example.com --role=admin
Made the user you@example.com, with the name you and the role admin.
…
To sign in as the first admin:
  at        http://127.0.0.1:8000/login
  email     you@example.com
  password  fNMhb2oLFiA1GvkDHPAk   (shown this once: `php artisan highlevel:user you@example.com --password=<another>` sets another)
```

The first admin is given the role `admin`, or, where the policies name no role of that name, the one they let do the most. Without `--admin`, `new` asks for the email at a terminal before its first step; elsewhere, or when the question is left blank, it ends with the command to run instead. Where the migrations were put off, because `.env` does not name the app's database yet, so is the admin, and `new` ends with the command to run once the tables are made. `new` writes the user's row to the app's database, and edits no file of yours.

**In an app you have.** Make the admin, and sign in with the password it prints:

```console
$ go run . highlevel:user you@example.com --role=admin
Made the user you@example.com, with the name you and the role admin.
Its password, made at random: sXgVGjqRuB4Wmaq7o886
It is shown this once. Run the command again with --password to set another.
```

Or, in PHP, sign up on the kit's `/register` page, then give yourself the role:

```console
$ php artisan highlevel:user you@example.com --role=admin
The user you@example.com now has the role admin.
```

## Trying it without the app

[`highlevel try`](run.md#try) plays the command as a dry run, on the sample users (one for each role the policies name, and one with none). The options go after `--`:

```console
$ highlevel try command highlevel:user ada@example.com -- --role=staff
command highlevel:user   as nobody signed in
  with {"email":"ada@example.com","--role":"staff"}

  ✓ highlevel:user ada@example.com --role=staff is run
  ✓ Checks what is given
      the email, and what is given with it, fit
  ✓ Changes the user
      User #1 (ada@example.com): role “admin” → “staff”

Exits with 0, saying
  The user ada@example.com now has the role staff.

In the app this would have
  updated User #1

A dry run: nothing was written, sent or queued.
```

A password made at random is `dry-run-password` in a dry run.
