# The console

```
highlevel console [--host <address>] [--port <n>] [--open]
```

```console
$ highlevel console
Highlevel console: http://127.0.0.1:7878/
Press Ctrl-C to stop.
```

The app composed in the browser: everything the command line does, drawn. `highlevel dev` serves the same console, with a PHP app running beside it (see [running](run.md#dev)). Run in a folder with no project, `highlevel dev` serves a [work directory](#a-work-directory) of projects instead, each opened on its own.

The page is built into the binary; nothing is installed or downloaded. It reads the entries and changes them only through the same operations as the command line, each run exactly as its command would be. So every check and every refusal is the same. What a refusal says is shown where you are working, and nothing is written.

What cannot be taken back, such as removing a model or a field, ejecting a file or overwriting one edited by hand, is asked first, in a dialog of the console's own. Focus starts on the button that goes ahead, and Tab moves between its two buttons; Enter presses the one that has focus, and Escape answers no.

It follows the computer's light or dark. Its look is neutral greys, hairlines and spacing. Colour is kept for state (valid, failing, waiting, running) and for the data, and its one accent marks what is selected or has focus.

| Option | Meaning |
| --- | --- |
| `--host <address>` | Address the console listens on. Default `127.0.0.1`. |
| `--port <n>` | Port. Default `7878`; `0` picks a free one. |
| `--open` | Open it in the browser. |

**Who may use it.** The console is for the person at the computer. It listens on this computer only unless told otherwise. It answers only requests that carry the token its own page was given, and refuses requests addressed to any other host name. It has no sign-in of its own: do not put it on an address others can reach.

The console's nouns are the entries' own: model, job, action, hook (a job started when a record is created, updated or deleted), resource, policy, endpoint, schedule, command, notification and page.

- [A work directory](#a-work-directory): the first visit, the tools, the projects
- [The studio](#the-studio): the sections, ⌘K and the agent beside them
- [The wizard](#the-wizard)
- [Storyboards](#storyboards), and [the art board](#the-art-board)
- [Entry points](#entry-points), [composing](#composing) and [play](#play)
- [Functions](#functions)
- [Design](#design) and [Pages](#pages)
- [Review and apply](#review-and-apply)
- [The agent panel](#the-agent-panel): [Claude Code](#claude-code), [OpenCode](#opencode), [Grok Build](#grok-build), [attaching files](#attaching-files) and [change sets](#change-sets)
- [Sounds, and what the page fetches](#sounds-and-what-the-page-fetches)
- [Extending the console](#extending-the-console)

## A work directory

```console
$ mkdir ~/Projects && cd ~/Projects
$ highlevel dev
Highlevel 0.3.0

Your projects are kept in /home/ada/Projects.
Highlevel console: http://127.0.0.1:7878/
Press Ctrl-C to stop.

Open it in your browser? [Y/n]:
```

`highlevel dev` in a folder that is not a project, and not an app of any language, makes that folder a work directory: each folder in it with a `highlevel/app.json` is a project. Run in your home folder, it keeps them in `~/Highlevel` instead. At a terminal it asks whether to open the browser; with `--open` it opens it, and in a script it asks nothing.

**The first visit** says what Highlevel is, with an entry and the plan made from it, then asks three things, each once:

1. **The stack**: PHP (Laravel), Go (Laravel for Go) or Rust (Laravel for Rust). The same entries build all three. This is the default for new projects; each project can choose its own.
2. **An agent**, optional and recommended: Claude Code, OpenCode, Grok Build, or none. Each works through Highlevel's checked operations (see [the agent panel](#the-agent-panel)).
3. **The tools** the stack and the agent need, as this computer has them: each with the version found, or the button that installs it. Each installer is the tool's official one, into your home folder, with no administrator password; **What runs** shows the command before it runs, and its output is shown line by line as it comes. Tools are installed one after the other. **Check again** looks for them anew, for one installed in another terminal.

The first visit can be skipped (**Open my projects**), and the tools are at **Tools** in the header at any time. [`highlevel setup`](start.md#setup) does the same from the terminal, with a yes or no before each install.

**The projects** are listed newest first, each with its stack, its database, whether its app is made, and how many models, pages and jobs it has. **New project** asks for:

| | |
| --- | --- |
| Name | The project's folder is made from it (`Yoga Studio` is `yoga_studio`) and shown as it is typed. A folder of that name with anything in it is refused. |
| Stack | PHP, Go or Rust, with whether this computer has its tools. |
| Database | SQLite, MySQL, MariaDB, PostgreSQL or SQL Server. |
| Pages | With pages (the starter kit's React pages) or an API alone. |
| Describe the app | Optional. Once the project opens, it is the agent's first request. |
| Your email | Optional. The app's first admin, whose password is shown once, when the app is made. |
| Generate the app now | Runs `highlevel new` in the project's folder as soon as it is made, with its output shown as it comes (see [the wizard](#the-wizard)). Off, the project starts with its entries alone. |

Creating it runs `highlevel init` in the new folder with those answers. A name, a database or an email that will not do is refused before anything is made.

**Each project is its own.** It opens at its own address, `/p/<folder>/`, with its own entries, code, database, agent conversation and "Make the app". Nothing is shared between projects. The project's name at the top of the [studio](#the-studio) opens the switcher: the work directory's projects, **All projects** and **New project**.

## The studio

A project opens in the studio: a bar of sections down the side, the section in the middle, and the agent docked at the right.

| Section | Keys | What it is |
| --- | --- | --- |
| Home | `g h` | The agent first ("What is this app?"), Make the app until the app is made, what the app holds, its health, and the steps of getting started. |
| Models | `g m` | Each model as a table of its fields, with tabs for who may do what, its endpoints, its hooks and the screens made from it. **Schema** draws every model and how they relate; a table can be moved, and opens its model when clicked. |
| API | `g a` | Every endpoint, with its model, what it does and who may call it. **Export** downloads the API as an OpenAPI 3.1 document or a Postman collection, as [`openapi`](change.md#routes-openapi-registry) prints them. |
| Storyboard | `g s` | Each model as a lane of frames (see [storyboards](#storyboards)). |
| Entry points | `g e` | Every way into the app (see [entry points](#entry-points)). |
| Functions | `g f` | What a step can call (see [functions](#functions)). |
| Modules | `g o` | Prebuilt, tested parts of an app, such as teams with their invitations, and actions for Stripe, Slack, Claude and other services: the catalogue, a module added or taken out, and the settings each reads, typed into `.env` (see [modules](#modules)). |
| Pages, Design | `g p`, `g d` | The app's pages and their look (see [design](#design) and [pages](#pages)). |
| Git | `g g` | The app's repository: what has changed, each file's diff, a commit of the files chosen, the history, branches, and push and pull (see [Git](#git)). |
| Deployments | `g y` | The app on Laravel Cloud: what a deploy needs, signing in, the application and its address, each deployment and its build log as it streams (see [deployments](#deployments)). |
| Settings | `g ,` | The project, the agent, the console's own language, look and sounds, the tools on this computer. |

Where the page is lives in its address (`#/models/Order/access`), so the browser's back and forward work, and a link opens the console where it points.

**⌘K** (Ctrl K) finds anything: a section, a model, a job, an action, a notification, an endpoint or a function, and the commands (add a model, review and apply, a new conversation, the theme). Words that match nothing well are sent to the agent as a request. **⌘J** (Ctrl J) shows and hides the agent.

The header carries the project's state ("No app yet", problems, what is not applied) and **Review and apply**, with how many changes wait.

## The wizard

In a folder with no project, or a project with no models, the console opens as a wizard of six steps:

1. the app: its name, its language (PHP, Go or Rust), time zone and database;
2. its services: queue, scheduler, mail, search, cache, storage;
3. the API: sign-in, registration, version;
4. the models with their fields, from nothing or from an example;
5. each model's policy, and whether the app has pages (`add ui`);
6. a last step that lists what will be written, each with the command or the file that does the same, and writes it.

The language is the first of the app's `targets`. When the folder is not yet an app of that language, the wizard ends with **Make the app**: a button that runs `highlevel new` in the console's folder, which makes the app from the language's starter kit around the `highlevel/` folder the wizard wrote (see [starting](start.md#new)). It adds `--no-pages` when the app has no pages. The email beside the button, if one is given, is the app's first admin (`--admin`), whose password the log shows once, at its end.

While it runs, the console shows its output as it comes: each step's command, then what that command says, with the steps named above it as they are done. It changes nothing else meanwhile: a write, a migration, the agent or a tool that changes something waits until the run is done, and tools that only read go on. **Stop** ends the step that runs, as Ctrl-C does in a terminal, and a second press ends it at once.

A run that stops or fails while the starter kit is made leaves the folder as it was, and making it again starts afresh. One that stops later keeps the steps that were done: the work directory marks the project **Not finished**, its home says how many steps are done and which is next, and **Finish making the app** carries on from there. Where the cause is a common one (a download that did not get through, GitHub turning Composer away, a full disk, a PHP extension missing), the page says so in words, with what to do. Where a program is missing, **Install it with Setup** opens Setup on the project's stack, which leads back to the project.

When the app is made, the page says how to sign in, with the first admin's password shown once and a button that copies it, and how to run the app: `highlevel dev`, in its folder.

Under "Or in a terminal", the same command, `highlevel new`, runs in a terminal in the folder instead, and each carries on from where the other stopped. Offline, or from a fork of the kit, add `--from <path>` with a copy of the kit.

Until the app is there, the header says "No app yet", in no colour of a problem, and the storyboard's notice holds the same button. The wizard can be opened again from the storyboard.

## Storyboards

After the wizard, every model is a lane of seven frames, each what is made from it:

| Frame | Shows | Changes |
| --- | --- | --- |
| Model | its fields, types, rules and relations | add, change, rename and remove fields; rename a value of an enum; what it means; search; rename or remove the model |
| Table | the list its resource draws: columns, filters, sorting, search, sample rows, the endpoint behind it | columns and their order, filters, sorts, which operations are in the API; adding its resource (`add resource`) when it has none |
| New form | the inputs of its create request | which inputs, in which order |
| Edit form | the inputs of its update request | the same |
| Policy | who may list, show, create, update and delete | add and remove: anyone, signed-in users, a role, its owner |
| Hooks | the jobs started when a record is created, updated or deleted: each hook an event and a listener | add and remove |
| Endpoints | what can be done with a record beyond the usual five: a button for each endpoint, the action it runs and who may | add, rename and remove endpoints; start a new action for the model |

The frames are drawn from the entries: a column is a resource field, and an input is a request field with the control its type calls for. The pages are generated from the same entries.

The seven frames are laid out in one row, or in two or three: whichever is the first the window shows at nine tenths of their size or more. A job's or an action's steps wrap at the same width. Zooming by hand keeps the rows as they are. A role is named as a role (`admin role`), as the policy names it.

**Jobs, actions and notifications.** Every job is a lane: what starts it (a hook, a schedule, a command), then one frame per step, in words: `orders = all Orders where status = "paid"`, `for each order in orders` with the steps inside it, `tell order.owner: OrderShipped(order)`. Every action is a lane of the same kind: what calls it (the endpoints that serve it, the steps that call it), what it is given and gives back, then its steps. Every notification is drawn as what it is: who sends it, the mail as it will read, and what is kept in the app, as its line under the bell reads, with the notification's icon in its tone's colour.

**Steps.** Steps are added, changed, reordered and removed in the job's or the action's panel. Each kind of step has a form of its own:

- a call: the function and its arguments;
- a query: the model, the conditions and the order;
- `create` and `update`: the fields they set;
- `dispatch`: the job to start; `notify`: the notification and who it goes to.

`if` and `each` hold steps of their own, edited in place, blocks inside blocks. A condition is two values and a comparison, or written out when it is more than that. The form lists what can be referred to at that point: the parameters, and what earlier steps kept.

Functions, the app's settings and each entry's raw JSON have panels of their own.

## The art board

The storyboards are laid out on one surface. Drag it to move around, or hold Ctrl or Cmd and scroll to zoom around the pointer. The tools in the corner: `+` and `-` zoom, `0` is actual size, `F` fits everything.

A map of the whole board sits in the other corner, with the part in view marked on it; click or drag in it to go there. The list on the left brings a lane into view. Each view keeps its own zoom and place.

## Entry points

The second view, next to Storyboard, lists every way into the app and draws what happens then:

| Entry point | Drawn as |
| --- | --- |
| An endpoint of the API | the method and path, then each thing in the request's way with the status it refuses with: the throttle (429), signed in (401), finding the record (404), the policy's rule (403), what is sent or asked for (422); then the work, and the answer with its status and fields |
| Signing in | `register`, `login`, `logout` and `me`, the same way |
| A schedule | when it fires and in which time zone, then the job |
| A command | its line (`php artisan job:prune-drafts`; `go run . …` in Go, `cargo run -- …` in Rust), then the job |
| An event | a record created, updated or deleted, then each job that listens |

An action or a job is a box around its steps, one card per step, with `if`, `else` and `for each` as boxes inside it. A `fail` shows the status it answers with. The list on the left filters as you type. Clicking a card opens the panel where it is decided: a step in its action or job, a check in the Policy frame, the inputs in the form.

**What a step sets off.** The side effects of a step are drawn to its right on a dashed line: the job a `dispatch` starts, the notification a `notify` sends, the event a `create`, `update` or `delete` raises, and the jobs listening to it. Each is followed as far as it goes. An action called by a step is drawn in place, so one picture holds everything a request can cause.

## Composing

A workflow is built where it is drawn. `+ New entry point` makes a way in together with the work behind it, in one form:

- a request to the API: the model, one record or all of them, the endpoint's name and method, who may call it, and the action it runs;
- a schedule: when, and the job it starts;
- a hook: which model, when, and the job that listens.

The form takes the first step. The entries it needs are written together, and if the way in is refused, the work made for it is taken back. The new workflow comes into view with the form for its next step open.

Every box of steps has a plus on the line between two steps, before the first and after the last. It opens the form for a step at exactly that place, inside an `if` or a `for each` as well. A step is changed, moved or removed from its card. Then press play.

## Play

Every entry point has a play button. It runs [`highlevel try`](run.md#try) on it and plays the result back over the workflow, card by card:

- each card that was reached says what happened there: who was signed in, which record was found, what a step read or wrote, what a condition came to;
- a step that was skipped, or a branch that was not taken, is marked so;
- the check or step that refused is marked in red, and what was never reached steps back;
- boxes show whether their job ran in place or from the queue, and whether an action's writes were kept or undone;
- a loop shows its last round and how many there were.

A command is played as `try command <name>`, run in place or with `--queue`, and shows its exit code and what it prints. A schedule is played as `try schedule`: the scheduler at the next minute that schedule is due, or at a minute you give, and says which tasks are due then. The minute is in UTC, and each task is read on the clock of its own time zone.

**The panel beside it** holds the rest: the answer with its status and body, and what the run would do (records stored, changed and deleted, each notification as the mail it would send, jobs, log lines). It shows every round step by step, and the scenario.

Change the scenario and play again. Each part sits beside the option of `try` it is:

- who calls, each sample user or nobody (`--as`);
- which record, how a command is run, and what is sent, the request field by field (`--data`);
- what stands in for code that cannot run, its stubs or mocks (`--pretend`);
- the moment (`--now`), and the records it starts from (`--records`).

A dry run stays on the board until it is cleared or the entries change.

## Functions

The third view is the function library: everything a step can call.

- Your actions come first, each with its signature, what it is for, how many steps it has, where it is used and how its tests stand (`3 tests pass`, `1 of 3 fails`, `no tests`).
- Then your native functions, written or still a stub.
- Then the standard ones by family: `str`, `num`, `is`, `list`, `date`, `auth`, `log`, `mail`, `cache`, `http`, `storage`.

A box at the top filters as you type. `+ New function` composes an action: its name, what it is given and gives back, and its first step. The rest of its steps are added in its panel or on its workflow.

Opening a standard or a native function shows what it takes, and calls it with the arguments you type: [`fn call`](run.md#fn-call), a dry run. A native function answers with what you say it returns.

**Tests.** Opening an action shows its steps and, under them, its tests. `+ Test` takes what the action is given, the records it starts from and what is expected. `Try it` plays that as a dry run and shows what happened: the answer, the records written, the mail, the jobs. `Expect exactly this` turns what happened into the expectation, to be trimmed to what matters.

The tests are played again each time the entries change, whoever changes them: a step edited in the console, by an agent, or in the file. A test that no longer holds turns red on the action's card and in its panel, and says what happened in place of what it expected.

## Design

The fourth view is the look of the app's own pages (see [pages](pages.md#design-tokens)). On the right, a page of the app as the kit draws it, in light and in dark, drawn from nothing but the tokens: its sidebar or its header with the app's pages, a list with its search and filters, a dialog, a chart.

On the left, in order:

- the app's shell: the navigation, down the side or across the top; the sidebar's look and what its button does (pressed in the preview, it closes the sidebar as it would); whether pages are grouped by domain, each domain's heading with its icon beside it; and, for each link and each domain, Top or Bottom. A link at the bottom is drawn at the foot of the sidebar, smaller, or last in the header; a domain moves with its links, and a link of a domain at the bottom waits for its domain. Above the page, the top bar has the breadcrumbs as the app has them, and the bell, the light/dark button and the account menu;
- light and dark: whether there is a dark mode, which mode the app opens in, and whether the top bar has the light/dark button. Pressed in a preview, the button edits the other mode. Without a dark mode the dark preview is set aside, and a button with nothing to switch cannot be turned on;
- every token by what it colours: the brand, the surfaces, the quiet colours, lines and danger, the sidebar, the charts; then the corners and the fonts.

Each token has its value and the kit's beside it, a colour picker that writes `oklch()` as the kit does, and a button to give it back to the kit. Presets set the brand colour in both modes at once, with the text on it chosen by contrast. A token of your own can be added, for a class of your own.

Changes are a draft: they are seen at once in both previews, and `Save` writes `highlevel/ui.json` with only what differs from the kit. `Import a shadcn theme` takes a registry item, its `cssVars`, or the CSS tweakcn and ui.shadcn.com/themes give (`:root { … } .dark { … }`), into the draft. `Export as a registry item` shows the item to copy.

Then the icons (see [pages](pages.md#icons)): what marks each thing on the pages, model by model with its own endpoints and the values of its enums, then the domains, then the notifications. Each shows its icon, its key (`Order.pay`) and whether it was set or comes by default from the words of its name. A click opens the picker: a search over lucide's icons and the app's own, `Add an icon…` to bring in an SVG file under a name of yours, and `Use the default` to give the slot back the icon of its name. A name typed and Enter pressed that is no icon is refused with the nearest one, to take at a click. An icon is saved as it is chosen, as `highlevel ui icon` saves it, not with the draft. The standard actions (create, edit, delete, export, import) are listed with their icons as fixed: each is one icon on every model.

Under it, the pages: which models, at which paths, with which buttons, the icon of each, the API they are drawn from and the path they are served under. A model's icon is chosen there with the same picker. Before the pages are on, the view turns them on, and says that they need an app made from the starter kit, as Make the app or `highlevel new` makes one, and that `highlevel doctor` says whether this app has what they need. The tokens can be tried on the kit's own look until then, and what was tried is kept.

## Pages

The fifth view is the app's pages, block by block. The rail lists the pages of their own and each model's list, create and record pages.

In the middle, the outline: the page's blocks as a tree. A block is dragged before, after or into another, or moved with Alt+↑ and Alt+↓. Under it, the chosen block's props, each as its type calls for: a switch, a choice of its values, a field of the model or a path through a relation, fields in order as chips, a measure, a sort, tab labels, JSON for `where`. A prop left alone shows what the block does without it, and one that was set can be given back to the default. `Save` is one [`change block`](pages.md#change-block).

On the right, the page as the app draws it, inside the app's own sidebar or header, in its tokens, light or dark, with the data [`page data`](pages.md#page-data) reads from sample records, and with the icons it will have, as `page show` and `ui show` give them: the page's in its header (on a model's page, the model's), an endpoint's on its button and on an action's, a value's on its badge, a block's beside its title (a callout's in place of its tone's), a domain's beside its heading in the navigation, and the kit's own on a table's Import, Export and View. The sidebar's or header's links open the other pages, and it can be turned off to see the page alone. Its range control, the record of a record's page and who opens it change what is read. A block hidden from that user, or refused, says why in place.

A block clicked in the page is chosen in the outline. Blocks are added from a palette of the components, where they were asked for. A page of its own is added and removed here, and a model's page can be given its default blocks back. A block's `icon` and a new page's are chosen with the icon picker of the Design view.

## Review and apply

One button shows what [`plan`](change.md#plan) shows: the database changes, the API changes and the files, with a tick box for each consent `apply` would ask for. Under `highlevel dev`, changes are applied as they are made, and the button lists only what is waiting.

The header says how things stand, beside the button that opens Review:

| The header | When |
| --- | --- |
| No problems | the entries are valid and nothing stands in the way of an apply |
| "1 problem" (or how many), or "The plan cannot be made", with the first reason | the entries have a problem, or the plan cannot be made; the button says "Cannot apply" |
| Apply blocked | `apply` would refuse what is waiting, pressed in Review or run in a terminal; the button says "Blocked" |
| Not applied | under `dev`, once its apply, or one from Review, was refused; never "Applying", and never "No problems" |
| Not migrated | under `dev`, once the migration after an apply failed; the button says "Migration failed" |
| No app yet | the folder is not an app of the app's language yet: nothing is wrong, and it has no colour of a problem |

When the entries have a problem, or the plan cannot be made, the panel lists the reasons and offers nothing to apply.

**Blocked.** "Apply blocked" and "Not applied" come with the reason in a few words. Review says why as the refusal does, what the refusal said under "What it said", and each way on that it names:

| Refused for | Ways on in Review |
| --- | --- |
| a generated file edited by hand | "Show the difference", as [`highlevel diff <file>`](change.md#diff) shows it; move the change into the class of yours over the file, or into the entries or a native function, and apply again; "Eject it", as [`highlevel eject <file>`](change.md#eject) does (with `--base` for a generated base under a class of yours); "Overwrite it" with what Highlevel writes, as `apply --force` does |
| a change that loses data, a change that breaks clients, a stub | the tick box for that consent, then Apply |

Under `dev`, Review does not ask for a consent `dev` gives each apply (`--allow-stubs`, `--allow-breaking`, and `--allow-destructive` when it was started with it), and the button is "Apply again": what was refused is applied with the next change to the entries, or from here. An apply made from Review is printed in `dev`'s terminal under `apply`, as its own are, and the database is migrated after it, so its list of what is done never asks you to run `php artisan migrate`.

**Not migrated.** Under `dev`, each apply is followed by `php artisan migrate`, and the button says "Applying" until both are done. When the migration fails, the code is applied and the database is not: the header says "Not migrated", with the migrator's message, and the button says "Migration failed". Review shows what the migrator said, cut to the migration that failed and the error, and the two ways on: put the cause right and press "Migrate again", which runs `php artisan migrate` and is printed in `dev`'s terminal; or change the entries, which `dev` applies and migrates again. A migration run by hand in another terminal is seen here at the next apply.

**No app here yet.** When the folder holds no app of the app's language, the header says "No app yet", and Review says why apply would write nothing under "No app here yet", with Make the app, as the wizard ends with it. A tick box, "Write the code here all the same, with no app to run it", is the consent `apply --no-app` gives; Apply then writes the code into the folder. Under it, what that costs: `highlevel new` still makes the app around the code later, but only while its files are left as Highlevel wrote them. Once the code is written, Review says how many files were written, with Make the app beside them, which makes the app around them, and lists no step for an app that is not there yet.

**Live.** The page follows the files. An entry changed by an editor, the command line or an agent is redrawn within two seconds.

## The agent panel

The agent is docked at the right of the studio, and the Agent button (⌘J, or Ctrl J) shows and hides it. It is a conversation with a coding agent, which works on the app with Highlevel's operations as its tools, so the storyboard changes as it works. The agent is **Claude Code**, **OpenCode** or **Grok Build**, whichever Settings says is in use; a conversation is with one of them, and changing it starts the next anew.

Highlevel does not talk to a model itself, and holds no key and no sign-in. The agent is the one installed on this computer, run without its screen.

### Claude Code

- With a **Claude subscription**: the panel's sign-in button starts Claude Code's own `claude auth login`, which opens the browser. Highlevel shows what it prints, and passes on a code if one has to be pasted. The sign-in is kept by Claude Code.
- With an **API key**: set `ANTHROPIC_API_KEY` in the terminal before starting Highlevel. The console shows whether one is set, never the key.

For each request the console runs `claude -p` in the project with:

| Setting | Why |
| --- | --- |
| Highlevel's MCP server, and no other (`--strict-mcp-config`) | the agent changes the app through the same operations as you |
| Claude Code's file tools only: read, search, edit, write. No shell | it has no way around the operations |
| `--permission-mode dontAsk`, allowing the Highlevel tools and edits under `highlevel/native/` | nobody is at a terminal to be asked, so what is not allowed is refused. Native function bodies are the one kind of code written by hand |
| a short brief | use the tools, never edit generated code, apply only when asked, never pass a consent you did not give |

Each tool call is shown as it happens, with what it was given and what came back. A conversation carries on from one request to the next until you start a new one. Stop ends the agent where it is; what it already changed stays, and is checked like any other change.

`HIGHLEVEL_CLAUDE` names another program to run as Claude Code, for one installed somewhere unusual. For the tools themselves, see [agents](agents.md).

### OpenCode

OpenCode works with the model provider you choose. It signs in from a terminal: run `opencode auth login` and pick a provider, or start Highlevel with a provider's key set, such as `ANTHROPIC_API_KEY` or `OPENAI_API_KEY`. Settings shows the providers it is signed in to.

For each request the console runs `opencode run --format json --standalone` in the project, with its settings for that run alone in `OPENCODE_CONFIG_CONTENT`. Nothing is written into the project or into OpenCode's own settings:

| Setting | Why |
| --- | --- |
| Highlevel's MCP server, as `highlevel` | the same operations as Claude Code, and as you |
| no shell, no web fetch or search; edits only under `highlevel/native/` | the same limits as Claude Code's, in OpenCode's permission rules |
| its own server for the run (`--standalone`) | a server started earlier would not read the run's settings |

The brief is the first message of a conversation, as OpenCode takes none of its own. Each tool call is shown as it happens, and each step's cost is added up when the run ends. `HIGHLEVEL_OPENCODE` names another program to run as OpenCode.

### Grok Build

Grok Build is xAI's agent, the Grok and Cursor command lines in one. It signs in from a terminal: run `grok login`, which opens the browser, or start Highlevel with `XAI_API_KEY` set. Settings shows which it uses.

For each request the console runs `grok agent --no-leader stdio` in the project, and talks with it over the [Agent Client Protocol](https://agentclientprotocol.com). Nothing is written into the project or into Grok Build's own settings:

| Setting | Why |
| --- | --- |
| Highlevel's MCP server, handed to the session as it opens | the same operations as Claude Code, and as you |
| Grok Build's asking left on (`yoloMode` and `autoMode` off), and each time it asks, the console answers | Highlevel's tools, reading the project and the files attached, and edits under `highlevel/native/` are allowed once. A command, a web request or another server's tool is refused, and the reason is shown with the call |
| no web fetch, helper agents or memories for the run, no other tool's MCP servers, and no update while it runs | nothing reaches past the operations |
| the brief as the session's rules | Grok Build takes it beside its own |

A conversation carries on from one request to the next: the console takes Grok Build's session up again where it was left. `HIGHLEVEL_GROK` names another program to run as Grok Build.

The console answers only what Grok Build asks. What your own Grok settings allow without asking, `[permission]` rules in `~/.grok/config.toml`, and the approvals it remembers from its own screen, run without the console seeing them. Keep those to reading, or off, for a project you open in the console.

### Attaching files

A request can carry files: a screenshot of a page to build, a PDF of a spec, a CSV of the data to model. The paperclip picks them, and they can be dropped on the agent or pasted into the box. Each kind is held to the most it may weigh:

| Kind | Endings | Up to |
| --- | --- | --- |
| Images | `png`, `jpg`, `jpeg`, `gif`, `webp` | 5 MB |
| PDFs | `pdf` | 32 MB |
| Text and code | `txt`, `md`, `csv`, `json`, `yaml`, `sql`, `php`, `ts`, `tsx`, `rs`, `go` and the like | 1 MB |

Up to 10 go with one message. A file of another kind, or larger than its kind allows, is refused before it is sent, and the console refuses one that does not hold what its name says, such as a `.png` that is no image.

The files are kept outside the project, in a folder under the computer's temporary folder that only you can open, until the conversation ends. The agent is told where they are, and reads them with its own Read tool: Claude Code is let into that folder for reading alone (`--add-dir`, and a Read rule for it), OpenCode reads it as a folder outside the project, and Grok Build is allowed to read it when it asks. Nothing attached is written into the project, and a new conversation removes the folder.

### Change sets

Each request to the agent ends with what it changed: the entries it added, changed or removed, as one change set. **Review** shows the difference of each file. **Undo this run** puts every file it changed back as it was before the run, after asking; only the latest run can be undone, and not while the agent is at work. Code already applied from the entries stays until the next apply. Nothing the agent changes is applied unless you, or a request that asks for it, apply it.

## Modules

Modules is the [catalogue of modules](modules.md): the ones in the app first, then the features, then the integrations, each by category, as the rail picks them. A box finds one by its name, what it does or an entry it adds. A module's page says what it adds: a feature's models with their fields, and what works around them (what it sends, what runs on a schedule, its pages and what it serves through the API); each action with what it takes and gives back and how many tests come with it; and the settings it reads from `.env`, each with where it is found. Once a feature is added, its models open in [Models](#models).

| | |
| --- | --- |
| **Add to the app** | Adds it, as [`add module`](modules.md#the-commands) does: its entries and their tests, in `highlevel/modules/<name>`, with what it [calls on](modules.md#what-a-feature-brings-with-it) turned on. Its actions then open from its page, and are in [Functions](#functions) with the app's own. |
| **Update** | Shown when Highlevel has a newer version. It writes the files you left alone, and asks before writing over one you changed. A file taken out is put back the same way. |
| **Remove** | Asks, naming what goes, then takes it out. For a feature, it says the next apply drops its models' tables, and asks first. Its settings stay in `.env`. |
| A setting | Shows whether `.env` sets it, never its value. A value typed in is written to `.env` alone, replacing the line that sets it or added at the end. With no `.env` yet, or one git tracks, the page says so and writes nothing. |

The bar of sections shows how many modules the app has. **⌘K** has **Add a module**.

## Git

Git is the app's repository, from the page. It is git itself that does each thing, in the project's folder, so a terminal sees the same repository, and the page follows what a terminal, an editor or the agent changes.

| | |
| --- | --- |
| No repository yet | **Make it a repository** runs `git init`, on `main` unless your git names another first branch. |
| Changes | Each file changed since the last commit, new, changed, deleted or renamed, with a box to leave it out of the next commit. A file opens on its diff, each line numbered as it was and as it is. **Put back** makes a file as the last commit has it, and deletes a new one, once you say so. |
| Commit | A summary, a description if you like, and **Commit** (or ⌘↵), which commits the files chosen and nothing else staged. Before the first commit, git asks who commits: a name and an email, for this repository or for every one on this computer. |
| History | The branch's commits, newest first, the ones not pushed marked. A commit opens on what it changed. **Revert** makes a new commit that undoes one, which is safe on a branch others have; **Undo** takes back the latest commit while it is not pushed yet, its changes back in Changes and its words ready to commit again. |
| Branches | The branch button lists the branches, here and on `origin`, with how far each is ahead and behind; one is switched to, or made from where you are. What has changed comes along. |
| Push, pull, fetch | **Push** sends the commits to the branch's remote, or publishes a new branch to `origin`; **Pull** takes what the remote has, when it only adds to what is here; **Fetch** asks the remote what is new. With no remote yet, the page asks for its `origin`'s address. |

Nothing here force-pushes, resets hard or rebases. Where git would have to merge or rebase, or overwrite a change not committed, the page says so and changes nothing: that is done in a terminal, as you choose. While a merge or rebase begun in a terminal is under way, the page changes nothing until it is finished. Git never asks for a password or a passphrase here: what it would ask for, the page says to do once in a terminal, or to set up a credential helper, `gh auth setup-git`, or an SSH key in your agent.

The bar of sections shows how many files have changed. **⌘K** has **Commit the changes**, **Push to origin**, **Pull from origin**, **Switch branch** and **Git history**.

## Deployments

Deployments puts the app on Laravel Cloud and deploys it, with a button, through Cloud's own CLI, as [`highlevel deploy`](deploy.md) does in a terminal. What it shows follows where the app is:

| | |
| --- | --- |
| Before the first deploy | Each thing a deploy needs, checked on this computer: the app made, Laravel Cloud's CLI (with **Install it**), a git repository with a commit, and its `origin` on GitHub, GitLab or Bitbucket. The first missing one says how to set it right; the repository and its `origin` are made in [Git](#git). |
| Not signed in | **Sign in** runs `cloud auth`, which opens Cloud's sign-in in the browser. The CLI keeps the token, not Highlevel. |
| No application yet | Its name, region and database, and **Make it and deploy**, which runs `cloud ship` and follows the first deploy. For a Go or Rust app, it says how Cloud builds, runs and migrates it, and a database the app's build has no driver for is marked, with how to build one (see [Go and Rust apps](deploy.md#go-and-rust-apps)). |
| The application | Its address, environment, branch, region and repository; which deployment is live; what Cloud will not see yet (files not committed, with **Commit…**, or commits not pushed, with **Push**); **Deploy**; and the latest deployments, each with its status, commit, where it was started, when, and how long it took. |

**Deploy** says first what the remote does not hold yet, and asks. Then it opens the deployment as soon as Cloud names it: each step of the build and of the deploy, with what it prints as it prints it, the step under way open and the clock running. Once it is over, a chime and a word say how; a step that failed is open on its output, with why it failed above it. Beside the log: the application, environment, address, branch, commit and author, when it started and how long it took, who started it and from where, and what Cloud said at each turn.

**Cancel** is beside a deployment while it waits or builds. Laravel Cloud cancels a deployment on its dashboard alone, as neither its API nor its CLI can, so **Cancel** says so and opens the environment's page there, where Cancel is beside the deployment. Once Cloud has cancelled it, the page says so: it stopped before it went live, so what was live stays live, and its log runs to where it stopped.

Each deployment's record is kept in the project, in `.highlevel/deployments`, as it goes (see [the record of each deployment](deploy.md#the-record-of-each-deployment)), so a deploy started here, in a terminal or by an agent is read the same way afterwards, and git leaves it alone. Leaving the page, or closing it, does not stop a deploy: the console keeps following it, and the bar of sections shows it is under way. **⌘K** has **Deploy to Laravel Cloud**.

## Languages

The console speaks ten languages: English, 简体中文 (Simplified Chinese), हिन्दी (Hindi), Español, العربية (Arabic), Français, বাংলা (Bengali), Português (Brazilian), Русский (Russian) and Bahasa Indonesia. It opens in your browser's own language when it is one of them, and in English otherwise. The picker in the work directory's header, and **Settings → Console → Language** in a project, names each language in itself; a language chosen there is kept for that browser, whatever the browser's own language is.

In Arabic the console is laid out from right to left: the bar of sections is on the right, the agent on the left, and arrows point the way the page reads. Code stays left to right wherever it appears: entries, commands, paths, diffs, logs and terminals. Dates and times are written the language's way, with the digits 0–9.

What is translated is the console itself, and what the server says to it: Setup's notes and problems, the agent's sign-in, deploy's reasons, the standard functions and the page blocks. What stays as it is: your own names (models, fields, actions, pages), the module catalogue's descriptions, the generated app and its previews, and what programs print (logs, Laravel Cloud's CLI, the agent's own words, which follow what you write to it). The CLI and the MCP server speak English.

## Sounds, and what the page fetches

The console clicks softly as a button is pressed, ticks as a choice is made, and chimes when something long is done: a tool installed, the app made, the agent finished. The sounds are made in the page as they play, from tones; there are no sound files. The speaker in the header, or Settings, turns them off, and they stay off in that browser.

The page loads nothing from elsewhere: its scripts, styles and icons are in the binary. The one request it makes off this computer is for the number of stars of Highlevel's repository, from `api.github.com`, at most once an hour, for the **Star** link in the header. With `HIGHLEVEL_OFFLINE=1` or `DO_NOT_TRACK=1` set when the console starts, it is never made, and the link shows no number.

## Extending the console

The studio's sections are registered with `addSection()`, the way its own are: an id, a label, an icon, an order, a `group` (sections of one group are drawn together), its `main()` and, if it has one, its `rail()`, with an optional `count()` for what is shown beside it and `keys` for its `g` shortcut. A section registered with an id already taken replaces that section's parts. The ⌘K palette lists every section registered.

Commands for ⌘K are registered with `addCommand()`: a label, what it runs, an icon, and an optional `when()` that says whether it is offered now. A command registered with a label already taken replaces it.

```js
addSection({ id: 'metrics', label: 'Metrics', icon: 'Activity', order: 90, group: 'ship', keys: 'k', main: () => h('main', {}, 'Metrics') });
addCommand({ label: 'Open the metrics', icon: 'Activity', run: () => navigate('metrics') });
```
