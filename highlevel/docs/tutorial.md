# Your first app, in ten minutes

This page builds a small shop: customers, orders, who may do what, an API, the pages, an action that pays an order, and a test for that action. Every command is typed in a terminal, and each block shows what it prints, trimmed where it says `…`.

You need the `highlevel` binary (see [Install](../README.md#install)), PHP 8.3 or later, Composer, Node.js and pnpm (`npm install -g pnpm`), which the starter kit's `shadcn add` installs packages with. `highlevel doctor` checks them for you.

The page is written for PHP. Go and Rust take the same entries and the same commands; where one differs, a note **In Go or Rust** says how. They need Go or Rust in place of PHP and Composer ([what you need](go-and-rust.md#what-you-need)).

This page is a test as well: `cargo test --test tutorial` runs its commands in a temporary folder and checks what they print. How it reads the page is at the end.

It makes the app first, so that the app runs as you go. To describe an app before making it, with nothing installed but Highlevel, start with `highlevel console` or `highlevel init` in an empty folder instead: see [two ways to start](start.md#two-ways-to-start).

## 1. Make the app

<!-- test: new -->
```console
$ mkdir shop && cd shop
$ highlevel new
Making the app in this folder: the starter kit is made in .highlevel-new/, then its files are moved up into the folder.

==> composer create-project --no-interaction --stability=dev laravel/react-starter-kit shop
…
```

`new` makes a Laravel app from the shadcn starter kit (php-react) in the folder it is run in, installs its packages, adds a `highlevel/` folder with an API and the pages turned on, adds Laravel Sanctum for the API's tokens, generates the code, gives the app its key, makes the database and builds the pages. Each step prints its command and that command's output as it runs. It takes a few minutes, most of them Composer and npm.

If a step fails, fix the cause and run `highlevel new` again: it carries on from the step that failed.

To work offline, or from your own fork of the kit, give a copy of it: `highlevel new --from ~/code/laravel-starter-kits/php-react`.

**In Go or Rust:** run `highlevel new --lang go`, or `--lang rust`. It makes the app with the Laravel installer, or from a copy of the go-react or rust-react kit given with `--from`. It sets the SQLite database in `.env`, in place of the kit's PostgreSQL one, before it runs the migrations. [The same app in Go or Rust](go-and-rust.md#making-the-app) shows a whole run.

## 2. Describe the data

A model is a table and an Eloquent class. A field is `name:type`, then any rules, then an optional default. Quote a field that has brackets, since the shell reads them.

<!-- test: run -->
```console
$ highlevel add model Customer name:text email:email:unique
Added model Customer
  highlevel/models/Customer.json
$ highlevel add model Order number:text:unique 'total:money:min(0)' 'status:enum(draft,paid)=draft' customer:Customer
Added model Order
  highlevel/models/Order.json
```

`customer:Customer` is a relation: a capitalised type names another model. What `add` wrote is plain JSON, and you can edit it by hand:

<!-- test: run -->
```console
$ cat highlevel/models/Order.json
{
  "kind": "model",
  "name": "Order",
  "fields": [
    {"name": "number", "type": "text", "unique": true},
    {"name": "total", "type": "money", "min": 0},
    {"name": "status", "type": "enum", "values": ["draft", "paid"], "default": "draft"},
    {"name": "customer", "type": "belongs_to", "model": "Customer"}
  ]
}
```

A mistake is refused, with where it is and a fix, and nothing is written:

<!-- test: run exit=1 -->
```console
$ highlevel add field Order note:txt
error[type]: unknown type `txt`
  --> highlevel/models/Order.json: Order: fields.note
  = help: did you mean `text`? types: integer, decimal, money, text, longtext, boolean, date, datetime, email, richtext, tags, keyvalue, file, image, enum, belongs_to, has_many

1 problem found. Nothing was changed.
```

## 3. Say who may do what

Access is denied unless a policy allows it. A rule names the operations, then who: `public`, `authenticated`, `role:<name>` or `owner:<field>`.

<!-- test: run -->
```console
$ highlevel add policy Customer list,show=authenticated create,update,delete=role:admin
Added policy for Customer: list, show, create, update, delete
  highlevel/policies/CustomerPolicy.json
$ highlevel add policy Order list,show,create,update=authenticated delete=role:admin
Added policy for Order: list, show, create, update, delete
  highlevel/policies/OrderPolicy.json
```

## 4. Put the models in the API

A resource is what the API answers with; the requests are what it accepts. `add resource` writes both, and the controller that serves them.

<!-- test: run -->
```console
$ highlevel add resource Customer
Added CustomerController, CustomerResource and their requests in api v1
  highlevel/requests/v1/StoreCustomerRequest.json
  highlevel/requests/v1/UpdateCustomerRequest.json
  highlevel/resources/v1/CustomerResource.json
  highlevel/controllers/v1/CustomerController.json
$ highlevel add resource Order
Added OrderController, OrderResource and their requests in api v1
…
$ highlevel check
The app is valid: 2 models, 2 API controllers, 0 jobs, 0 schedules, 0 native functions, pages for 2 models.
```

## 5. Try a request before any code exists

`try` is a dry run: it plays a request in memory, on sample records, and shows each check and step. Nothing is written, sent or queued, and no PHP runs.

<!-- test: run -->
```console
$ highlevel try GET /api/v1/orders --as guest
401 GET /api/v1/orders   as nobody signed in

  ✗ Signed in
      401 no token is sent
…
$ highlevel try POST /api/v1/orders --data '{"number": "A-9", "total": -5, "customer_id": 1}'
422 POST /api/v1/orders   as Ada Lovelace (admin)
  with {"number":"A-9","total":-5,"customer_id":1}

  ✓ Signed in
      Ada Lovelace (admin) is signed in
  ✓ Allowed
      as a signed-in user
  ✗ Checks what is sent
      422 The total field must be at least 0.
…
A dry run: nothing was written, sent or queued.
```

Without `--as`, the request is sent as the first sample user the policy lets in. Ada Lovelace is the sample admin.

## 6. Plan, then apply

`plan` shows what `apply` would write, and changes nothing. `+` is a new file, `~` a changed one. The schema changes and the API changes are listed apart.

<!-- test: run -->
```console
$ highlevel plan
Plan for shop (php)

  + app/Highlevel/Generated/Http/Requests/Api/V1/StoreCustomerRequest.php
…
  + app/Models/Order.php   (yours from now on)
…
Schema, batch 1 (`php artisan migrate` runs it):
  add column users.role
  create table customers
  create table orders
…
44 to create, 12 to update, 0 to delete, 27 unchanged.
$ highlevel apply
Applied for shop (php): 44 files created, 12 updated, 27 unchanged.
Schema, batch 1: add column users.role; create table customers; create table orders.
API: 12 changes.
…
Next: Run `php artisan migrate` to apply the schema changes.
```

A file marked `yours from now on`, such as `app/Models/Order.php`, is written once and then left to you: put your own code there. Files under `app/Highlevel/Generated/` are rewritten on every apply; edit them and `apply` stops until you say what to do.

**In Go or Rust:** the plan says `Plan for shop (go)`, and its files are the language's own: yours is `models/order.go` in Go (`src/models/order.rs` in Rust), beside the generated `order_gen.go` (`order_gen.rs`). `apply` asks for `go run . migrate` (`cargo run -- migrate`) in place of `php artisan migrate`.

## 7. Check what the app still needs

`doctor` lists what the app needs around the generated code: packages, settings in `.env`, Laravel Sanctum for the API's tokens, the migrations. Each line is done (`✓`), to do (`✗`, with the exact command or line), or not checked (`?`, with why). It changes nothing, and it exits with 1 while something is still to do.

<!-- test: run exit=any lines=1 -->
```console
$ highlevel doctor
shop (php)
…
```

Do what it lists, then run it again. [`start.md`](start.md#doctor) shows a full answer.

## 8. Run it

<!-- test: skip, it needs the app that `new` made, and runs until it is stopped -->
```console
$ highlevel dev
dev   | App      http://127.0.0.1:8000
dev   | Console  http://127.0.0.1:7878/
dev   | Changes under highlevel/ are applied as they are made. Press Ctrl-C to stop.
```

`dev` runs the app, a queue worker and the scheduler, and serves the console. Each time an entry changes, it applies and migrates. Open the app, register, and the Customers and Orders pages are in the sidebar. The console, at the second address, draws the same app: a lane for each model, its table, its forms and its policy.

Leave it running, and carry on in a second terminal. A user who registers has no role, and the policies of step 3 let only admins add a customer. Give yourself the role `admin`, with the email you registered with:

<!-- test: skip, it needs the app that `new` made, with a user registered in it -->
```console
$ php artisan highlevel:user you@example.com --role=admin
The user you@example.com now has the role admin.
```

Every app has this command. Given an email nobody has, it makes the user, with a password made at random that it shows once. [Users and roles](users-and-roles.md) has the rest, in each language.

**In Go or Rust:** `highlevel dev` runs PHP apps only. Run `npm run dev` for the app, a queue worker and Vite, and `highlevel console` in a second terminal for the console. Changes are not applied as you make them: run `highlevel apply` after each, and the migrations when it says so. The pages have no sign-up, so make your user, an admin, before you sign in: `go run . highlevel:user you@example.com --role=admin` (`cargo run -- highlevel:user …` in Rust). It shows the password it made.

## 9. A page of your own

Each model of the API has a list, a form and a record page. A page of your own is made of blocks: here, the revenue of the last 30 days and a chart of orders by status.

<!-- test: run -->
```console
$ highlevel add page Overview --icon LayoutDashboard --range 30d
Added page Overview
  highlevel/pages/Overview.json
$ highlevel add block Overview stat model=Order measure=sum:total format=money label=Revenue range=page compare=true
Added block revenue (stat) on Overview, at the end
  highlevel/pages/Overview.json
$ highlevel add block Overview chart title='Orders by day' model=Order x=created_at series=status range=page
Added block orders_by_day (chart) on Overview, at the end
  highlevel/pages/Overview.json
$ highlevel page data Overview --as guest
Overview at /overview, as nobody signed in, over 30d
  The page does not open: nobody signed in is not a signed-in user.
```

`page data` is a dry run of a page: what each block would read, on made-up records, for a given user. Without `--as` it opens the page as the first user it lets in.

## 10. An action, with steps

An action is a function made of steps. Each step does one thing: here, refuse unless the order is a draft, change it, and give it back. An endpoint serves the action at `POST /api/v1/orders/{id}/pay`, for admins.

<!-- test: run -->
```console
$ highlevel add action PayOrder --param order:Order --returns Order \
    --do '{"fail": "Only a draft can be paid.", "status": 409, "when": {"call": "is.not", "args": [{"call": "is.equal", "args": ["$order.status", "draft"]}]}}' \
    --do '{"update": "$order", "set": {"status": "paid"}}' \
    --do '{"return": "$order"}'
Added action PayOrder
  highlevel/actions/PayOrder.json
$ highlevel add endpoint Order pay PayOrder --allow role:admin
Added endpoint pay on OrderController, allowed to role:admin
  highlevel/controllers/v1/OrderController.json
  highlevel/policies/OrderPolicy.json
$ highlevel try POST /api/v1/orders/1/pay
200 POST /api/v1/orders/1/pay   as Ada Lovelace (admin)

  ✓ Signed in
      Ada Lovelace (admin) is signed in
  ✓ Finds the order
      Order #1 (A-1001)
  ✓ Allowed
      as an admin
  PayOrder(Order #1 (A-1001))
    – refuse “Only a draft can be paid.” (409), only if order.status ≠ “draft”
        skipped: order.status ≠ “draft” is not so
    ✓ change order: status = “paid”
        Order #1 (A-1001): status “draft” → “paid”
    ✓ give back order
        gives back Order #1 (A-1001)
…
$ highlevel try POST /api/v1/orders/1/pay --as 2
403 POST /api/v1/orders/1/pay   as Grace Hopper
…
  ✗ Allowed
      403 Grace Hopper is not an admin
```

The action's writes are one database transaction: if a later step fails, the change is rolled back.

## 11. A test for the action

A test gives the action its arguments and the records to start from, and says what it expects: what it gives back, or the message it refuses with. Tests run as dry runs, in milliseconds, with nothing but the binary, so they also run in CI.

<!-- test: run -->
```console
$ highlevel add test PayOrder 'a draft is paid' --given '{"order": 1}' --records '{"Order": [{"id": 1, "status": "draft"}]}' --returns '{"status": "paid"}'
Added test “a draft is paid” of PayOrder
  highlevel/actions/PayOrder.json
$ highlevel add test PayOrder 'a paid order is refused' --given '{"order": 1}' --records '{"Order": [{"id": 1, "status": "paid"}]}' --fails 'Only a draft can be paid.' --status 409
Added test “a paid order is refused” of PayOrder
  highlevel/actions/PayOrder.json
$ highlevel fn test
PayOrder
  ✓ a draft is paid
  ✓ a paid order is refused

2 passed.
```

`highlevel fn test` exits with 1 when a test fails. Change the message in the action's `fail` step and run it again to see one fail.

Under `dev`, your changes are applied as you make them. Without it, apply them yourself:

<!-- test: run -->
```console
$ highlevel apply
Applied for shop (php): 6 files created, 14 updated, 68 unchanged.
API: 1 change.
…
```

`apply` also writes each test as a PHPUnit test of the generated code, in `tests/Feature/Highlevel/Actions/PayOrderTest.php`, with every endpoint's and page's own tests beside it:

<!-- test: skip, it needs the app that `new` made -->
```console
$ php artisan test tests/Feature/Highlevel
```

**In Go or Rust:** no tests are written into the app. `highlevel conform --lang go` (or `--lang rust`) plays the same dry runs against the app running, and holds each answer to them ([conformance](conformance.md)).

## Where to go next

- [`change.md`](change.md): every way to change the entries, and what `plan` and `apply` do.
- [`run.md`](run.md): `dev`, `try`, the tests of actions, and schedules.
- [`pages.md`](pages.md): the pages, their blocks, and how they look.
- [`console.md`](console.md): the same app, composed in the browser.
- [`go-and-rust.md`](go-and-rust.md): the same app in Go or Rust.
- [`spec.md`](spec.md): every kind of entry, every step and every standard function.

## How this page is tested

`tests/tutorial.rs` reads this page and runs it in a temporary folder:

- It runs every `console` block that follows a `<!-- test: run -->` comment. Each line that starts with `$ ` is a command, run with `sh` (a line that ends with `\` goes on to the next). The lines under it are what the command prints.
- Each printed line shown here must appear in what the command prints, in the same order. A line `…` stands for lines left out.
- A command must exit with 0, unless the comment says `exit=1` (or `exit=any`). `lines=1` checks only the first line shown under each command.
- The `<!-- test: new -->` block is played as `highlevel init`, `highlevel add api v1`, `highlevel add ui` and `highlevel apply` in a folder named `shop` that holds an empty `artisan` file, standing for the Laravel app: that is what `new` leaves in `highlevel/`, without the network. A `<!-- test: skip, … -->` block is not run, and says why.
- Every `console` block on the page must have one of these comments, so a command cannot be added here without being tested or said not to be.
