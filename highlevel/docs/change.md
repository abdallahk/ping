# Changing the app

The entries in `highlevel/` are the source of the app. You change them with the commands on this page, by hand, in the [console](console.md), or through an [agent](agents.md); then `plan` shows what that does to the code, and `apply` writes it.

```
highlevel add …      change the entries (or edit the JSON files)
highlevel check      are the entries valid?
highlevel plan       what would change?
highlevel apply      write the code
php artisan migrate  Laravel applies the schema changes
```

`highlevel dev` runs the last three by itself each time an entry changes; see [Running and trying](run.md#dev).

**Editing the entries**

- [`add`](#add): a model, a field, a policy, a resource, a job, an action, a page and the rest.
- [`change`](#change): a field's definition, in place.
- [`rename`](#rename): a model, a field, a job, an action, a notification, a native function, an endpoint, a value of an enum or a domain, everywhere it is named.
- [`remove`](#remove): something, with what exists only for it.
- [`write`](#write): an entry file as given, if the app is valid with it.
- [`format`](#format): every entry file in the standard layout.

**Checking and generating**

- [`check`](#check): every problem, in one run.
- [`status`](#status): what is built and what can run.
- [`plan`](#plan): what `apply` would change.
- [`apply`](#apply): write the code, and the [files of yours it edits](#files-of-yours-that-apply-edits).
- [`diff`](#diff): how the entries, or a generated file, differ from what was applied.
- [`eject`](#eject): take generated files out of Highlevel's hands.
- [`state`](#state): check the stored state, and rebuild it.
- [`upgrade`](#upgrade): move the project to a newer Highlevel, with what it writes differently shown first.

**Reading the app**: [`routes`, `openapi` and `registry`](#routes-openapi-registry).

Also: [what Highlevel keeps in the project](#what-highlevel-keeps-in-the-project), and [how its migrations are named](#migrations).

## `add`

```
highlevel add <what> <name> [arguments…] [options…]
```

```console
$ highlevel add model Customer name:text email:email:unique
Added model Customer
  highlevel/models/Customer.json
Run `highlevel plan` to see what it changes.
```

Each `add` builds the new or changed entry, checks the whole app with it as `check` does, and writes only if the result is valid. So what `plan` would refuse is refused when it is made, with the same message: a required field with no default on a table that already exists, for example.

`add` is a shorthand. Everything it writes is plain JSON that you can write or edit by hand. The console and the agent interface call the same operations.

```
highlevel add model Order number:text:unique total:money 'status:enum(draft,paid)=draft' customer:Customer --domain Sales
highlevel add field Order note:longtext?
highlevel add field Product 'labels:tags(new,sale,gift):max(3)'
highlevel add field Product 'manual:file?:accept(pdf):max(4096)'
highlevel add policy Order list,show=authenticated delete=role:admin
highlevel add resource Order --fields id,number,total --filter status --sort total
highlevel add native send_receipt --param order:Order --uses mail
highlevel add job SendReceipt --param order:Order --retries 3 --do "send_receipt(order)" --do "log.info(order.number)"
highlevel add hook Order created SendReceipt
highlevel add notification OrderPaid --to Customer --param order:Order --subject "Order {order.number} is paid" --line "Thank you, {recipient.name}."
highlevel add action PayOrder --param order:Order --returns Order --domain Sales \
    --do '{"fail": "Only a draft can be paid.", "status": 409, "when": {"call": "is.not", "args": [{"call": "is.equal", "args": ["$order.status", "draft"]}]}}' \
    --do '{"update": "$order", "set": {"status": "paid"}}' \
    --do '{"notify": "$order.customer", "with": "OrderPaid", "args": ["$order"]}' \
    --do '{"return": "$order"}'
highlevel add endpoint Order pay PayOrder --allow owner:owner,role:admin
highlevel add schedule "daily at 02:00" PruneDrafts
highlevel add term Order.total "What the customer pays, tax included."
highlevel add page Overview --icon LayoutDashboard --range 30d
highlevel add block Overview stat model=Order measure=sum:total format=money label=Revenue range=page compare=true
```

**Domains.** `--domain Sales` files the entry under that domain: the JSON goes to `highlevel/domains/sales/`, and the code is generated under `app/Domains/Sales/`.

**Fields** are written `name:type`, then any rules, then an optional default: `sku:text:unique`, `quantity:integer:min(1)=1`, `note:text?`. A capitalised type is a relation: `customer:Customer`, `items:OrderItem[]`.

- `tags(a,b)` is tags that may only be those words.
- `accept(pdf,docx)` names the kinds of file a `file` or `image` field takes.
- For tags, `min` and `max` count them; for a file, `max` is its size in kilobytes.
- A file field needs the `storage` primitive (the app's file storage service).
- Quote a field that has brackets or `?`, as above: the shell reads them otherwise.

**Steps.** A step that calls a function can be written as a call: `fn(a, b)`; `result = fn(a)` to name what it returns; and `fn(a) when result` to run it only when an earlier result is true. A bare word is a reference to a parameter or an earlier result (`order`, `order.customer.email`). Numbers, `true`, `false` and quoted text are values.

Any other step (`if`, `each`, `query`, `create`, `update`, `notify`, `return`, `fail` and the rest) is given as its JSON, exactly as the entry holds it. A `--do` that starts with `{` is read as JSON. The steps are described in [`spec.md`](spec.md), which every project also has as `highlevel/skills/spec.md`.

| Command | Writes | Options |
| --- | --- | --- |
| `add model <Name> [fields…]` | a model | `--domain Name` |
| `add field <Model> <field>` | a field on the model, in its responses and in its create and update requests, in every API that serves it. A file field turns on `storage` when the app has none | `--no-show` keeps it out of the responses (and so the table), `--no-ask` out of the requests (and so the forms) |
| `add policy <Model> <operations>=<who>…` | the model's policy, or more rules on it | who is `public`, `authenticated`, `role:<name>` or `owner:<field>`; several are separated by commas |
| `add api <version>` | an API version, or a change to one | `--auth token\|none`, `--register`, `--no-register` |
| `add resource <Model>` | the requests, the resource and the controller. For a model the API already serves, a change to them: each list given takes the place of the one it has | `--api v1`; `--fields` (what responses show); `--ask` (what the requests take); in both, `+name` and `-name` change the list there is; `--only` (default `list,show,create,update,delete`; each needs a rule in the model's policy, so leave `delete` out or add one first: `add policy Order delete=role:admin`); `--filter`; `--sort` |
| `add search <Model> <fields…>` | the fields a search looks in, and the `search` primitive when the app has none | `--engine database\|collection\|meilisearch` |
| `add native <name>` | a service (a native function, written by hand), and its stubs | `--param name:type` (repeat), `--returns type`, `--uses a,b` |
| `add job <Name>` | a job, and a command when it takes no parameters | `--domain Name`, `--param name:type` (repeat), `--sync`, `--timeout n`, `--queue q`, `--retries n`, `--do "fn(args)"` (repeat) |
| `add action <Name>` | an action | `--domain Name`; `--param name:type` (repeat; `Order[]` is a list); `--returns type` (`Order[]` for a list, `Order?` when it may be nothing); `--do <step>` (repeat); `--no-transaction` |
| `add notification <Name>` | a notification | `--domain Name`, `--to Model`, `--param name:type` (repeat), `--via mail,database`, `--subject`, `--line` (repeat), `--action-text` and `--action-url`, `--data key=value` (repeat); `--notice-title`, `--notice-body`, `--notice-url` and `--tone` for what the bell shows of a stored one; `--queued` |
| `add endpoint <Model> <name> <Action>` | an endpoint on the model's controller, and its policy rule with `--allow` | `--api v1`, `--method get\|post\|put\|patch\|delete`, `--collection`, `--allow <who>` (needed unless the policy already has a rule for the endpoint) |
| `add hook <Model> <created\|updated\|deleted> <Job>` | an event and a listener | `--sync` |
| `add schedule "<cadence>" <Job>` | a schedule. The job first (`add schedule PruneDrafts "daily"`) is read the same | `--sync`, `--timezone tz` |
| `add term <term> "<text>"` | a glossary term | the term is an entry's name, `Model.field`, or `Job.1` for the first step of a job or an action |
| `add ui` | the app's own pages, or a change to their kit, API or path | `--kit react`, `--api v1`, `--prefix admin` (`/` for none) |
| `add page <Name>` | a page of its own, with a header to start from | `--title`, `--path`, `--icon Name` (lucide), `--range 7d\|30d\|90d\|12m\|all`, `--allow <who>` (repeat; `--allow public` opens it to anyone), `--no-nav`, `--domain Name` |
| `add block <Page> <block…>` | a block on a page: its type and `prop=value` pairs (`chart model=Order x=created_at`), or its JSON. It is given an id from its title, label or type. A model's page (`Order.list`) is written out from its default blocks first | `--into <id>` (a grid, a section, or a tabs block with `--tab <label>`), `--before <id>` |
| `add test <Action> "<name>"` | a test on the action, or a new version of the one with that name | `--given <json>`, `--records <json>`, `--pretend <json>`, `--as who`, `--now moment`. What is expected: `--returns <value>`, `--fails "<message>"` with `--status n`, `--leaves <json>` (the records afterwards), `--tells <Notification>` and `--starts <Job>` (repeat; `none` for nothing), `--sends <json>` for each request it sends, in order (`none` for none) |
| `add module <name>` | a module from the catalogue, with its actions and their tests; again, to update it | `--force` writes over the files changed since. See [modules](modules.md) |

Pages and blocks are described in [Pages](pages.md); tests of actions in [Running and trying](run.md#fn-test).

**`add field`** does what the console's Add field form does with its two boxes ticked, and says where the field went:

```console
$ highlevel add field Order gift:boolean=false
Added field Order.gift, in OrderResource, both requests and the Order.list table
  highlevel/domains/sales/models/Order.json
  highlevel/domains/sales/pages/Order.list.json
  highlevel/domains/sales/requests/v1/StoreOrderRequest.json
  highlevel/domains/sales/requests/v1/UpdateOrderRequest.json
  highlevel/domains/sales/resources/v1/OrderResource.json
```

The table is the model's list page. A table that names its own columns gets the field as its last column. The default table shows the first six fields its response shows, so a note says how to name the columns when the field would not be among them. The forms ask for whatever the requests take, so the field reaches them too. A model that no API serves yet gets a note naming `add resource`.

**`add resource`** on a model the API already serves changes what is there, instead of refusing:

- `highlevel add resource Order --fields id,number,total,gift` sets what its responses show;
- `--ask number,total,gift` sets what both requests take;
- `--only` sets its operations, adding or removing the create and update requests with them.

In `--fields` and `--ask`, `+name` adds to the list there is and `-name` takes out of it, so the rest is kept: `--fields +gift,-note`. On a model no API serves yet, they change the default list.

It says what changed, and what a list given whole leaves out, with the command that puts it back:

```console
$ highlevel add resource Order --fields id,number,total,gift
Changed Order in api v1: OrderResource shows id, number, total, gift, and no longer status and customer.id
  highlevel/resources/v1/OrderResource.json
Note: OrderResource no longer shows status and customer.id; `highlevel add resource Order --fields +status,+customer.id` puts them back.
```

With `--json`, `dropped` maps each resource or request to the fields it lost.

**A refusal names the way on.** A policy rule for an operation the model does not have, and an endpoint with no rule, each say what to type:

```console
$ highlevel add policy Order archive=role:admin
error: `archive` is not an operation of Order, nor one of its endpoints. To serve an action as `archive` and say who may call it, add the endpoint with its rule: `highlevel add endpoint Order archive <Action> --allow role:admin`.
$ highlevel add endpoint Order archive ArchiveOrder
error: Nobody may call `archive` yet: OrderPolicy has no rule for it. Say who may as you add it: `highlevel add endpoint Order archive ArchiveOrder --allow role:admin` (or public, authenticated, owner:<field>).
```

A field the applied tables cannot take is refused as it is added, with the same `add` made to fit, since there is no field yet to change:

```console
$ highlevel add field Order ref:text
error[schema]: new field `orders.ref` is required but has no default, so existing rows would have no value. Make it optional or give it a default.
  --> highlevel/domains/sales/models/Order.json: Order: fields.ref
  = help: make it optional, `highlevel add field Order ref:text?`, or give it a default, `highlevel add field Order ref:text=<value>`

1 problem found. Nothing was changed.
```

## `change`

```
highlevel change field <Model> <field>
highlevel change block <Page> <id> [prop=value…]
```

```console
$ highlevel change field Order note:text=none
Changed field Order.note
  highlevel/domains/sales/models/Order.json
```

`change field` gives a field a new definition, written as for `add field`. The column is changed in place at the next `apply`.

| Change | Needs |
| --- | --- |
| A wider type (`integer` to `decimal`, `text` to `longtext`, `date` to `datetime`, anything to text) | nothing |
| A narrower type (`longtext` to `text`, `decimal` to `integer`, text to a number) | `--allow-destructive` at `apply`; values that do not fit are cut or refused by the database |
| Optional to required | a default, which rows with no value are given first |
| Unique, a default, or an index for a filter or sort | nothing |
| A relation pointed at another model | not possible in place: add a new field |

`change block` sets the props of a block on a page, or moves it; see [Pages](pages.md#change-block).

## `rename`

```
highlevel rename <model|field|job|action|notification|native|endpoint|value|domain> <old…> <new>
```

```console
$ highlevel rename field Order note remark
Renamed field Order.note to remark
  highlevel/domains/sales/forms/Order.json
  highlevel/domains/sales/models/Order.json
  highlevel/domains/sales/pages/Order.list.json
  highlevel/domains/sales/requests/v1/StoreOrderRequest.json
  highlevel/domains/sales/requests/v1/UpdateOrderRequest.json
  highlevel/domains/sales/resources/v1/OrderResource.json
```

Renames something everywhere it is named, and keeps its data.

| Command | Follows it into |
| --- | --- |
| `rename model <Old> <New>` | relations and parameters of that type, and the entries `add` named after it: `OrderPolicy`, `OrderCreated`, `StoreOrderRequest`, `OrderResource`, `OrderController`, their listeners, files and glossary terms |
| `rename field <Model> <old> <new>` | requests, resources (including `customer.name` paths in other resources), filters, sorts, `owner:` rules and the glossary. In the steps of jobs and actions, at any depth: `$record.field` references, `where`, `set` and `sort`, and `Order.total` in a `sum`. In notifications, `{order.field}` in their texts. In the tests of actions, the records given and expected |
| `rename job <Old> <New>` | its command and signature, listeners, schedules, the `dispatch` steps that start it, and glossary terms |
| `rename action <Old> <New>` | the steps that call it, the endpoints that serve it, and glossary terms |
| `rename notification <Old> <New>` | the `notify` steps that send it, and its glossary term |
| `rename native <old> <new>` | every step that calls it, the glossary, and its bodies in `highlevel/native/` |
| `rename endpoint <Model> <old> <new>` | the controllers that serve it, in every API version; its rule in the model's policy; the header buttons, `action` blocks and table `actions` of pages that run it, as `pay` or as `Order.pay`; and its icon, `Order.pay` |
| `rename value <Model> <field> <old> <new>` | the field's `values` and `default`. In the steps of jobs, actions and notifications, at any depth: `where`, `set` and `in` on the field, and an `is.equal` that compares the field with it. In the tests of actions, the records given and expected and what is returned. In forms, the `when` of a field shown on it; in pages, a block's `where` and a table's `views`; and its icon, `Order.status=paid`. A kanban's columns are the field's values, and follow |
| `rename domain <Old> <New>` | every entry's `domain`, the folder `highlevel/domains/<old>/`, its icon `domain:Sales` and its group in the navigation. The generated code moves to the new domain's folders: `apply` deletes the old files, and carries over the files of yours you changed |

A renamed model or field records its old name as `"was"`. At the next `apply` the table or column is renamed, with its rows, its indexes and its foreign keys, instead of being dropped and created. Renamed again before the `apply`, or renamed after its model was, it keeps the name it was last applied with; renamed back to that name, it has no `"was"`. A `"was"` left from a rename that was applied is passed over. A field's name is part of the API, and so are a model's routes, so `apply` asks for `--allow-breaking`.

A renamed value records the value its rows hold under `"values_was"` on the field, new to old: `"values_was": {"settled": "paid"}`. At the next `apply` a data migration gives every row that holds the old value the new one, and `plan` lists it with the schema changes:

```console
$ highlevel rename value Order status paid settled
…
$ highlevel plan
…
Schema, batch 3 (`php artisan migrate` runs it):
  rename value orders.status paid to settled

API:
  Order.status: value `paid` is now `settled`  ← breaks existing clients
```

No row loses its value, so it needs no `--allow-destructive`; in PHP, the migration's `down` gives the rows the old value back. Renamed again before the `apply`, the value keeps the one its rows hold (`{"closed": "paid"}`); renamed back to it, it has no `"values_was"`. A value is part of the API, and so is an endpoint's address, so `apply` asks for `--allow-breaking` for both. A renamed domain changes no table and no route.

Hand-written code that names what was renamed is pointed out, not rewritten; see [`remove`](#remove).

## `remove`

```
highlevel remove <what> <name…>
```

```console
$ highlevel remove model Invoice
Removed model Invoice
  - highlevel/domains/sales/models/Invoice.json
```

Takes something out, together with what exists only for it. Anything else that still refers to it stops the removal, and the report says what, as `check` would. For a model, it lists each entry that still refers to it, with the command that takes it out or the file to change:

```console
$ highlevel remove model Customer
error: `Customer` cannot be removed yet: these entries still refer to it.
  - PageView.customer, a relation to it: `highlevel remove field PageView customer`
  - Order.customer, a relation to it: `highlevel remove field Order customer`
  - the notification OrderPaid, sent to a Customer: send it to another model (`to` in highlevel/domains/sales/notifications/OrderPaid.json), or `highlevel remove notification OrderPaid`
Remove or change them first (a relation's field goes from the resources, requests and pages with it), then run `highlevel remove model Customer` again. Nothing was changed.
```

| Command | Also removes |
| --- | --- |
| `remove model <Name>` | its policy, events and their listeners, API entries, glossary terms, and the `has_many` fields that list it |
| `remove field <Model> <field>` | the field from requests, resources, filters and sorts, and its glossary term |
| `remove policy <Model> [operations…]` | only the rules named, or the whole policy when none is |
| `remove resource <Model>` | the controller, the resource and the requests (`--api v1`) |
| `remove api <version>` | every controller, resource and request in it |
| `remove search <Model> [fields…]` | only the fields named, or the whole search when none is |
| `remove native <name>` | its stubs. A body written by hand is kept, and the command says where |
| `remove job <Name>` | its command, the listeners that start it, its schedules, and events nothing else listens to |
| `remove action <Name>` | its glossary terms. An endpoint that serves it, or a step that calls it, stops the removal |
| `remove notification <Name>` | its glossary term. A step that sends it stops the removal |
| `remove endpoint <Model> <name>` | its policy rule (`--api v1`) |
| `remove hook <Model> <created\|updated\|deleted> <Job>` | the event, when nothing else listens to it |
| `remove schedule <Job> ["<cadence>"]` | nothing more; the cadence is needed when the job has several schedules |
| `remove term <term>` | |
| `remove test <Action> "<name>"` | |
| `remove ui` | the design tokens and icons with it; the pages go at the next `apply` |
| `remove page <Name>` | a page of its own, with its blocks. For a model's page (`Order.list`), its entry: the page draws its default blocks again |
| `remove module <name>` | a module and the entries it added. `--force` takes out the files changed since too |
| `remove block <Page> <id>` | the blocks inside it |

Removing a model or a field drops its table or column at the next `apply`, which asks for `--allow-destructive`.

**Code written by hand is never rewritten.** When a body in `highlevel/native/` names the model or field that is removed or renamed, the command ends with a note for each such file:

```
Note: highlevel/native/prune_drafts.php is written by hand and names `Order`; change it there yourself.
```

An ejected file that names it gets the same note, since Highlevel no longer writes it. For a field, that is an ejected file that names both the field and its model. With `--json` the notes are the `notes` list.

## `write`

```
highlevel write [<file>] [--content <json> | --delete]
```

```console
$ highlevel write highlevel/models/Coupon.json < Coupon.json
Written highlevel/models/Coupon.json
  highlevel/models/Coupon.json
```

Writes an entry file as given, for an edit no other command makes: a job's steps, a resource's fields, a policy's rules. The whole app is checked with the new content first, and nothing is written unless it is valid. The entries do not have to be valid beforehand, so `write` can also repair them.

```
highlevel write highlevel/models/Order.json < Order.json
highlevel write highlevel/models/Order.json --content '{"kind": "model", "name": "Order", "fields": []}'
highlevel write highlevel/domains/sales/commands/RunPruneDrafts.json --delete
highlevel write < files.json
```

Without a file, standard input is a JSON object that maps each file to its content, or to `null` to delete it. All of them are written together or not at all, so entries that name each other can arrive at once: two models that relate to each other, or a controller with the request it needs.

Only entry files can be written: `.json` files under `highlevel/`, outside `state/`, `native/` and the other folders Highlevel keeps for itself. The content is one entry, or a list of entries.

## `format`

```
highlevel format
```

```console
$ highlevel format
Every source file is already in the standard layout.
```

Rewrites every entry file in the layout `add` uses: one key per line in an entry, and each field, step or other short row on a line of its own. It changes how the files look, never what they say.

## `check`

```
highlevel check
```

```console
$ highlevel check
The app is valid: 2 models, 2 API controllers, 0 jobs, 0 schedules, 0 native functions, pages for 2 models.
```

Reads every JSON file in `highlevel/` and checks the entries against each other. It reports every problem in one run, each with the file, the place inside the entry and a suggested fix, and changes nothing. It exits with 1 when there is a problem.

```
error[policy]: `OrderController` exposes `delete`, but `Order` has no policy rule for it
  --> highlevel/domains/sales/controllers/v1/OrderController.json: OrderController: operations
  = help: say who may: `highlevel add policy Order delete=role:admin`, or leave `delete` out of the controller's `operations`
```

A file that is not valid JSON is reported with its line and column and what was found there, such as a comma before `}` or a key that is not in double quotes. A key an entry does not have is a problem like any other, with its place, its line and the key it may have meant.

**Against the database as last applied.** Once the app has been applied, `check` also compares the models with `highlevel/state/schema.json`, and reports what `plan` and `apply` would refuse:

- a new field that is required but has no default;
- a field made required without one;
- a relation pointed at another model;
- a model moved to another connection.

Each is reported on its field or model, with the change that fixes it:

```
error[schema]: new field `page_views.referrer` is required but has no default, so existing rows would have no value. Make it optional or give it a default.
  --> highlevel/domains/analytics/models/PageView.json: PageView: fields.referrer
  = help: make it optional, `highlevel change field PageView referrer:text?`, or give it a default, `highlevel change field PageView referrer:text=<value>`
```

A stored state that cannot be trusted is reported too; see [`state`](#state). A change that only needs your consent, such as dropping a column or breaking the API, is not a problem: `plan` marks it and `apply` asks for it.

## `status`

```
highlevel status
```

```console
$ highlevel status
shop (Highlevel 0.1.0)
  folder     /home/ada/shop
  pinned     Highlevel 0.1 (`highlevel` in highlevel/app.json)
  app        1 model, 1 API controller, 0 jobs, 0 schedules, 0 native functions
  targets    php
  generated  59 files (5 of them yours once written)
  pages      1 model on the react kit at /, 0 design tokens over the kit's
…
Laravel app
  Laravel app in this folder     yes: the php-react kit
  provider registered            yes
  Sanctum installed (token auth) no
  `highlevel doctor` checks everything else the app needs around its code.

Pending
  Nothing. The generated code matches the app's entries.
```

Shows what is built and what can run:

- the minor version of Highlevel the project is pinned to (see [`upgrade`](#upgrade));
- the app's size and its targets;
- for each language, whether it can be generated, or which native functions block it;
- each native function's state in PHP, Go and Rust: `written`, `stub` or `missing`;
- for each language, whether its app is in the folder and which kit it is, and whether the generated code is wired in (the provider registered in PHP, `bootstrap/app.go` in Go, `src/lib.rs` in Rust), with Sanctum for PHP. `highlevel doctor` checks the rest;
- the domains, with what each holds and where its code is generated;
- the database connections;
- **escaped** files: generated files edited by hand since they were written, with the ways on that `apply` names when it stops at them;
- what `apply` would change.

```console
$ highlevel status
…
Escaped (edited by hand since they were generated)
  ! app/Highlevel/Generated/Domains/Sales/Models/Order.php
  `apply` stops at this file. `highlevel diff app/Highlevel/Generated/Domains/Sales/Models/Order.php` shows the change by hand. Then one of:
    - move the change where Highlevel does not write, into app/Domains/Sales/Models/Order.php, the class of yours over app/Highlevel/Generated/Domains/Sales/Models/Order.php; or into the entries or a native function, and apply again;
    - eject the file, to keep it as it is and write it yourself from now on: `highlevel eject app/Highlevel/Generated/Domains/Sales/Models/Order.php --base` (a generated base, which then no longer follows the entries);
    - overwrite the change with what Highlevel writes: `highlevel apply --force`.
…
```

With `--json` the files are in `escaped` and the ways on in `escaped_help`. When the plan cannot be made, it says why in place of what `apply` would change; with `--json` the reasons are in `plan_errors`. When the entries are not valid, it still shows the app's name, its folder and its files, then the problems, and says that nothing can be planned or applied until they are fixed.

## `plan`

```
highlevel plan [--lang php|go|rust]
```

Shows what `apply` would do, and changes nothing. Each file is marked:

| Mark | Meaning |
| --- | --- |
| `+` | created |
| `~` | updated |
| `-` | deleted |
| `!` | in the way: escaped (a generated file edited by hand), or a file Highlevel did not write |
| `·` | ejected: a note that what Highlevel would write for it has changed |
| `≈` | a file of yours that `apply` edits in place |

Schema changes are listed apart, and a change that loses data is marked. API changes are listed too, compared with the app as last applied, and a change that breaks existing clients is marked:

```console
$ highlevel plan
…
Schema, batch 3 (`php artisan migrate` runs it):
  rename column orders.note to remark
  change column orders.remark: longtext to text, now required, default none  ← loses data

API:
  GET /api/v1/orders: remove field `note`  ← breaks existing clients
  GET /api/v1/orders: add field `remark`
…
2 to create, 24 to update, 0 to delete, 140 unchanged.
```

**Files of yours.** The files of yours that `apply` edits in place are listed apart, each with what it changes, worked out from the files as they are. Every edit `apply` can make is in [the table below](#files-of-yours-that-apply-edits).

```console
$ highlevel plan
…
Files of yours that apply edits in place (≈):
  ≈ bootstrap/providers.php   (register App\Providers\HighlevelServiceProvider)
  ≈ app/Concerns/ProfileValidationRules.php   (take email addresses at sign-up as the app takes them)
  ≈ resources/css/app.css   (import the design tokens)
  ≈ resources/js/components/app-sidebar.tsx   (add the app's pages to the sidebar; take out the kit's links to its own repository and documentation)
…
59 to create, 0 to update, 0 to delete, 0 unchanged; 9 files of yours to edit in place.
```

With `--json` they are `own_files`, each a `path` and its reasons (`why`), and their number is `summary.own`. `apply` lists the same files once it has edited them, under "Edited in place, in files of yours (≈)", and its `--json` answer gives `own_files` as done. The console's Review lists them under "Files of yours".

`plan` stops if the stored state does not add up; see [`state`](#state).

## `apply`

```
highlevel apply [--lang php|go|rust] [--allow-destructive] [--allow-breaking] [--allow-stubs] [--force] [--no-app] [--verbose]
```

```console
$ highlevel apply
Applied for shop (php): 2 files created, 23 updated, 140 unchanged.
Schema, batch 2: add column orders.gift.
API: 5 changes.
(`highlevel apply --verbose` lists every file.)
Next: Run `php artisan migrate` to apply the schema changes.
```

Generates the code. In order, it:

1. checks the entries, and stops on any problem;
2. writes a stub in PHP, Go and Rust for every native function that has none;
3. stops if a native function has no real body in the target language, and lists them;
4. builds the app manifest and makes the plan from it. It stops if the state cannot be trusted, a generated file has escaped (was edited by hand), a change would lose data, or an API change would break clients;
5. writes the files and the state: `app.json`, `schema.json`, `files.json` and the batch record;
6. edits files of yours in place, a few lines each, where the generated code has to be reached from code that is yours (below);
7. when the folder is a Laravel app with its packages installed, routes not cached and PHP on the path, boots the app once. It warns of every route of yours that shares a method and an address with a generated one, with the file it is in and which of the two Laravel keeps. An app that does not start is reported, not fatal.

**Files that are yours once written.** Your class over each generated model, policy, request and resource, and each `custom` component, is written when it is missing and otherwise left alone. The plan marks it `yours from now on` the first time.

**The summary.** Once done, `apply` sums up in a few lines: how many files it created, updated and deleted, each schema change, how many API changes and how many of them break clients, and the files with something to say (ejected ones, `·`, and those of yours it edited, `≈`). `--verbose` prints the whole plan instead, file by file, as `plan` does.

**When it stops**, it says why, one problem to a line, names every way on, and changes nothing:

```console
$ highlevel apply
error: 1 file changed by hand stands in the way (marked `!`):
  ! app/Highlevel/Generated/Domains/Sales/Models/Order.php   (escaped: edited by hand since it was generated)
`highlevel diff app/Highlevel/Generated/Domains/Sales/Models/Order.php` shows the change by hand. Then one of:
  - move the change where Highlevel does not write, into app/Domains/Sales/Models/Order.php, the class of yours over app/Highlevel/Generated/Domains/Sales/Models/Order.php; or into the entries or a native function, and apply again;
  - eject the file, to keep it as it is and write it yourself from now on: `highlevel eject app/Highlevel/Generated/Domains/Sales/Models/Order.php --base` (a generated base, which then no longer follows the entries);
  - overwrite the change with what Highlevel writes: `highlevel apply --force`.
Nothing was changed.
(`highlevel plan` shows the whole plan.)
```

A change that loses data, or one that breaks clients of the API, is listed one change to a line, followed by the flag that allows it:

```console
$ highlevel apply
error: this would lose data:
  drop column orders.note
Pass --allow-destructive to go ahead.
error: this would break clients of the API as it was last applied:
  GET /api/v1/orders: remove field `note`
…
Pass --allow-breaking to go ahead.
Nothing was changed.
```

| Option | Meaning |
| --- | --- |
| `--lang <php\|go\|rust>` | The language to generate. Default: the first of the app's targets. |
| `--allow-stubs` | Generate although some native functions are stubs. A stub fails with "not written yet" when called. `highlevel dev` always allows it. |
| `--allow-destructive` | Allow changes that drop a table or a column, or narrow one. |
| `--allow-breaking` | Allow API changes that break existing clients: a removed route, field, filter or sort, or a route that guests can no longer call. |
| `--force` | Overwrite escaped files (generated files edited by hand). |
| `--verbose`, `-v` | Print the whole plan, file by file, not only the summary. |
| `--no-app` | Write the code although the folder holds no app of that language. Without it, the first `apply` in a language refuses and says how to make the app. The cost: nothing runs the code until the app is made, and [`highlevel new`](start.md#new) makes the app around it only while its files are as Highlevel wrote them. |

**What is left to do.** After writing, `apply` says what is left, in lines that start with `Next:`. Migrating is said each time a change to the schema calls for it. A standing step (a package to install, a line in `.env` or in the User model, the pages to build once they change) is said once, when it first arises; later applies count what is still open and point to [`highlevel doctor`](start.md#doctor). A tip, such as running `highlevel conform` for a Go or Rust app, is said once in the project's life. What has been said is kept in `highlevel/.cache/`.

### Files of yours that `apply` edits

These are every edit `apply` makes outside the files it generates. Each is a few lines, made only where the file is as the kit wrote it, and `plan` lists the ones still to come (`≈`). Each is made once: a second `apply` changes nothing, and taking a feature out takes its lines back out. Where a file is not as the kit made it, the line is left out, and a `Next:` line says what to add by hand.

In a Laravel app (php-react):

| File | What changes | When |
| --- | --- | --- |
| `bootstrap/providers.php` | `HighlevelServiceProvider` registered, its class imported. | Always. |
| `app/Concerns/ProfileValidationRules.php` | Sign-up and the profile check an email address with `new Email` in place of Laravel's `email`, as the API does. | Always. |
| `resources/css/app.css` | `@import './highlevel.css';`, the design tokens. | With pages. |
| `resources/js/components/app-sidebar.tsx` | `<HighlevelNav />`, the `<Sidebar>`'s `variant` and `collapsible`, the kit's account menu (`<NavUser />`) taken out of its foot, the kit's links to its repository and documentation taken out, the app's logo. | With pages; the logo with a brand. |
| `resources/js/components/app-header.tsx` | The menus, the notification bell and the light/dark button before the account menu, the kit's links taken out, the app's logo and mark. | With pages; the logo with a brand. |
| `resources/js/components/app-sidebar-header.tsx` | The top bar: kept at the top, a rule after the sidebar's button, breadcrumbs cut short, and the bell, the light/dark button and the account menu at its right. | With pages. |
| `resources/js/layouts/app-layout.tsx` | The layout the app is drawn in. | With pages. |
| `resources/js/app.tsx` | Visitors kept in the modes the app has. | With pages. |
| `resources/js/components/appearance-tabs.tsx` | Only the app's modes offered. | With pages. |
| `resources/js/layouts/settings/layout.tsx` | Appearance listed only when there is a mode to choose. | With pages. |
| `resources/js/layouts/auth/auth-card-layout.tsx`, `auth-simple-layout.tsx`, `auth-split-layout.tsx` | The app's mark in place of the kit's. | With a brand that has a mark. |
| `resources/views/app.blade.php` | The app's icons in the page head. | With a brand that draws an icon. |

In a Go app (go-react):

| File | What changes | When |
| --- | --- | --- |
| `bootstrap/app.go` | The kit's options passed through `withHighlevel(…)`. | Always. |
| `models/user.go` | A `Role` field on User. | When an access rule names a role. |
| `resources/js/app.tsx` | The pages drawn in the kit's shell, as php-react draws them; the app's modes. | With pages. |
| `resources/views/app.html` | Each page opened in the mode the app keeps; the app's icon. | With pages. |
| `resources/css/app.css` | The design tokens. | With pages. |

In a Rust app (rust-react):

| File | What changes | When |
| --- | --- | --- |
| `src/lib.rs` | `pub mod highlevel;`, the module the app's Rust is written in. | Always. |
| `src/models/mod.rs` | The app's models declared beside the kit's. | Always. |
| `src/routes/mod.rs`, `src/http/handlers/mod.rs` | The modules of the app's routes and handlers declared, for its APIs and its pages. | The routes always; the APIs' handlers with an API; the pages' with pages. |
| `src/app.rs` | The application passed through `with_highlevel(…)`; the appearance and sidebar cookies read as php-react reads them. | Always; the cookies with pages. |
| `src/models/user.rs` | A `role` field on User. | When an access rule names a role. |
| `Cargo.toml` | laravel-rust's features for the app's database drivers, and what the bridges need. | Always. |
| `resources/js/app.tsx`, `resources/views/app.html`, `resources/css/app.css` | As in Go. | With pages. |
| `src/http/middleware/handle_inertia_requests.rs` | The user signed in and the sidebar's state shared with every page. | With pages. |
| `src/routes/web.rs` | The kit's shell and the app's pages served. | With pages. |

In Go and Rust the kit has no sidebar, header or settings pages of its own. The first `apply` with pages writes php-react's (its layouts, sidebar and header, user menu, sign-in, dashboard and settings pages, hooks and types), as yours from now on (`+` in the plan), wired as in a Laravel app. Each says so at its top:

```tsx
// Copied from the php-react starter kit by Highlevel. It is yours now:
// Highlevel wrote it once and will not overwrite it.
```

## `diff`

```
highlevel diff [<file> [--next]] [--lang php|go|rust]
```

```console
$ highlevel diff
Since the last apply:
  + models/Invoice

Run `highlevel plan` to see the files, schema and API changes this makes.
```

Lists how the entries differ from the app as last applied, entry by entry: `+ models/Invoice`, `~ models/Order  (fields)`, `- jobs/PruneDrafts`. Every registry is compared, and the pages, the forms, the glossary and the app's own settings (`~ app/ui`) too. `plan` shows what those differences do to files, the schema and the API.

**Given a file Highlevel writes**, it shows how the file differs from what Highlevel last wrote there, as `diff -u` does: `-` lines are Highlevel's, `+` lines the file's as it is. That is the hand edit alone, which `apply` refuses to overwrite, even while changes to the entries are waiting: Highlevel rebuilds what it wrote from what it recorded in `highlevel/state` at the last apply, and checks it against the hash it kept.

```console
$ highlevel diff app/Highlevel/Generated/Domains/Sales/Models/Order.php
--- app/Highlevel/Generated/Domains/Sales/Models/Order.php   (as Highlevel last wrote it)
+++ app/Highlevel/Generated/Domains/Sales/Models/Order.php   (as it is)
@@ -28,6 +28,7 @@
 #[ObservedBy(OrderObserver::class)]
 abstract class Order extends Model
 {
+    // mine
     use HasFactory, Searchable;
 
     protected $table = 'orders';
…
```

The heading says what the file is compared with. When changes to the entries not yet applied would change the file too, a line says so. `--next` compares it with what Highlevel would write now, those changes included; the heading then says `(as Highlevel would write it now, with changes to the entries not yet applied)`. An ejected file, which Highlevel no longer writes, is always compared with that. So is a file Highlevel has not written yet, or one an older version of Highlevel wrote, whose last write cannot be rebuilt; a note says which. A file of yours is compared with what Highlevel wrote first.

For an edited file it ends with the ways on that `apply` names. `--lang` picks the language. With `--json` the answer holds `same`, `escaped`, `ejected`, `against` (`last` or `next`), `compared_with`, `pending`, `note` and the `diff` lines.

## `eject`

```
highlevel eject <file|entry>… [--base]
highlevel eject --all [--yes]
```

```console
$ highlevel eject database/factories/Domains/Sales/OrderFactory.php
Ejected database/factories/Domains/Sales/OrderFactory.php
Highlevel no longer writes it. When what it would write changes, `highlevel plan` says so.
```

Takes generated files out of Highlevel's hands: a file by its path, or every file written from an entry, named as `registry` names it (`models/Order`, `controllers/v1/OrderController`). Each loses the header that says it is generated, is never written again, and never counts as escaped.

When what Highlevel would write for an ejected file changes, `plan` and `apply` say so once, as a note (`·`). An ejected file that nothing generates any more is let go of. Migrations and `highlevel/state` cannot be ejected.

**A class of yours is yours already.** A class of yours over a generated one (a model, policy, request or resource) was written once by Highlevel and is never written again, so `eject` leaves it as it is and says so. The generated base it extends is what keeps it in step with the entries. So `eject` takes that base, by entry or by path, only with `--base`; without it, it says what the base does, names the entry's other files to eject instead, and changes nothing:

```console
$ highlevel eject models/Order
error: app/Domains/Sales/Models/Order.php is yours already: Highlevel wrote it once and never writes it again, so your code goes there as it is.
app/Highlevel/Generated/Domains/Sales/Models/Order.php is the generated base it extends, which keeps it in step with the entries. Ejected, it would stop following them: a field renamed or removed later would leave it reaching for a column that is gone.
Pass --base to eject the base all the same. To eject only the other files, name them: highlevel eject database/factories/Domains/Sales/OrderFactory.php.
Nothing was changed.
```

Once a model's files are ejected, `rename` and `remove` note those that name what they change. When a schema change touches the model's table, `plan` and `apply` end with a warning naming them (`ejected_behind` with `--json`).

**Leaving.** `highlevel eject --all` says what leaving would do, and changes nothing; `--all --yes` does it. Every file Highlevel wrote loses its header, and `highlevel/state` goes. The code keeps working. The entries in `highlevel/` stay, and so does `highlevel/native`, which the code loads.

```console
$ highlevel eject --all
This takes all 162 files Highlevel wrote out of its hands: none says it is generated any more, and highlevel/state, which records what was written, goes. The code stays as it is and keeps working. The entries in highlevel/ stay, and so do the bodies in highlevel/native, which the code loads. Pass --yes to go ahead.
Nothing was changed.
```

## `state`

```
highlevel state [--repair]
```

```console
$ highlevel state
  highlevel/state/files.json              hashes of every generated file
  highlevel/state/app.json                intact
  highlevel/state/migrations/000001.json  intact
  highlevel/state/migrations/000002.json  intact
  highlevel/state/schema.json             intact

The schema matches its 2 batch records.
```

Checks the stored state in `highlevel/state/`:

- each state file against its recorded hash;
- `schema.json` against the batch records, by replaying them;
- `app.json` against the entries.

It exits with 1 if the state cannot be trusted. `--repair` rebuilds `schema.json` from the batch records, which are the source of truth.

## `upgrade`

```
highlevel upgrade [--apply] [--with-entries] [--allow-destructive] [--allow-breaking] [--allow-stubs] [--force] [--verbose]
```

Here, a later Highlevel, 0.2.0, in a project that Highlevel 0.1.0 applied and is pinned to:

```console
$ highlevel upgrade
warning: this project is pinned to Highlevel 0.1 (`highlevel` in highlevel/app.json), and this is Highlevel 0.2.0: this one reads it, and leaves writing to Highlevel 0.1 until `highlevel upgrade --apply` moves the pin to 0.2.
shop was last applied with Highlevel 0.1.0, and this is Highlevel 0.2.0.

What arrived after Highlevel 0.1.0:
  0.2.0 (…): …
    - …
  (`highlevel upgrade --verbose` gives each in full.)

What Highlevel 0.2.0 writes differently from the same entries:

Plan for shop (php)

  ~ app/Highlevel/Generated/Domains/Sales/Models/Order.php

0 to create, 1 to update, 0 to delete, 163 unchanged.

Run `highlevel upgrade --apply` to write it, record Highlevel 0.2.0 in highlevel/state/files.json and move the pin in highlevel/app.json from Highlevel 0.1 to 0.2.
```

Moves the project to this version of Highlevel as a step of its own, with what that changes shown first. It reads which Highlevel last wrote the project's state from `files.json` (see [which Highlevel wrote it](#what-highlevel-keeps-in-the-project)), and shows:

- that version and this one;
- what arrived between them, from the changelog in the binary: each version's heading and the headline of each change, which is its bold lead where that is a title of its own (**Go and Rust.**), or else its first sentence, so that a name such as `highlevel conform` comes with what it does. `--verbose` gives each change in full;
- the plan of what this version writes differently from the same entries, file by file, as [`plan`](#plan) shows it, in the language the state was written for; and whether the state is rewritten in this version's format.

It changes nothing. `--apply` writes the plan as `apply` does, under the same consents, and records this version in `files.json`. It stops where `apply` stops, with the same ways on:

```console
$ highlevel upgrade --apply
Applied for shop (php): 1 file updated, 163 unchanged.
Upgraded shop from Highlevel 0.1.0 to 0.2.0.
Pinned this project to Highlevel 0.2, from 0.1 (`highlevel` in highlevel/app.json).
```

A plain `apply` records this version too, but shows nothing first, and writes whatever else has changed in the entries with it; `plan` and `apply` point to `upgrade` when they meet a project an older Highlevel applied (see [which Highlevel wrote it](#what-highlevel-keeps-in-the-project)). In a project pinned to an older Highlevel, only `upgrade --apply` writes.

**The pin.** Each project is pinned to a minor version of Highlevel, as `"highlevel": "0.1"` in `highlevel/app.json`, and only that minor version writes to it: 0.1.0, 0.1.1 and every other 0.1. So a project stays on the Highlevel it was made with until you move it, and two people on one project generate the same code. `new` and `init` write the pin. A project without one, such as one whose `app.json` was written by hand, is pinned by the first command that writes to it, once that command has written, with a line that says so (on standard error beside an answer in JSON):

```console
$ highlevel apply
…
Pinned this project to Highlevel 0.1 (`highlevel` in highlevel/app.json).
```

Another minor version of Highlevel reads the project but does not write to it. Commands that only read run after a warning line; commands that write are refused, naming both versions and the ways on, and change nothing. MCP tools and the console are told the same. Here, Highlevel 0.2.0 in a project pinned to 0.1:

```console
$ highlevel status
warning: this project is pinned to Highlevel 0.1 (`highlevel` in highlevel/app.json), and this is Highlevel 0.2.0: this one reads it, and leaves writing to Highlevel 0.1 until `highlevel upgrade --apply` moves the pin to 0.2.
…
$ highlevel add field Order note:text?
error: this project is pinned to Highlevel 0.1 (`highlevel` in highlevel/app.json), and this is Highlevel 0.2.0: a newer Highlevel does not write to a project pinned to an older one until the pin is moved, so `highlevel add` is left to Highlevel 0.1. Run `highlevel upgrade` to see what Highlevel 0.2.0 writes differently, then `highlevel upgrade --apply` to write it and move the pin to 0.2; or work on this project with Highlevel 0.1: a release's binary, or built from its source, as README.md's Install says. Commands that only read, such as `status`, `check` and `plan`, still run here. Nothing was changed.
```

`upgrade` says that it would move the pin, and `upgrade --apply` moves it, with the rest, and says so:

```console
$ highlevel upgrade
…
Run `highlevel upgrade --apply` to write it, record Highlevel 0.2.0 in highlevel/state/files.json and move the pin in highlevel/app.json from Highlevel 0.1 to 0.2.
$ highlevel upgrade --apply
Applied for shop (php): 1 file updated, 163 unchanged.
Upgraded shop from Highlevel 0.1.2 to 0.2.0.
Pinned this project to Highlevel 0.2, from 0.1 (`highlevel` in highlevel/app.json).
```

Where the code has nothing to upgrade, as when this version applied it last, `upgrade` says so and that `--apply` moves the pin, and `--apply` moves it alone. In a project pinned to a newer Highlevel than this one, every command that writes is refused, `upgrade --apply` too, and says to use that version or later:

```console
$ highlevel apply
error: this project is pinned to Highlevel 0.3 (`highlevel` in highlevel/app.json), and this is Highlevel 0.2.0: an older Highlevel does not write to a project pinned to a newer one, so `highlevel apply` is left to Highlevel 0.3 or later. Install Highlevel 0.3: a release's binary, or built from its source, as README.md's Install says. Commands that only read, such as `status`, `check` and `plan`, still run here. Nothing was changed.
```

`status` and `doctor` show the pin, and `check` refuses one that is not a minor version written as a string, such as `"zero"` or `0.1`.

**Only Highlevel's own changes.** So that the plan holds what the new version writes differently and nothing else, `upgrade` compares the entries with the app as last applied, as [`diff`](#diff) does. When they have changed since, the two would be mixed in one plan, so it refuses, naming the entries that changed, with the ways on:

```console
$ highlevel upgrade
error: 4 entries changed since the last apply stand in the way: the plan would mix their changes with what Highlevel 0.2.0 writes differently.
  ~ pages/Customer.record  (blocks)
  ~ pages/Order.create  (blocks)
  ~ pages/Order.record  (blocks)
  ~ glossary/Order.total
To go on, one of:
  - set the changes aside (with `git stash`, say), upgrade, then bring them back and apply them;
  - upgrade with both, shown together in one plan: `highlevel upgrade --with-entries`;
  - if Highlevel 0.1.0, which applied the entries last, is still installed: apply the changes with it first, then run `highlevel upgrade` again; its plan then holds what Highlevel 0.2.0 writes differently, alone.
Nothing was changed.
```

With `--with-entries`, the plan holds both, and the entries that changed are listed above it.

In a project this version applied last, `upgrade` says there is nothing to upgrade. So it does where nothing has been applied yet, and says to run `plan` and `apply` instead. Both exit with 0. In a project a newer Highlevel applied, it says there is nothing to upgrade to, and `--apply` is refused as every command that writes is there (see [which Highlevel wrote it](#what-highlevel-keeps-in-the-project)).

| Option | Meaning |
| --- | --- |
| `--apply` | Write the plan and record this version, as `apply` does. |
| `--with-entries` | Upgrade although the entries have changed since the last apply: one plan holds both. |
| `--allow-destructive`, `--allow-breaking`, `--allow-stubs`, `--force` | With `--apply`: as for [`apply`](#apply). Where `--apply` stops, its refusal names them in this command's terms: `highlevel upgrade --apply --force`. |
| `--verbose`, `-v` | Each change in the changelog in full; with `--apply`, every file written. |

With `--json` the answer is `plan`'s, or `apply`'s with `--apply`, with `upgrade` beside it: `from`, `to`, `needed`, `changelog` (each version's `version`, `heading`, `about` and `items`, each a `headline` and its `text`), `entries_changed` (as `diff` gives them) and `with_entries`. When it refuses, `ok` is false, and `error` and `help` say why and the ways on.

## `routes`, `openapi`, `registry`

```
highlevel routes
highlevel openapi [--api <version>] [--postman]
highlevel registry [<name>]
```

`routes` lists every API endpoint, the operation behind it and who is allowed to call it:

```console
$ highlevel routes
POST   /api/v1/auth/register         User register     public
POST   /api/v1/auth/login            User login        public
…
GET    /api/v1/customers             Customer list     authenticated
POST   /api/v1/customers             Customer create   role:admin or role:staff
…
```

`openapi` prints the OpenAPI 3.1 document of an API version, as the entries define it now. `apply` writes the same document to `openapi/<version>.json`.

With `--postman` it prints a Postman collection (v2.1) made from that document instead, so the two never disagree: a folder for each model, each request with its path, query and body filled in from the document's examples, and a `baseUrl` variable, `http://localhost:8000` until you set it. Requests that need a token use the collection's `token` variable, and the login and registration requests set it from their answer, so in Postman, after **Import**, you sign in once and every request after it is signed in.

```console
$ highlevel openapi --postman > shop.postman_collection.json
```

`registry` lists what the app is made of, by kind. Without a name it prints every registry and its size:

```console
$ highlevel registry
models         5
observers      1
policies       5
events         1
listeners      1
jobs           2
commands       1
notifications  2
services       2
actions        4
middleware     3
requests       9
resources      5
controllers    5
routes         30
schedules      2

List one with `highlevel registry <name>`.
```

With a name it lists that registry's entries, the domain each is filed under, and, once applied, the file generated from it:

```console
$ highlevel registry listeners
SendReceiptOnOrderCreated  Sales  OrderCreated -> job SendReceipt, async
    app/Domains/Sales/Listeners/SendReceiptOnOrderCreated.php
```

With `--json` each entry is given exactly as `app.json` holds it.

## What Highlevel keeps in the project

| File | Content |
| --- | --- |
| `highlevel/**/*.json` | The entries: the app, as JSON. Written by people, `highlevel add`, the console, or agents. |
| `highlevel/native/` | Native function bodies and stubs. Written by people. |
| `highlevel/skills/spec.md` | The entry reference, [`spec.md`](spec.md), for people and agents. |
| `highlevel/state/app.json` | The app manifest: the entries as of the last apply, with defaults filled in and everything that follows from them worked out. It is a set of registries (models, observers, policies, events, listeners, jobs, commands, notifications, services, actions, middleware, requests, resources, controllers, routes, schedules). It names no language, and it is the only thing a code generator reads. |
| `highlevel/state/files.json` | Every generated file, with the hash of its content and the registry entry it was written from. A file whose content no longer matches has escaped (was edited by hand). A file that is yours once written is marked `owned`, and its hash is that of what Highlevel first wrote, so an untouched one can be told from one you changed. Ejected files are listed apart, with the hash of what Highlevel last generated for them. |
| `highlevel/state/schema.json` | The database schema as of the last apply: connections, tables, columns. It names no language, and it can always be rebuilt from the batch records. |
| `highlevel/state/migrations/000001.json` | One record per batch of schema changes, written once. Each language's code generator turns a record into migrations for that language's migrator, one file per database connection. |

All of it belongs in version control. Everything in `state/` is written by the tool; a hand edit there is flagged like any other escaped file.

**Which Highlevel wrote it.** `files.json` records the version of Highlevel that last wrote the state, as `tool_version`, and the format the state is in, as `state_format`. The format is a number of its own, not a version: it goes up only when the state changes in a way an older Highlevel could not read. Most new versions keep the format, so a project another person applied with a newer Highlevel can still be read with yours. A state that records no format is read as format 0, which the next apply rewrites in this version's format, format 1. Beside the state, the entries pin the project to a minor version of Highlevel, and no other minor version writes to it (see [the pin](#upgrade)).

A state in a format newer than this Highlevel reads is refused by every command, which names both versions and how to get the newer one, and writes nothing:

```console
error: highlevel/state was written by Highlevel 0.3.0 in state format 2, and this is Highlevel 0.1.0, which reads state format 1 and older: it cannot tell what that state holds. Use Highlevel 0.3.0 or later in this project. Install Highlevel 0.3.0: a release's binary, or built from its source, as README.md's Install says. Nothing was changed.
```

A state a newer Highlevel wrote in a format this one reads is read, not written. Commands that only read, such as `check`, `status`, `doctor`, `plan`, `diff`, `routes`, `openapi`, `try`, `fn test` and `page data`, run after a warning line. Commands that write, to the entries or to the app, such as `apply`, `add`, `change`, `remove`, `rename`, `write`, `eject`, `upgrade --apply`, `state --repair`, `dev` and the console, are refused: what an older Highlevel writes would go over what the newer one wrote.

```console
$ highlevel status
warning: highlevel/state was written by Highlevel 0.1.1, and this is Highlevel 0.1.0: this one reads it, and leaves writing to Highlevel 0.1.1 or later.
…
$ highlevel add field Order note:text?
error: highlevel/state was written by Highlevel 0.1.1, and this is Highlevel 0.1.0: an older Highlevel does not write over what a newer one wrote, so `highlevel add` is left to Highlevel 0.1.1 or later. Install Highlevel 0.1.1: a release's binary, or built from its source, as README.md's Install says. Commands that only read, such as `status`, `check` and `plan`, still run here. Nothing was changed.
```

A state an older Highlevel wrote is read as it is. `plan` says that its plan holds what this version writes differently beside any changes to the entries, and names [`highlevel upgrade`](#upgrade), which shows that on its own first. In a project with no pin, `apply` still works; the one apply that moves the project says what it did, once:

```console
$ highlevel plan
…
Note: shop was last applied with Highlevel 0.1.0, so this plan holds what Highlevel 0.2.0 writes differently from the same entries, beside any changes to them. To see what Highlevel 0.2.0 writes differently on its own first, run `highlevel upgrade`.
$ highlevel apply
…
Note: shop was last applied with Highlevel 0.1.0: this apply also wrote what Highlevel 0.2.0 writes differently from the same entries. Next time you move to a newer Highlevel, `highlevel upgrade` shows that first, on its own.
```

With `--json`, `plan` gives the older version as `applied_with`, and `state_from` where the state is in an older format.

## Migrations

Highlevel writes a migration for each batch of schema changes, and the framework's migrator runs it. Each is named with a fixed date and the batch's number:

- `2026_01_01_000001_highlevel_batch_1`, `2026_01_01_000002_highlevel_batch_2` and so on, one for each batch;
- with the connection's name after it, for a second connection: `2026_01_01_000003_highlevel_batch_3_analytics`;
- `2026_01_01_000000_highlevel_notifications`, for the table of notifications kept in the app.

These names are the files' names in PHP and Rust, and the names the migrations are recorded under in every language. In Go the files are `database/migrations/highlevel_batch_1.go` and so on, listed in the order they run in `migrations.Highlevel`.

The fixed date keeps them in batch order, and the same in every app. Laravel runs the migrations it has not run yet in the order of their names. So, in PHP:

- On a database you migrate as you go, each batch runs once, after the migrations of yours that ran before it.
- On a fresh database, such as in CI or a test, every Highlevel migration runs after Laravel's own (`0001_01_01_…`) and before any migration of yours dated after 1 January 2026, whenever each was written.

So a migration of yours should not change a table Highlevel makes: on a fresh database it runs after every Highlevel batch, its renames and drops included, and may not find what it changes. Make such changes in the entries.
