# The same app in Go or Rust

Highlevel writes the app from the same entries in three languages: PHP on Laravel, Go on Laravel for Go, and Rust on Laravel for Rust. Each is made on its own starter kit, from the same repository of kits: php-react, go-react and rust-react. The API answers the same, the pages look the same, and [`highlevel conform`](conformance.md) holds each app to the same dry runs.

- [What you need](#what-you-need)
- [Making the app](#making-the-app): `new --lang`, `init --lang`
- [The settings in `.env`](#the-settings-in-env)
- [Running it](#running-it)
- [A second language](#a-second-language): `target add`
- [Holding it to the dry runs](#holding-it-to-the-dry-runs): `conform`
- [What is the same, and what differs](#what-is-the-same-and-what-differs)

## What you need

| | Go | Rust |
| --- | --- | --- |
| The language | Go 1.21 or later. The kit's `go.mod` asks for 1.27, which a `go` of 1.21 or later fetches by itself (with `GOTOOLCHAIN=auto`, the default). | Rust through `rustup`. `apply` writes `rust-toolchain.toml`, which pins 1.99, so `rustup` installs it on the first build; a Rust installed without `rustup` must be 1.99 or later. |
| To build it | nothing more | a C compiler, which links the app: Xcode's Command Line Tools on macOS, `build-essential` (Debian, Ubuntu) or `gcc` (Fedora) on Linux, the Visual Studio Build Tools on Windows |
| The framework | `go.laravel.com` 0.2.0, which `go mod tidy` fetches | `laravel-rust` 0.2.0, which `cargo` fetches |
| To make the app with `new` | the Laravel CLI: `curl -fsSL https://laravel.com/install.sh \| sh`, or on Windows `irm https://laravel.com/install.ps1 \| iex` in PowerShell | the same |
| The pages | Node.js, as for PHP | the same |

The console's Setup checks each of these and installs what is missing; `highlevel doctor` checks them too, and says what is missing with the command that fixes it.

The Laravel CLI is not the `laravel` that Laravel Herd, php.new and Composer's `laravel/installer` bring: theirs says `Laravel Installer 5.x` and makes PHP apps only. Both can be installed. The Laravel CLI goes in `~/.laravel/bin` (`%USERPROFILE%\.laravel\bin` on Windows), and `new` and Setup ask each `laravel` they find what it is, so they use the Laravel CLI even when the other one comes first on your PATH. In a terminal, `laravel` is whichever comes first: `which -a laravel` lists them.

## Making the app

```
highlevel new [<name>] --lang go|rust [--from <path>] [--no-pages]
```

```console
$ mkdir demo && cd demo
$ highlevel new --lang go
error: go apps are made by the Laravel CLI (`laravel new demo --go`), and the only `laravel` here, at ~/.config/herd-lite/bin/laravel, is Laravel's older installer (it says “Laravel Installer 5.31.1”), which makes PHP apps only. Install the Laravel CLI with `curl -fsSL https://laravel.com/install.sh | sh`: it goes in ~/.laravel/bin, and Highlevel finds it there even when another `laravel` comes first on your PATH. Or make the app from a copy of the go-react kit: `highlevel new --lang go --from <path>`. Nothing was made.
```

`new --lang go` makes the app with `laravel new <name> --go`, and `--lang rust` with `laravel new <name> --rust`, as each kit's README makes it, beside the folder, and moves it in. Then it does what it does for PHP (see [starting](start.md#new)): the kit's components, `npm install`, `highlevel init`, the pages, `apply`, the app key, the migrations (`go mod tidy` first for Go) and `npm run build`.

With `--from`, the kit is copied from a folder on this machine, such as a fork or a copy to work offline, and the Laravel CLI is not needed. The language is the kit's, so `--lang` can be left out:

```console
$ mkdir shop && cd shop
$ highlevel new --from ~/kits/go-react
Making the app in this folder: the starter kit is made in .highlevel-new/, then its files are moved up into the folder.

==> copy /home/you/kits/go-react
    (moved into this folder)

==> cp .env.example .env

==> npm install
…
==> highlevel init --lang go
…
==> set DATABASE_URL in .env
    DATABASE_URL=sqlite:database/database.sqlite   (was postgres://postgres@127.0.0.1/laravel, the kit's)

==> highlevel apply
Applied for shop (go): 121 files created, 0 unchanged.
…
==> go mod tidy

==> go run . key:generate
Application key set.

==> go run . migrate
…
==> npm run build
…
Made the app in /home/you/shop from the go-react kit, with its entries in /home/you/shop/highlevel and the pages on, in 26s.

To see the app:
  cd shop
  highlevel dev       # the kit's `npm run dev` (the app, a queue worker and Vite), applying each change to the entries
Then open http://127.0.0.1:8000. The console is beside it, at the address `dev` prints.
`go run . serve` runs the app alone, with no queue worker or Vite.
```

The kit's `.env` names a PostgreSQL database, and the app's default connection is SQLite, so `new` sets the line in `.env` before it applies the entries, and the migrations make the SQLite database. It sets it only where the line is missing, empty or still the kit's: a `DATABASE_URL` you set to another database is left as it is, and `new` ends with the line the default connection needs and the migration to run after. Where the default connection is a server's, PostgreSQL or MySQL, `new` writes no line: the address is yours to give, as `doctor` says.

**In an app you have.** In a folder made from the go-react or rust-react kit, `highlevel init` finds the kit and generates the app in its language. `--lang` says it outright. The entries are the same in every language, down to the app's primitives (its infrastructure services, such as the queue, mail and storage):

```console
$ highlevel init
Created highlevel/ in this folder
  highlevel/app.json         the app, its targets, connections and primitives, pinned to Highlevel 0.1
  highlevel/skills/spec.md   the entry reference, for people and agents
  highlevel/.gitignore       keeps highlevel/.cache/ out of version control

Found the go-react kit here, so the app is generated in go.
…
```

## The settings in `.env`

`new` makes `.env` from `.env.example`, gives the app its key, and sets the line for SQLite, where the line is missing or the kit's. Go and Rust read the database from `DATABASE_URL`, where PHP reads `DB_CONNECTION` and `DB_DATABASE`. `apply` and `doctor` say the exact line to set for the app's default connection:

| | SQLite (the default) | PostgreSQL | MySQL or MariaDB |
| --- | --- | --- | --- |
| Go | `DATABASE_URL=sqlite:database/database.sqlite` | `DATABASE_URL=postgres://…` | `DATABASE_URL=mysql://…` |
| Rust | `DB_CONNECTION=sqlite` and `DATABASE_URL=sqlite://database/database.sqlite?mode=rwc` | `DATABASE_URL=postgres://…` | `DATABASE_URL=mysql://…` |

Each further connection has its own line, `DB_<NAME>_URL`. A further SQLite connection in Go needs its file (`touch database/<name>.sqlite`); Rust makes the file itself.

Each app is built with the drivers of its connections' databases. Go registers them in its bootstrap, beside the kit's Postgres. Rust builds them by its features: Highlevel keeps the default ones in `Cargo.toml` to SQLite's, each connection's, and that of laravel-rust's own Postgres. On Laravel Cloud, an app on SQLite here gets Postgres (see [Go and Rust apps](deploy.md#go-and-rust-apps)).

```console
$ highlevel doctor
Highlevel 0.1.0; pinned: Highlevel 0.1 (`highlevel` in highlevel/app.json).

shop (go)
  ✓ A Laravel for Go app in this folder: the go-react kit
  ✓ Go 1.27 or later: go1.24.7 is installed, and go fetches 1.27 by itself (GOTOOLCHAIN=auto)
  ✓ Node.js: v22.23.5
  ✗ DATABASE_URL in .env, for sqlite
      Set `DATABASE_URL=sqlite:database/database.sqlite` in .env: the app's default connection is SQLite.
  ✗ go.mod lists what the generated code imports
      Run `go mod tidy`: the generated code imports a database driver go.mod does not list yet.
…
```

## Running it

| | PHP | Go | Rust |
| --- | --- | --- | --- |
| The app, a queue worker and Vite, applying each change, with the console beside them | `highlevel dev` | `highlevel dev` | `highlevel dev` |
| The same without Highlevel | `composer run dev` | `npm run dev` | `npm run dev` |
| The app alone | `php artisan serve` | `go run . serve` | `cargo run -- serve` |
| The app key | `php artisan key:generate` | `go run . key:generate` | `cargo run -- key:generate` |
| The migrations | `php artisan migrate` | `go run . migrate` | `cargo run -- migrate` |
| A command | `php artisan job:prune-drafts` | `go run . job:prune-drafts` | `cargo run -- job:prune-drafts` |
| A user, or a user's role ([users and roles](users-and-roles.md)) | `php artisan highlevel:user you@example.com --role=admin` | `go run . highlevel:user you@example.com --role=admin` | `cargo run -- highlevel:user you@example.com --role=admin` |

In Go and Rust, `highlevel dev` runs the kit's `npm run dev`, which builds the app again as its code changes, and applies each change to the entries, then migrates, as it does in PHP. The app listens where `APP_URL` in `.env` says (http://localhost:8000 in the kits), so `--host` and `--port` are for PHP apps only. Without `dev`, run `highlevel apply` after a change (or apply from the console's Review), then migrate when `apply` says the schema changed.

## A second language

```
highlevel target add|remove <lang>
```

The code of each language is written into an app of that language, so a second language lives in a folder of its own. `target add` adds the language to the app's `targets`, and says so when this folder holds an app of another language:

```console
$ highlevel target add php
Added the target php
  highlevel/app.json
Note: This folder holds the go-react kit, a go app; the php code goes into a php app of its own. Copy highlevel/ into an empty folder, leaving out its state/ folder, and put `php` first in the copy's targets, then run `highlevel new` in that folder: it makes the app from the php-react kit around the entries.
Run `highlevel plan` to see what it changes.
```

`state/` is left out because it records the code written in this folder, not in the new one. In the copy, `highlevel target add php` and `highlevel target remove go` put PHP first; `new` then makes the app from the PHP kit around the entries and applies them. The first target is the language `apply` writes when `--lang` is left out. The last target cannot be removed.

## Holding it to the dry runs

```
highlevel conform --lang go|rust
```

```console
$ highlevel conform --lang rust
Building the app's conformance host (cargo test --no-run --test highlevel); a first build takes minutes.
............................................................................
76 cases played against 127.0.0.1:42349: each fits its dry run.
```

`conform` plays the same cases against the Go or Rust app as against the PHP one, and asserts that each answer fits the dry run: every endpoint, page, table, command and scheduled task, with the records, mail, jobs and events each write sets off (its side effects). Against the example shop that is 571 cases, and PHP, Go and Rust fit every one. See [conformance](conformance.md), and [the hosts](conformance-hosts.md) for how each language's app is served for it.

`apply` says to run it the first time it changes the API of a Go or Rust app. A PHP app also gets PHPUnit tests of each endpoint, action and page; a Go or Rust app gets no such tests, so `conform` is how it is held to the dry runs.

## What is the same, and what differs

**The same in every language:**

- the entries, and every command that reads or changes them, the dry runs and `fn test` among them;
- the API: its routes, the order of its checks (401, 404, 403, 422), its bodies and messages, tokens and signing in, lists and their pages, moments, money, files and their links;
- the pages: the same React, TypeScript and Tailwind front end, the same blocks and design tokens, and the same shell (sidebar or header, navigation, light and dark). go-react and rust-react have no shell of their own, so Highlevel copies php-react's into the app once, and each of its files says at its top that it is yours from then on (see [files of yours that `apply` edits](change.md#files-of-yours-that-apply-edits));
- an error the app answers, such as a page refused (403) or a record that is not there (404): Laravel's error page to a browser, byte for byte, and Laravel's message in JSON to the API and to a caller that asks for JSON;
- what runs in the background: jobs on the queue, notifications by mail and kept for the bell, events, listeners and observers after the transaction commits, commands, and schedules on the clock of their time zone, those due together run one after another as PHP runs them.

Where a framework lacks something or does it differently, Highlevel writes a bridge into the app: a small library on the framework's own API that gives Laravel PHP's answers. Where no bridge can, the feature is narrowed in every language alike.

**What differs:**

| | PHP | Go | Rust |
| --- | --- | --- | --- |
| Where your code goes beside the generated code | classes of yours, and files that are yours once written | the generated half of a model in a file of its own in the same package (`models/order_gen.go` beside your `models/order.go`), so methods you write sit on the generated type | a second `impl` block, in a module of your own |
| Native functions | `highlevel/native/<name>.php` | `highlevel/native/<name>.go` | `highlevel/native/<name>.rs` |
| Migrations | `database/migrations/2026_01_01_00000N_highlevel_batch_N.php` | `database/migrations/highlevel_batch_N.go`, listed in `migrations.Highlevel` | `database/migrations/2026_01_01_00000N_highlevel_batch_N.rs` |
| `highlevel dev` | runs the app | not available: `npm run dev` | not available: `npm run dev` |
| Tests written into the app | PHPUnit tests of each endpoint, action and page, in `tests/Feature/Highlevel/` | none; `conform` holds the app to the dry runs | none; `conform` holds the app to the dry runs |
| Two-factor sign-in and passkeys | the kit's | left out: the framework has neither | left out: the framework has neither |
| An address no route has, to a browser | Laravel's error page (404, `Not Found`) | the kit's own error page, its `Error` component | the kit's own error page, its `Error` component |
| Signing up on the pages | the kit's `/register` | none: users are made with [`highlevel:user`](users-and-roles.md) | none: users are made with [`highlevel:user`](users-and-roles.md) |
| SQL Server | supported by Laravel | not supported: no driver | not supported: no driver |
| The rows of `jobs` and `failed_jobs` | Laravel's | the framework's own | the framework's own |
| A notification email whose button's text holds `</body>` or `</html>` | the rest of the email is written after the page's body, or in a second `<html>` before the page | the page ends at that tag, and the rest of the email is left out | as Go |
| `schedule:run` once a task has failed | exits with 0 | exits with 1 | exits with 1 |
| `highlevel:user` given an option it does not take, such as `--x` | `The "--x" option does not exist.`, exit code 1 | ``unexpected argument `--x` ``, exit code 2 | as PHP |

The rows of the queue's tables differ, so a queue is not shared between apps of two languages; the suite holds a job's name, arguments, attempts and effects instead.

The last two are the frameworks' own, and the app's code cannot change them. Each port's `schedule:run` sets its exit status itself: Go refuses an app's command named as one of its own, and Rust's could be replaced only by a scheduler of the app's own, as the port's run of the tasks is private to it. Go's framework reads a command's options before the command runs, and refuses one it does not declare with exit code 2; Rust's `highlevel:user` takes such words itself and refuses them as artisan does. The suite holds neither: in the shop no task fails, and a case of an option the command does not take would fail against Go.

The email is the kit's `Letter`, which reads the page as PHP's DOM reads it up to such a tag. A letter in a link's label that is newer than the Unicode PHP knows is folded to lowercase in Go and Rust, where PHP leaves it as it is. The shop's emails have neither.
