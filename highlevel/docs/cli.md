# The `highlevel` command line

One binary. It works on the project in the current folder, or in the nearest parent folder that has `highlevel/app.json`. The [console](console.md) does the same in the browser, and agents get the same operations as tools from [`highlevel mcp`](agents.md).

```
highlevel [-C <dir>] [--json] <command>
```

| Global option | Meaning |
| --- | --- |
| `-C`, `--project <dir>` | Run as if started in that folder. |
| `--json` | Print one JSON object instead of text. Every command but `dev`, `console` and `mcp` takes it. This is the interface for scripts. |
| `-V`, `--version` | Print the version. |

| Exit code | Meaning |
| --- | --- |
| 0 | Done. |
| 1 | The entries are invalid, or the command could not do what was asked. Nothing was changed. |
| 2 | Wrong usage. |

`highlevel` alone says where to start, and `highlevel --help` lists every command under what it is for; `highlevel <command> --help` says everything a command takes.

**At a terminal** what the commands print is painted: errors in red, what `plan` adds, changes and removes in green, yellow and red, each done step with a green `✓`, commands to run in cyan, and long lines folded between words. The colours are your terminal's own sixteen, so they follow its theme. **Anywhere else** (a pipe, a file, a test, an agent) the text is plain, exactly as these docs show it, and `--json` is never painted: scripts read the same text as before. `NO_COLOR=1` turns the colour off at a terminal too, and `CLICOLOR_FORCE=1` turns it on in a pipe.

## The loop

```
highlevel add …      change the entries (or edit the JSON files)
highlevel check      are the entries valid?
highlevel plan       what would change?
highlevel apply      write the code
php artisan migrate  apply the schema changes (go run . migrate, cargo run -- migrate)
```

In a PHP app, `highlevel dev` runs the last three steps by itself each time an entry changes, with the app, a queue worker, the scheduler and the console running beside it. For a first walk through all of it, see the [tutorial](tutorial.md).

## Every command

**[Starting](start.md)**

- [`setup`](start.md#setup): check what a kind of app needs on this computer (PHP and Composer, Node.js, pnpm, the Laravel CLI, Go, Rust), and install what is missing, asking `y/n` before each.
- [`new [<name>]`](start.md#new): make the app from its language's starter kit, ready to run: in this folder, or in a new one with a name. At a terminal, with no flags, it asks the language and the pages.
- [`init`](start.md#init): the `highlevel/` entries, in an empty folder or an app you have. At a terminal, with no flags, it asks the name, the language, the database and the pages.
- [`doctor`](start.md#doctor): what the app still needs around its generated code.
- [`target add|remove <lang>`](start.md#target): the languages the app is generated in.
- [Users and roles](users-and-roles.md): signing in, giving a user a role with the app's `highlevel:user`, and becoming its first admin.

**[Changing the app](change.md)**

- [`add …`](change.md#add): add a model, field, policy, resource, job, action, endpoint, page, test and more.
- [`change field`](change.md#change), [`change block`](pages.md#change-block): change something in place.
- [`rename …`](change.md#rename): rename something everywhere it is named, keeping its data.
- [`remove …`](change.md#remove): remove something, with what exists only for it.
- [`write <file>`](change.md#write): write an entry file as given, if the app is valid with it.
- [`format`](change.md#format): rewrite the entries in the standard layout.
- [`check`](change.md#check): check the entries and report every problem.
- [`status`](change.md#status): what is built, what can be generated, and what is pending.
- [`plan`](change.md#plan): what `apply` would change.
- [`apply`](change.md#apply): generate the code. Also: [files of yours that `apply` edits](change.md#files-of-yours-that-apply-edits).
- [`diff [file]`](change.md#diff): how the entries, or a generated file, differ from what was applied.
- [`eject <file|entry>…`](change.md#eject): take generated files out of Highlevel's hands.
- [`state [--repair]`](change.md#state): check the stored state, and rebuild it.
- [`upgrade [--apply]`](change.md#upgrade): move the project, and its pin in `highlevel/app.json`, to this version of Highlevel, with what it writes differently shown first.
- [`routes`, `openapi`, `registry`](change.md#routes-openapi-registry): the API's routes, its OpenAPI document, and what the app is made of.

**[Running and trying it](run.md)**

- [`dev`](run.md#dev): run a PHP app, a queue worker, the scheduler and the console, applying each change.
- [`try <entry point>`](run.md#try): a dry run of an endpoint, job, action, event, command or the scheduler.
- [`fn test [Action]`](run.md#fn-test): the tests written with the app's actions.
- [`fn call <function>`](run.md#fn-call): call one function with arguments.
- [`functions [prefix]`](run.md#functions): what a step can call.
- [`modules [name]`](modules.md): prebuilt, tested actions for Stripe, Slack, Claude and other services; `add module <name>` adds one and `remove module <name>` takes it out.
- [`schedule list`](run.md#schedule-list), [`schedule run <Job>`](run.md#schedule-run): the schedules, and a job run now.

**[Pages](pages.md)**

- [`ui …`](pages.md#design-tokens): the pages' design tokens, navigation, light and dark, shape and brand.
- [`page list|show|data`](pages.md#pages-made-of-components): the pages, one page's blocks, and a dry run of what they read.
- [`components [name]`](pages.md#pages-made-of-components): the components pages are made of, and their props.

**[The console](console.md)**

- [`console`](console.md): compose the app in the browser.

**[Agents](agents.md)**

- [`mcp`](agents.md): serve the operations to coding agents over the Model Context Protocol.

**[Conformance](conformance.md)**

- [`conform`](conformance.md): play the dry runs against the running app, in any language, and hold it to them. How each language's app is served for it: [conformance hosts](conformance-hosts.md).

**[Deploying](deploy.md)**

- [`deploy`](deploy.md#deploying): deploy the app to Laravel Cloud, through Cloud's own CLI, and wait until it is live.
- [`deploy status`](deploy.md#the-record-of-each-deployment), [`deploy logs [id]`](deploy.md#the-record-of-each-deployment): where the app is deployed, and a deployment's steps with what each printed.
- [`deploy ship`](deploy.md#the-first-deploy): make the app's application on Cloud, with a database, and deploy it the first time.

## More

- [Tutorial](tutorial.md): a shop in ten minutes.
- [The same app in Go or Rust](go-and-rust.md).
- [The entry reference](spec.md): every kind of entry, step and function.
- [Glossary](glossary.md): the words these docs use, with the standard term beside each.
