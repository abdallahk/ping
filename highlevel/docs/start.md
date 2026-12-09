# Starting an app: `setup`, `new`, `init`, `doctor`, `target`

These commands install what a kind of app needs, start the entries, make the app the code is generated into, add Highlevel to an app, and say what the app still needs. For a walk through all of it, see the [tutorial](tutorial.md). For Go and Rust, see [the same app in Go or Rust](go-and-rust.md).

- [Two ways to start](#two-ways-to-start): the entries first, or the app first.
- [`highlevel setup`](#setup): what this computer needs to make apps, installed after a yes to each.
- [`highlevel new`](#new): a new app from its language's starter kit.
- [`highlevel init`](#init): the `highlevel/` entries, in an empty folder or an app you have.
- [`highlevel doctor`](#doctor): what the app still needs around its generated code.
- [`highlevel target`](#target): the languages the app is generated in.

## Two ways to start

The quickest start is the browser's: `highlevel dev` in a folder for your projects (in your home folder, it keeps them in `~/Highlevel`). It asks your stack, installs what it needs, and makes each project in a folder of its own (see [a work directory](console.md#a-work-directory)). In a project, `highlevel dev` runs the app with the console beside it. The same steps are commands, as below.

**The entries first.** In an empty folder, describe the app before making it. `highlevel console` opens as a wizard that asks the language first (PHP, Go or Rust), then the services, the API, the models, their policies and the pages. From the terminal, `highlevel init` asks the app's name, its language, its database and whether it has pages, then writes the entries, and `highlevel add …` changes them; given as flags (`--lang go`), they are not asked. Nothing else is installed yet: no PHP, Go or Rust, no packages. Dry runs (`highlevel try`) play the app's requests, jobs and actions in memory before any code exists.

```console
$ mkdir shop && cd shop
$ highlevel init --lang go
$ highlevel add model Order total:money 'status:enum(draft,paid)=draft'
$ highlevel add policy Order list,show,create,update=authenticated delete=role:admin
$ highlevel add resource Order
$ highlevel try POST /api/v1/orders --data '{"total": "12.50"}'
201 POST /api/v1/orders   as Ada Lovelace (admin)
  with {"total":"12.50"}

  ✓ Signed in
      Ada Lovelace (admin) is signed in
  ✓ Allowed
      as a signed-in user
  ✓ Checks what is sent
      total fit
  ✓ Stores the new order
      Order #4 is stored
  ✓ Answers
      201 Order #4
…
A dry run: nothing was written, sent or queued.
```

When you want to run the app, `highlevel new`, in the same folder, makes it from the language's starter kit around the entries (see [around entries you already have](#new)). In the console, **Make the app** runs the same command, with its output shown as it comes (see [the console](console.md#the-wizard)):

```console
$ highlevel new
Making the app around the entries in this folder: the starter kit is made in .highlevel-new/, then its files are moved up into the folder.
==> laravel new shop --go
…
```

**The app first.** In an empty folder, `highlevel new` makes the app at once from the starter kit, ready to run, with its entries and its pages: `--lang go` or `--lang rust` for Go or Rust, PHP otherwise. `highlevel new <name>` makes it in a new folder of that name instead. This needs the language's tools from the start. In an app you already made from a starter kit, `highlevel init` adds the entries to it.

## `setup`

```
highlevel setup [--stack php|go|rust] [--agent claude|opencode|grok|none] [-y|--yes]
```

Checks what a kind of app needs on this computer, and installs what is missing, asking before each. It is the console's Setup from the terminal: the same checks, and the same installers. The [install script](../README.md#install) runs it once Highlevel is in place, and it can be run again at any time.

At a terminal it asks which kind of app you will make first, shows each tool that kind needs as here (`✓`) or missing (`✗`), and for each missing one shows the command that would install it and asks `Install it? [Y/n]`. A yes runs the tool's own installer, with each line it prints shown as it comes, then looks for the tool again. A no leaves it, with where to get it by hand. Then it asks which coding agent to install, if any.

```console
$ highlevel setup
Highlevel 0.3.0: what this computer needs to make apps.

Each tool is installed by its own installer, into your home folder, and only after a yes. Enter takes the answer in brackets.

Which kind of app will you make first?
  1  PHP    Laravel: PHP, Composer, Node.js and pnpm
  2  Go     Laravel for Go: the Laravel CLI, Go and Node.js
  3  Rust   Laravel for Rust: the Laravel CLI, Rust, a C compiler and Node.js
  4  Later  nothing now: `highlevel setup` asks again
Choose 1, 2, 3 or 4 [1]: 2

For Go apps
  ✗ Laravel CLI: not found on this computer.
  ✓ Go 1.27.0
  ✓ Node.js 22.1.0

Laravel CLI
  The Laravel CLI's own installer, into ~/.laravel/bin.
  $ curl -fsSL https://laravel.com/install.sh | sh
Install Laravel CLI? [Y/n]: y
  | ==> Installing the Laravel CLI
  | Installed.
  ✓ Laravel CLI 1.0.0

An agent builds the app with you in the console. It is optional.
Which agent?
  1  Claude Code   signed in with your Claude account (recommended)
  2  OpenCode      with the model provider you choose
  3  Grok Build    signed in with your Grok account or an xAI API key
  4  None for now  the console works without one, and Setup adds one later
Choose 1, 2, 3 or 4 [1]: 4

✓ This computer is ready to make Go apps.
Next: `highlevel dev` opens the console in your browser, to make your first project.
```

| Kind of app | What it needs |
| --- | --- |
| PHP | PHP 8.3 or later and Composer (installed together), Node.js, pnpm |
| Go | the Laravel CLI, Go, Node.js |
| Rust | the Laravel CLI, Rust through rustup, a C compiler, Node.js |

Each tool is installed by its own installer, into your home folder: nothing needs an administrator but a C compiler on Linux, which comes from the system's packages and is named with the command to run. Tools that one installer brings together, as PHP and Composer are, are one question.

- `--stack` names the kind of app, and `--agent` the agent, so that neither is asked.
- `--yes` takes every `y/n` as yes, and asks nothing: the kind of app is PHP unless `--stack` names another, and no agent is installed unless `--agent` names one. It exits with 1 when something the stack needs is still missing, so a script knows.
- Away from a terminal, without `--yes`, it installs nothing: alone, it shows how each kind of app stands on this computer; with `--stack`, that kind's tools and the command that would install each missing one.
- `--json` prints every tool with its version, or with why the one found will not do.

Nothing is installed without a yes, or `--yes`. Ctrl-C stops the questions, and what was installed stays.

## `new`

```
highlevel new [<name>] [--lang php|go|rust] [--from <path>] [--no-pages] [--bare] [--admin <email>] [--yes]
```

```console
$ mkdir shop && cd shop
$ highlevel new
Making the app in this folder: the starter kit is made in .highlevel-new/, then its files are moved up into the folder.

==> composer create-project --no-interaction --stability=dev laravel/react-starter-kit shop
…
```

Makes an app from its language's starter kit and ends with it ready to run: the kit, its packages, a `highlevel/` folder, the pages, the generated code, the app key, the database and the built pages. Each step prints its command, then that command's output as it runs.

**At a terminal**, in a folder with nothing in it yet and with none of `--lang`, `--from`, `--no-pages` and `--bare`, `new` first asks the app's language and whether it has pages, each with its answer in brackets for Enter to take, and says the command that does the same without asking:

```console
$ highlevel new
Making a new app in this folder. A few questions first: Enter takes the answer in brackets, and `--yes` takes them all.

The app's language:
  1  PHP   Laravel
  2  Go    Laravel for Go
  3  Rust  Laravel for Rust
Choose 1, 2 or 3 [1]: 2
Pages for the models, on the starter kit, beside the API? [Y/n]:

The same, without asking: highlevel new --lang go
```

Around entries, which say what the app is, nothing is asked. Nor is it with `--yes` or `--json`, or where the input or the output is not a terminal, as in a script or an agent's command: there the flags and their defaults decide.

Without a name, or with `.`, it makes the app in the folder it is run in, under that folder's name. The folder is empty, but for a `.git` folder, which is kept, or it holds only Highlevel's entries (see [around entries you already have](#around-entries-you-already-have)). With a name, it makes the app in a new folder of that name, or in a folder of that name that is empty or holds only entries.

**In a folder that is there already.** A kit's installer makes a folder of its own, so `new` has it make the kit in `.highlevel-new/`, inside the folder, then moves what it made up into the folder and removes `.highlevel-new/`. Nothing is written outside the folder, and the folder itself is never removed. If the kit cannot be made, or a file is both in the kit and in the folder, the folder is left as it was.

The app is made as each kit's README makes it:

| Language | The app |
| --- | --- |
| `php` (default) | `composer create-project --no-interaction --stability=dev laravel/react-starter-kit <name>`, which is what `laravel new --react` runs |
| `go` | `laravel new <name> --go` |
| `rust` | `laravel new <name> --rust` |

`<name>` is the app's folder's name.

Then the UI SDK's files go over it, with `npx --yes shadcn add shadcn/laravel-starter-kits/<kit> --yes --overwrite`. Then `new` runs, in order:

1. `npm install`;
2. `highlevel init`, then `highlevel add api v1` and `highlevel add ui`;
3. what the entries ask of the app around the code, each only where it is not done yet:
   - PHP: Laravel Sanctum, with `php artisan install:api --without-migration-prompt --no-interaction`, as the API uses token auth; then the `HasApiTokens` trait on `app/Models/User.php`, with its import, where the file is as the kit has it;
   - Go and Rust: the database line in `.env`, where the app's default connection is SQLite and the line is missing or still the kit's: `DATABASE_URL=sqlite:database/database.sqlite` for Go, `DB_CONNECTION=sqlite` and `DATABASE_URL=sqlite://database/database.sqlite?mode=rwc` for Rust;
4. `highlevel apply`;
5. the app key and the migrations, in the app's language (`go mod tidy` first for Go);
6. `npm run build`;
7. where the entries' policies name roles, the app's first admin, with `highlevel:user`.

Each step in 3 prints what it changed, or why it changed nothing:

```console
==> php artisan install:api --without-migration-prompt --no-interaction
…
==> add HasApiTokens to app/Models/User.php
    use Laravel\Sanctum\HasApiTokens;
    use HasApiTokens, HasFactory, Notifiable, PasskeyAuthenticatable, TwoFactorAuthenticatable;
```

`doctor` then finds them done. The `apply` in step 4 does not ask for them in its "Next:" lines, nor for the commands `new` runs after it, such as `go mod tidy` and `npm run build`.

Go and Rust need the Laravel CLI (`curl -fsSL https://laravel.com/install.sh | sh`), which is not the older `laravel` of Herd, php.new or Composer: `new` finds it in `~/.laravel/bin` even when the older one comes first on your PATH (see [Go and Rust](go-and-rust.md#what-you-need)). PHP needs pnpm (`npm install -g pnpm`): the starter kit has pnpm's files, so its `shadcn add` installs packages with pnpm. `new` says so before it makes anything, and so it does for any other program a step needs.

| Option | Meaning |
| --- | --- |
| `--lang <php\|go\|rust>` | The app's language. Default: php, or the language of the kit given with `--from`. |
| `--from <path>` | Make the app from a copy of a starter kit on this machine, such as a fork or a copy to work offline, instead of downloading one. |
| `--no-pages` | Leave the pages off: the API alone. |
| `--bare` | Create only the folder and its `highlevel/`, and make no app around them: in this folder, the same as `highlevel init`. |
| `--admin <email>` | The email of the app's first admin, made last (where the policies name no role, a user with none, to sign in as). Left out, it is asked for at a terminal where the policies name roles. |
| `--yes`, `-y` | Ask nothing: the language is PHP, and the app has its pages, unless the flags say otherwise. |

**From a copy of the kit.** With `--from`, the kit is copied instead of downloaded, without its `node_modules`, `vendor`, `target`, `.git` and `.env`. It is then made as `create-project` would make it: `composer install` and the kit's scripts for PHP, and `.env` from `.env.example` for Go and Rust. A kit of another language than `--lang` is refused before anything is made:

```console
$ highlevel new --lang go --from ~/kits/php-react
error: /home/you/kits/php-react holds the php-react kit, a php app, not a go one. Leave out --lang, or give a copy of the go-react kit.
```

### Around entries you already have

Run in a folder that holds only a `highlevel/` folder, as `highlevel init`, `new --bare` and the console's wizard leave it, `new` makes the app around those entries. It skips `init`, and applies them. The language is the first of the entries' `targets`. A `--lang`, or a kit given with `--from`, in another language than the entries' is refused with the commands that change their target:

```console
$ highlevel new --from ~/kits/go-react
error: /home/you/kits/go-react holds the go-react kit, a go app, but the entries in this folder are generated in php first (`targets` in highlevel/app.json). To make a go app around them, make go their target first, with `highlevel target add go` and `highlevel target remove php` in /home/you/api2; or give a copy of the php-react kit. Nothing was made.
```

The folder may also hold the code a first `apply --no-app` wrote there, with no app to run it. `new` knows each file it wrote from `highlevel/state/files.json`, or from the header that says a file is generated, and sets those aside while the kit moves in. Once the kit is in, it lets them go, with `highlevel/state/`, which describes them, and the `apply` that follows writes the code again, into the app. A file it did not write, or one changed since it wrote it, stays where it is, and `new` refuses, naming it:

```console
$ highlevel new
error: this folder holds Highlevel's entries and, beside them, files Highlevel did not write or that were changed since it wrote them:
  models/order.go   (changed since Highlevel wrote it)
  notes.txt   (not written by Highlevel)
`new` makes the app around the entries only where nothing else would be lost. Move these out of this folder, or delete them, and run `highlevel new` again. Nothing was made.
```

**The first admin.** Where the entries' policies name roles, as entries from the console's wizard may, `new` makes the first admin last, with the app's own [`highlevel:user`](users-and-roles.md#highleveluser), and ends with where to sign in, the email and the password made at random, shown this once. The email is `--admin`'s, the console's beside Make the app, or asked for at a terminal before the first step; without one, `new` ends with the command that makes the admin. In Go and Rust, whose pages have no sign-up, an app with no roles ends with the command that makes a user to sign in as. [Users and roles](users-and-roles.md) says how users sign in and are given a role in each language.

**When a step fails.** The folder stays as far as it got, with a note of the steps done. Fix the cause and run the same `highlevel new` again: it carries on from the step that failed, as it was begun. Ctrl-C, or Stop in the console, ends the step that runs in the same way, and nothing needs fixing before the next run. A `--lang`, `--from` or `--no-pages` that would make another app is refused then, not dropped:

```console
$ highlevel new --lang go
error: this folder was begun as a php app, and `highlevel new` carries on as it was begun, so it cannot take --lang go now. Run `highlevel new` to carry on, or to start over, remove everything in this folder but its highlevel/ folder, which holds the entries. Nothing was changed.
```

If making the kit itself fails, nothing of it is left: a folder `new` made is removed again, and one that was there is as it was. A folder that holds anything else is refused with what to do instead:

```console
$ highlevel new
error: this folder is not empty. It is a Highlevel app already: `highlevel doctor` says what it still needs.
```

`new` changes no file of yours beyond what the kit's own commands, the steps above and `apply` write. A step that finds a file other than the kit had it leaves it as it is: a `User.php` already changed, or a database line in `.env` you set. What is left for you, such as a server database's address in `.env`, is listed at the end with the exact line, together with the command that starts the app and its address. `highlevel doctor` lists it again later.

## `init`

```
highlevel init [--name <name>] [--lang php|go|rust] [--database <driver>] [--pages] [--yes]
```

```console
$ highlevel init
Created highlevel/ in this folder
  highlevel/app.json         the app, its targets, connections and primitives, pinned to Highlevel 0.1
  highlevel/skills/spec.md   the entry reference, for people and agents
  highlevel/.gitignore       keeps highlevel/.cache/ out of version control

Found the php-react kit here, so the app is generated in php.
…
```

Adds a `highlevel/` folder to the current folder: the app entry in `app.json` (its name, targets, database connections and primitives, the infrastructure services it uses, such as the queue, mail and storage), the entry reference in `skills/spec.md`, and a `.gitignore` that keeps `highlevel/.cache/` out of version control. It ends with the commands to run next.

- `--name <name>`: the app name. Default: the folder name.
- `--lang <php|go|rust>`: the language to generate. Default: the kit's, or php.
- `--database <driver>`: the app's database, its default connection: `sqlite`, `mysql`, `mariadb`, `pgsql` or `sqlsrv`. Default: sqlite, a file in the app. A server's address goes in the app's `.env`, and `highlevel doctor` gives the line.
- `--pages`: turn the pages on, as `highlevel add api v1` and `highlevel add ui` do: a list, a form and a record page for each model the API serves.
- `--yes`, `-y`: ask nothing, and take the answers in brackets below, the pages on among them.

**At a terminal**, in a folder with no app, and with none of these flags, it asks for each in turn, with its answer in brackets for Enter to take, and says the command that does the same without asking:

```console
$ highlevel init
Starting the app's entries in this folder. A few questions first: Enter takes the answer in brackets, and `--yes` takes them all.

The app's name [shop]:
The app's language:
  1  PHP   Laravel
  2  Go    Laravel for Go
  3  Rust  Laravel for Rust
Choose 1, 2 or 3 [1]: 2
Its database:
  1  SQLite      a file in the app, with nothing to set up
  2  MySQL       a server, whose address goes in .env
  3  PostgreSQL  a server, whose address goes in .env
Choose 1, 2 or 3 [1]:
Pages for the models, on the starter kit, beside the API? [Y/n]:

The same, without asking: highlevel init --name shop --lang go --pages
```

A choice is taken by its number or its name. Ctrl-D before the last answer writes nothing. Where the input or the output is not a terminal, or with `--json`, nothing is asked, and without `--pages` the pages stay off until `highlevel add ui`.

**In an empty folder**, it writes the entries alone, generated in the language `--lang` names, and installs nothing: the app is described, checked and dry-run before it is made. It says how to make the app around the entries when you want to run it: `highlevel new`, in the same folder, when the folder holds nothing else; otherwise, copy `highlevel/` into an empty folder and run it there.

**In an app made from a starter kit**, it finds the kit (php-react, go-react or rust-react) and generates the app in that kit's language.

In a folder that already has `highlevel/app.json`, it refuses.

## `doctor`

```
highlevel doctor [--lang php|go|rust]
```

Says what the app still needs around its generated code, per language, and changes nothing. Each item is done (`✓`), still to do (`✗`, with the exact command or line), or not checked (`?`, with why). Here, in an app made from the kit before its packages were installed:

```console
$ highlevel doctor
Highlevel 0.1.0; pinned: Highlevel 0.1 (`highlevel` in highlevel/app.json).

shop (php)
  ✓ A Laravel app in this folder: the php-react kit
  ✓ PHP 8.3 or later: 8.3.6
  ✓ Composer: 2.8.12
  ✓ Node.js: v22.23.5
  ✗ Composer's packages (vendor/)
      Run `composer install`.
  ✗ The app's settings file, .env
      Run `cp .env.example .env`, then `php artisan key:generate` to give it its key.
  ✗ Laravel Sanctum, which issues the API's tokens
      Run `php artisan install:api` to add Laravel Sanctum: the API uses token auth.
  ✗ The HasApiTokens trait on App\Models\User
      In app/Models/User.php, add `use Laravel\Sanctum\HasApiTokens;` with the other imports, and make the class's `use HasFactory, Notifiable, PasskeyAuthenticatable, TwoFactorAuthenticatable;` read `use HasApiTokens, HasFactory, Notifiable, PasskeyAuthenticatable, TwoFactorAuthenticatable;`.
  ✗ Node's packages (node_modules/)
      Run `npm install`.
  ? The database, migrated
      Not checked until Composer's packages are installed.

5 steps to do. Run `highlevel doctor` again once they are done.
```

It begins with this Highlevel's version and the one the project is pinned to (see [the pin](change.md#upgrade)). What it checks:

- **The app the code runs in**: the language's kit in this folder, with its UI SDK when the app has pages.
- **The toolchain**: PHP and Composer for the version `composer.json` asks; Go 1.27 or later; the Rust toolchain that `rust-toolchain.toml` pins; Node.js. In a folder with no PHP app yet, also pnpm, which `highlevel new` needs for the PHP kit.
- **PHP**: the packages (`composer install`), `.env` and its key, Laravel Sanctum (`php artisan install:api`), and `HasApiTokens` on the User model, with the line to change as it reads in your file. When a model is searched, Laravel Scout and Meilisearch with their `.env` settings; and each further database connection's settings.
- **Go and Rust**: `.env` and its key, and `DATABASE_URL` for the app's default connection and for each further connection. For Go, also whether `go.mod` lists what the generated code imports (`go mod tidy`).
- **Everywhere**: Node's packages, the built pages, and whether the database is migrated.

With `--lang` and a language the app is not generated in, it says so, and that `highlevel target add <lang>` adds it, rather than checking an app of that language. It works before the first `apply`, and in a folder without `highlevel/`: in an app, it says to run `highlevel init`; in a folder with no app either, to run `highlevel new`, which makes both: in this folder when it is empty, and otherwise as `highlevel new <name>`, in a folder of its own. It exits with 1 while something is still to do. When all it could check is done and some steps are marked `?`, it ends "Everything Highlevel could check is in place" and counts them. Whether the database is migrated is asked of the app itself, by `php artisan migrate:status`, `go run . migrate:status` or `cargo run -- migrate:status`, once the steps it needs are done. Go and Rust build the app before they answer: one that has not answered in a minute, as a first build takes longer, is stopped and marked `?`. `apply` lists each step once, the first time it is needed, and points to `doctor` for the rest. With `--json` the answer holds each language's `items`, each with its `key`, `what`, `state` (`done`, `todo` or `unknown`) and `fix`.

The other commands that need a project, such as `status`, `plan` and `check`, say the same where there is none, and exit with 1:

```console
$ highlevel status
error: no highlevel/ folder found here or in any parent folder. This folder holds no app either. Run `highlevel new`: it makes an app from the php-react kit in this folder, with its entries. To add them to an app you have, run `highlevel init` in its folder instead.
```

## `target`

```
highlevel target add|remove <lang>
```

```console
$ highlevel target add go
Added the target go
  highlevel/app.json
Note: Generate it with `highlevel apply --lang go`; `highlevel doctor --lang go` says what the go app needs around the code first.
```

Generates the app in another language too, or stops generating it in one. `target add go` adds Go to the app's `targets` in `app.json`; `highlevel apply --lang go` then writes the Go code. The first target is the language `apply` writes when `--lang` is left out. The last target cannot be removed:

```console
$ highlevel target remove php
error: php is the app's only target. Add another first: `highlevel target add <lang>`.
```

The code of each language is written into an app of that language, so a second language usually lives in a folder of its own. See [the same app in Go or Rust](go-and-rust.md).
