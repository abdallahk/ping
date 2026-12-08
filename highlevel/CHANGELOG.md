# Changelog

What arrived in each version of Highlevel. The commands themselves are described in [`docs/cli.md`](docs/cli.md).

Versions 0.1 to 0.4 were milestones of one binary that reported `0.3.0` throughout. From 0.6.0 on, the binary, the MCP server and these notes give the same number. There was no 0.5: of what it planned, `highlevel upgrade` arrived in 0.6.0, and the rest is still planned (below).

## Planned

- `highlevel deploy <platform>`: deploy the generated app. Until then the command prints a notice and exits with code 2.
- The agent panel with OpenAI's agent, beside Claude.
- The pages on the starter kit's Vue and Svelte versions (`"kit": "vue"` is refused with "not generated yet").
- `hl`, installed as a short name for `highlevel`.
- Tests of the actions and pages written into Go and Rust apps, as PHP's are. Until then `conform` holds those apps to the dry runs.
- Two-factor sign-in and passkeys in Go and Rust apps, whose frameworks have neither.
- Prebuilt binaries. Today Highlevel is built from source.

## 0.6.0 (7 December 2026)

Go and Rust, from the same entries as PHP, held to one conformance suite. The plan that this version carries out is [`docs/v0.6.md`](docs/v0.6.md).

- **Go and Rust.** `apply --lang go` writes the app on the starter kit's `go-react` (Laravel for Go), and `apply --lang rust` on its `rust-react` (Laravel for Rust): models, migrations, policies, the API and signing in, actions, jobs, events, listeners, notifications, commands, schedules, the pages and their blocks. A notification's email is written byte for byte as Laravel writes it, a link's label matched in any case as PHP matches it. See [`docs/go-and-rust.md`](docs/go-and-rust.md).
- **`highlevel conform`**: the dry runs played against the running app in any of the three languages, over HTTP. 555 cases; PHP, Go and Rust pass all of them. It covers the mail each write sends, byte for byte, the jobs it starts, the events it announces, the notifications it keeps, the app's commands and its scheduler.
- **Error pages in Go and Rust.** A page a policy refuses, or a record's page for a record that is not there, is Laravel's error page to a browser, byte for byte (403 `This action is unauthorized.`, 404 `Not Found`), as in PHP, and Laravel's message in JSON to the API and to a caller that asks for JSON. An address no route has, asked for as JSON, is answered `The route … could not be found.` in Go too. `conform` holds each, as a browser and as JSON.
- **`highlevel new`** makes the app from its language's starter kit (`--lang`, `--from <kit>`, `--no-pages`, `--bare`), runs every step with its output, carries on where it stopped when run again, and ends with what is left to do. Run on a folder that holds only `highlevel/`, and the code an `apply --no-app` wrote there as it left it, it makes the app around them. Where their policies name roles, it makes the first admin (`--admin <email>`, or asked at a terminal) and ends with how to sign in, and, in Go and Rust, how to run the app alone (`go run . serve`). The `apply` it runs leaves out of its "Next:" lines the commands `new` runs after it.
- **`highlevel:user`** in every app, in each language (`php artisan`, `go run .`, `cargo run --`): makes a user, or gives one a name, a role or a password, and refuses a role the policies do not name. An option it does not take is refused as artisan refuses it (`The "--x" option does not exist.`, exit code 1) in PHP and Rust; Go's framework refuses it first, with exit code 2. [`docs/users-and-roles.md`](docs/users-and-roles.md) says how users sign in in each kit and how to become admin.
- **`highlevel doctor`**: what the app still needs around its generated code, per language, each with the command or the line that does it. Whether the database is migrated is asked of the app's own `migrate:status` in each language.
- **`highlevel init --lang`** and **`highlevel target add|remove`**: the languages an app is generated in. `init` finds the kit in the folder and takes its language.
- **`status`** reports each language: whether its app is in the folder, which kit, and whether the code is wired in. For a generated file edited by hand it names every way on, in the words `apply` uses when it stops there (`escaped_help` in its JSON; tool calls over MCP).
- **Refusals as early as `check`.** A change that `plan` would refuse, such as a new required field with no default on a table that has rows, is refused by `check`, every `add`, `write` and the console when it is made. A field refused as it is added is given back as the same `add field`, made optional or given a default. An unknown key, or a file that is not JSON, is reported with its line and the key it may have meant, beside every other problem.
- **`add field`** puts the field in the model's resource, both requests and its table, as the console's form does (`--no-show`, `--no-ask` to leave it out). `add resource` on a model that the API serves already changes what is there.
- **`plan`** lists the edits `apply` makes to files of yours, marked `≈`, each with what it changes.
- **`apply`** sums up in a few lines (`--verbose` for every file), names every way on when it stops, lists each standing step once and points to `doctor` for the rest, and refuses to write into a folder with no app unless given `--no-app`.
- **`highlevel diff <file>`**: how a file Highlevel writes differs from what Highlevel writes.
- **`remove model`** lists each entry that still refers to the model, with the command that takes it out or the file to change.
- **`add schedule`** takes the job and the cadence in either order.
- **A folder with no project**: `status`, `plan` and every other command that needs one say to run `highlevel new <name>`, or `highlevel init` in a folder that holds an app, as `doctor` does.
- **`highlevel upgrade`** moves a project to a newer Highlevel, with what that changes shown first: the version that last applied the project and this one, what arrived between them in these notes, and the plan of what this one writes differently from the same entries, as `plan` shows it. `--apply` writes it as `apply` does, under the same consents, and records the new version. While the entries have changed since the last apply, it refuses and names them, unless given `--with-entries`; its ways on start with those that need no other version of Highlevel. A change whose bold lead is only a name is headed by its whole first sentence, so `highlevel conform` comes with what it does.
- **Which Highlevel wrote the state.** `highlevel/state/files.json` records the state's format, as `state_format`, beside the version that wrote it; the format goes up only when an older Highlevel could not read the state. A state a newer Highlevel wrote in a format this one reads is read, not written: commands that only read run after a warning line, and those that write refuse, naming both versions and how to build the newer one. A format this one cannot read is refused by every command. `plan` and `apply` on a project an older Highlevel applied name `highlevel upgrade`.
- **`eject`** leaves a class of yours as it is and takes its generated base only with `--base`. `rename` and `remove` note ejected files that name what they change, and `plan` and `apply` warn when a schema change touches an ejected model.
- **The MCP server** has an `init` tool, a `reference` tool and resources for the entry reference, summaries of the large answers by default (`verbose` for all), and help written in tool terms. A command no tool runs, such as `highlevel apply --force`, is told as one to ask the person to run. `diff` with a `file` puts the hunks in its text too; `status` says what is pending as the command line does; `doctor` with a language the app is not generated in names the `target` call that adds it.
- **`apply --no-app`** names no step for an app that is not there: no `conform`, and no line to add to the app's own files.
- **The console** uses the command line's nouns (model, policy, hook, endpoint, job, schedule, command); its wizard asks the language and whether the app has pages; play runs commands and schedules too; a plan that cannot be made shows as a failure, never as "Applied". In a folder with no app yet, the header says "No app yet", as no problem, and Review offers the same consent as `apply --no-app`, with what it costs; once the code is written, it says that `highlevel new` makes the app around it. When apply would be refused, the header says "Apply blocked", and under `dev`, once its apply was refused, "Not applied"; Review shows the refusal with each way on: the difference in a file edited by hand, where the change can go instead, ejecting, overwriting, and a tick box for each consent. An apply from Review under `dev` is migrated as `dev`'s own are, and its list of what is done does not ask for the migration. What cannot be taken back is asked first in the console's own dialog, which the keyboard answers. When the migration after an apply fails under `dev`, the header says "Not migrated" with the migrator's message, and Review shows what it said and offers "Migrate again"; `dev`'s terminal names the same ways on. The wizard writes only the language chosen.
- **`try`** leads with the answer's status (`409 POST /api/v1/orders/2/pay`), and plays `command <name>` and `schedule --now <moment>`.
- **`dev`** stops everything it started however it ends. Before, the app, the queue worker and the scheduler were left running when nothing read `dev`'s output any more (a `| tee` that was stopped) or when `dev` was killed outright, and a worker that outlived `queue:listen` could be too.
- **`dev` and `schedule run`** say what to run instead in a Go or Rust app. Every message that told you to move `highlevel/` into an app made by `new` now says to copy it, without `state/`, into an empty folder and run `new` around it.
- **A table left to its defaults** shows a relation by what its record is called, as its picker names it, where the resource gives its id (`Customer` reads `Ada Lovelace`, not `Customer id` reading `1`); a download still has the id. The tables on a record's page take their columns the same way, without the one that points back to the record. In every table a yes or no is a tick, or a dash for no, each named for a screen reader, unless its column says otherwise with `as`. The same in PHP, Go and Rust, and in the dry runs.
- **Icons for what the pages show.** `ui.json`'s `icons` gives an icon to a model (`Order`), an endpoint (`Order.pay`), a value of an enum (`Order.status=paid`), a domain (`domain:Sales`) or a notification (`notification:OrderPaid`). A slot left out takes one from the words of its name, from a table of about 650 words (`ship_paid` is `Truck`), the values of an enum all together or none; a model with no word it knows keeps `Table2`. The standard actions take no key, so that each is one icon everywhere. `ui icon` alone lists every slot (`--json` too), `ui icon <slot> <Icon>` sets one, `--reset` goes back to the default, and `ui show` counts them; over MCP, `ui_icon`. See [Icons](docs/pages.md#icons).
- **Icon names checked before `npm install`.** Highlevel carries lucide-react 0.475.0's names, its older names too, and the shapes of its icons, under lucide's ISC licence. A name lucide does not have is refused by `ui icon`, `ui brand --icon`, `add page --icon`, a block's `icon` and `check`, with the name it may have been; once lucide-react is installed, its names count. The browser's icon is drawn from a lucide icon without lucide-react installed.
- **Icons of your own**, as SVG files in `highlevel/icons/`: `ui icon --add <Name> <file>` (or `--add-data`), `--remove <Name>`. They share one set of names with lucide's, so a name lucide has is refused with one it has not. Each is checked as the brand's image is, at most 64 KB, kept square and drawn in the colour of the text around it; it goes in any slot, as a page's or a block's `icon`, and as the brand's mark. One still drawn is not removed: the refusal names where it is.
- **The console picks the icons.** The Design view lists every slot, model by model, then the domains and the notifications, each with its icon and whether it was set or comes by default, and the standard actions as fixed. A click opens a picker over lucide's icons and the app's own: an icon is saved as it is chosen, `Use the default` gives one back, `Add an icon…` brings an SVG in, and a name that is no icon is refused with the nearest. The same picker chooses a model's icon in the pages' table, a block's `icon` and a new page's, and the previews draw the icons where the pages will, from what `page show` and `ui show` give: a domain's in the navigation, a block's beside its title, a notification's on its line in the bell, and the kit's own on a table's Import, Export and View.
- **A block's `icon`**, beside the title of `section`, `stat`, `progress`, `chart`, `table`, `list`, `timeline`, `kanban`, `details`, `form` and `action`, and in place of a `callout`'s tone's.
- **Icons drawn in the pages.** A model's beside its pages' titles and in a table with no records; a page's own beside its title, as in the navigation; an endpoint's on its button, in a row's menu, among the actions on the rows chosen and on an `action` block's button; a value's in its badges and beside its options in filters, selects, groups and a kanban's lanes; a domain's beside its heading in a navigation grouped by domain; a notification's on its line under the bell; a block's beside its title, and on a block with no title neither drawn nor bundled. The same in PHP, Go and Rust: the blocks name their icons, `apply` imports those alone, each by its name, in `page-icons.tsx`, and a line under the bell carries its notification's name from each backend.
- **Icons follow what they mark.** `check` refuses a key that names nothing, with what it may have meant. Renaming a model, a field or a notification renames its keys; removing a model, an endpoint, a field, a value of an enum, a domain or a notification takes its keys out, and says so.
- **Renames between two applies.** A field renamed after its model, or a model or field renamed twice, keeps the name it was last applied with, so `apply` renames the column instead of dropping it. Before, renaming a field of a model renamed since the last apply made `apply` drop the column and add another, and ask for `--allow-destructive`. Renamed back to its applied name, an entry keeps no `was`.
- **`add ui`** gives the brand the app's name (`Shop`), where a new app's `APP_NAME` says `Laravel`; `ui brand --app-name` goes back to `APP_NAME`.
- **The generated PHP tests never empty the database `.env` gives a named connection.** When the default database is not in memory, they empty each named connection's database before the first test; while one is still the database in `.env`, they stop before anything is emptied and say what to add to `phpunit.xml` (`<env name="DB_ANALYTICS_DATABASE" value=":memory:"/>`). Before, a `phpunit.xml` that gave the default connection a test database and said nothing of `analytics` lost the development analytics database on the first `php artisan test`.
- **The tutorial** says, at each step where Go or Rust differ, what to run there.
- **The docs** are split by task under `docs/`, with a [tutorial](docs/tutorial.md) that a test runs as written, and a [glossary](docs/glossary.md).

## 0.4

The app's own pages, on the shadcn Laravel starter kit (php-react).

- A list, a form and a record page for every model of an API, with its endpoints as buttons, through its requests, resources and policies: `highlevel add ui`.
- Pages made of components (layout, data and input blocks), the models' pages and pages of their own. A block that reads records is a server component whose endpoints follow from it. `page list`, `page show`, `page data` (a dry run of a page on sample records), `components`, `add page`, `add block`, `change block`, `remove page`, `remove block`; the console's Pages view.
- Design tokens in shadcn's registry format, over the kit's: `ui token`, `ui import`, `ui export`, `ui icon`; the console's Design view. The kit's sidebar or header as the navigation, and light and dark as a choice: `ui nav`, `ui appearance`. The shape of the pages: `ui shape`. The app's brand and the browser's icon: `ui brand`.
- The tests of actions, and the pages, written out as PHPUnit tests of the generated app.
- `highlevel eject`: take generated files out of Highlevel's hands.

## 0.3

The logic API.

- A step does one thing: `call`, `if`, `each`, read records (`find`, `first`, `query`, `count`, `sum`, `avg`, `min`, `max`), write them (`create`, `update`, `delete`), `dispatch`, `notify`, `return`, `stop`, `fail`. Values can be nested calls, and texts with values put in.
- Actions, in one database transaction; notifications by mail and kept in the app; endpoints of a model's own that run an action. `add action`, `add notification`, `add endpoint`, with `remove` and `rename` for each, and renames that reach into steps.
- `highlevel try`: a dry run of any entry point. Tests for actions: `highlevel fn test`, `add test`; `highlevel fn call` for any function. The same as tools for agents.
- In the console: a lane for every action and notification, a form for every kind of step, the art board, the Entry points view with each workflow, composing in place, the play button and the function library.

## 0.2

- The console: the wizard, a storyboard for every model, a lane for every job, review and apply, the raw entries.
- The agent panel, with Claude through Claude Code.
- `highlevel write`; `highlevel dev` serves the console beside the app.

## 0.1

The back end and the command line, for PHP.

- JSON entries, `check`, `plan`, `apply`, `format`, `status`, `state`, `diff`, `routes`, `openapi`, `registry`, `functions`; `init` and `new`.
- The app manifest and its registries; domains, models, policies, named database connections, API resources, sign-in endpoints, search (Laravel Scout: database, collection, Meilisearch), an OpenAPI document per API version, a factory for every model and a feature test for every endpoint.
- Jobs as function calls, standard and native functions, commands, observers, events, listeners, schedules (`schedule list`, `schedule run`).
- Migrations that rename and change columns in place; `add`, `remove`, `rename`, `change field`; the glossary.
- `highlevel dev`, and the agent interface, `highlevel mcp`.
- Tests against SQLite, PostgreSQL, MySQL, MariaDB and Meilisearch in Docker.
