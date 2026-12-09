# Pages: `ui`, `page`, `components`

The app's own web pages, drawn on top of the [shadcn Laravel starter kit](https://github.com/shadcn/laravel-starter-kits): Laravel, Inertia, React, TypeScript, Tailwind and shadcn/ui, in PHP (php-react), Go (go-react) or Rust (rust-react).

- [Turning the pages on](#turning-the-pages-on): `add ui`, and the pages each model gets.
- [Pages made of components](#pages-made-of-components): `components`, page entries, `page list`, `page show`.
- [`page data`](#page-data): a dry run of a page, and the tests `apply` writes from it.
- [`change block`](#change-block): set a block's props, or move it.
- [Design tokens](#design-tokens): `ui show`, `ui token`, `ui import`, `ui export`.
- [Navigation, light and dark, shape, brand](#navigation-light-and-dark-shape-brand): `ui nav`, `ui appearance`, `ui shape`, `ui brand`.
- [Icons](#icons): `ui icon`; what marks a model, an endpoint, a value, a domain and a notification; icons of your own.
- [What `apply` changes in the kit](#what-apply-changes-in-the-kit).

## Turning the pages on

```
highlevel add ui
```

```console
$ highlevel add ui
Added the pages
  highlevel/ui.json
Run `highlevel plan` to see what it changes.
```

`highlevel new` makes the app from the kit and turns the pages on (see [starting](start.md#new)). By hand, as the kit's README makes the app:

```
laravel new shop --react
cd shop && npx shadcn add shadcn/laravel-starter-kits/php-react
highlevel init
highlevel add ui
highlevel apply && npm run build
```

`add ui` also gives the brand the app's name, in words (`Shop` for `shop`), where a new Laravel app's `APP_NAME` would say `Laravel`; [`ui brand`](#navigation-light-and-dark-shape-brand) changes it.

In a folder without the kit (no `resources/js/app.tsx`), `add ui` still turns the pages on. It says that `apply` would write pages nothing shows, and how to make the app from the kit. In a kit without the UI SDK's components, it gives the `npx shadcn add` command that adds them. `highlevel doctor` checks both again.

Each model with a controller in the API gets three pages in the kit's navigation, signed in, beside the kit's own Dashboard and Settings. Each is made of blocks ([below](#pages-made-of-components)). Until it is given others, it has these:

| Page | What it is |
| --- | --- |
| `/orders` (`Order.list`) | a header with the endpoints that work on the whole list as buttons, and a table: the resource's fields as columns, search, the filters and sorts the API allows, pages. A relation the resource shows by its id (`customer.id`) is shown by what its record is called, as its picker names it, linked to that record's page where the user may open it, and a yes or no as a tick |
| `/orders/create` (`Order.create`) | a header and the form of the create request, with the control each type calls for; a relation is a picker that searches the records it can point to |
| `/orders/{id}` (`Order.record`) | a header with the record's endpoints as buttons (a dialog when they take input) and delete; the form of the update request beside the record's details; a table for each list of records that belong to it |

**What they are made of.** The pages use the API's own parts: its form requests, its resource and its policies. In PHP they go through a web controller of their own (`app/Http/Controllers/Web/`, under its domain when it has one) and the routes in `routes/highlevel/web.php`. What the policy does not allow is not shown. An endpoint that refuses says why in the kit's toast.

The pages are ordinary TypeScript in `resources/js/pages/highlevel/` and `resources/js/components/highlevel/`, formatted and linted as the kit's own are. In PHP they reach the controllers through Wayfinder.

**React first.** The kit's Vue and Svelte versions are planned. Until then another kit is refused:

```console
$ highlevel check
error[ui]: pages are not generated for the vue kit yet
  --> highlevel/ui.json: kit
  = help: kits: react
```

The `prefix` in `ui.json` may not be a path the kit serves itself (`dashboard`, `settings`, `login`, `register`, `user`, `api` and the rest). Without a prefix, a model's path may not be one either.

## Pages made of components

```
highlevel components [name]
highlevel page list
highlevel page show <Page>
```

```console
$ highlevel components chart
chart: Records counted or summed by date or by a field: bars, a line, an area, or one bar split into its shares.
  title        text      A heading above it. (required)
  model        model     The model whose records it reads. On a model's own pages, that model.
  kind         choice    How it is drawn. `share`: one bar split into parts, for a whole of six parts or fewer. (default bar; bar | line | area | share)
  x            field     What it is broken down by: a date field, by day, week or month; or an enum, a yes/no or a relation. (required)
  measure      measure   count, or sum, avg, min or max of a number field: `sum:total`. (default count)
…
```

A page is a list of blocks. A block is a component and its props: `{"type": "stat", "model": "Order", "measure": "sum:total", "label": "Revenue"}`. `highlevel components` lists the components; with a name, it gives each prop with its type, whether it is required, its default and its choices.

| | Components |
| --- | --- |
| Layout | `header` (the title, a line under it, buttons), `text`, `callout` (a note, with an icon for its tone), `grid` (1 to 4 columns; a block's `span` takes more than one), `section` (blocks under a heading), `tabs`, `divider` |
| Data | `stat`, `progress`, `chart`, `table`, `list`, `timeline`, `kanban` (each described below) |
| A record, and input | `details` (the fields of a record's page), `form` (creates a record, or changes the record of the page, through the model's request), `action` (an endpoint, with its input as a form) |
| Your own | `custom`: a React component of your own, in `resources/js/components/custom/`, written once as a stub and then yours. It is given the block's `props`. |

The data components:

- `stat`: a count, or a sum, average, least or most of a field. `compare` gives the change from the range before, `trend` a sparkline.
- `progress`: a number against a `target`, as a meter.
- `chart`: `bar`, `line`, `area`, or `share` (one bar split into its parts). By date (by day, week or month) or by a field; `series` splits it.
- `table`: columns, search, filters, sorts and pages.
- `list` and `timeline`: a few records, or records along their dates.
- `kanban`: a column for each value of an enum. A card moves between columns when the user may update the record.

**What a data block reads.** It reads the records of its `model` (on a model's own page, that model) that meet its `where`, written as a step's: `{"status": {"in": ["paid", "shipped"]}}`. On a record's page, `$record` is that record. Its `range` (`7d`, `30d`, `90d`, `12m`, `all`, and the others `components` lists) is over its `date` field; `page` follows the control above a page that has a `range`. Fields are named as the model has them, or through a relation: `customer.name`.

**A relation links to its record.** A column, a line or a detail that shows a `belongs_to` relation by what its record is called (`customer.name`, or `customer` alone) links to that record's page, when its model has one and the user may open it, as the policy's `view` says (`show` in the policy's entry). Each row is sent with `_links`, a link or nothing for each relation so shown: `{"customer": "/customers/7"}`. The policy is asked on the records the rows already load, so it costs no query of its own, and a link the user could not follow is never sent. A download keeps the id.

**Server components.** Every block that reads records is read on the server, under the model's policy. In PHP it is a method of its page's web controller: the records it is about, as an Eloquent query, given to `App\Highlevel\Blocks`. A block the user may not list is not drawn. The page paints at once with its blocks' links and forms, and what they read comes after, as a deferred prop.

The endpoints behind the blocks follow from them, and none is written by hand:

- a table searched, sorted or paged, and a page whose range changes, ask `GET <page>/data/{block}`;
- a card moved on a board goes through `PATCH <page>/move/{block}`, checked against the policy's `update`;
- a relation's picker asks `GET _options/{model}`.

**A page of its own** is a `page` entry with a name:

```json
{
  "kind": "page",
  "name": "Overview",
  "icon": "LayoutDashboard",
  "range": "30d",
  "blocks": [
    {"type": "header", "description": "How the shop is doing."},
    {"type": "grid", "columns": 4, "blocks": [
      {"type": "stat", "id": "revenue", "label": "Revenue", "model": "Order", "measure": "sum:total", "format": "money", "range": "page", "compare": true, "trend": true}
    ]},
    {"type": "chart", "title": "Orders by day", "model": "Order", "x": "created_at", "series": "status", "range": "page"}
  ]
}
```

It is at `/overview` unless `path` says otherwise. It opens for signed-in users unless `allow` says who, as a policy writes it, and is in the sidebar unless `nav` is `false`.

**A page open to anyone** has `"allow": ["public"]`: a visitor opens it without signing in, and so does a user who is signed in. The example's `Catalog` is one:

```json
{
  "kind": "page",
  "name": "Catalog",
  "path": "catalog",
  "icon": "Store",
  "allow": ["public"],
  "blocks": [
    {"type": "header", "description": "What the shop sells. Anyone can look; sign in to order."},
    {"type": "table", "id": "range", "title": "The range", "model": "Product", "columns": ["name", "labels"], "filters": ["labels"], "sort": "name"}
  ]
}
```

- **It has a layout of its own**, served outside the signed-in pages: the app's mark and name, the pages open to anyone (the ones whose `nav` is not `false`), the light/dark button, and the way in: **Log in** for a visitor, **Dashboard** for a user signed in. It is not in the app's sidebar.
- **Each block reads what its model's policy lets a guest read.** Products are shown to everyone once `ProductPolicy` says `"list": ["public"]`. A block of a model that only signed-in users may list is left out for a visitor, and drawn for a user who may list it. The page opens nothing up by itself: the policies decide, as they do for the API.
- **It only shows.** `check` refuses on it what needs someone signed in: a `form` or an `action` block, a header button that makes or changes a record (a link goes anywhere: `{"label": "Sign in", "to": "/login"}`), a table's `actions`, `bulk`, `import` and editable columns, a kanban's `movable`, and a condition that reads `auth.user()`. A filter by a relation chooses from the related records, so anyone must be let to list those too.

```console
$ highlevel page data Catalog --block orders
Catalog at /catalog, as nobody signed in

  stat orders Orders placed (Order)
    hidden: nobody signed in may not list Order: it is for a signed-in user
```

**A model's page** is changed by an entry that names it, `{"kind": "page", "resource": "Order", "view": "list", "blocks": […]}`, beside the model (`highlevel/domains/sales/pages/Order.list.json`). Without one, it has its default blocks. A block without an `id` is known by its type, and the next of the same type by `_2`, `_3`: `grid`, `grid_2`.

```console
$ highlevel page list
  PageView.list          /page-views                2 blocks, 1 reading records  (default)
…
  Order.list             /orders                    6 blocks, 4 reading records  (written)
  Order.create           /orders/create             2 blocks, 0 reading records  (default)
  Order.record           /orders/{record}           5 blocks, 1 reading records  (default)
…
  Catalog                /catalog                   5 blocks, 3 reading records  (written)
  Overview               /overview                  15 blocks, 10 reading records  (written)
```

| Command | Does |
| --- | --- |
| `components [name]` | the components, by group; with a name, its props |
| `page list` | every page: each model's three and the custom ones, with its address, its blocks, how many of them read records, and whether they are written or the defaults |
| `page show <Page>` | a page and its blocks, with every id, and under each block its props with every default filled in, written as `change block` takes them (`range=page  compare=true  where='{…}'`) |
| `page data <Page>` | what each block would read ([below](#page-data)) |
| `add page`, `add block`, `change block`, `remove page`, `remove block` | change a page, block by block; see [changing the app](change.md) and [`change block`](#change-block) |

```console
$ highlevel page show Overview
Overview at /overview
  for authenticated
  header     header         Overview
             description="How the shop is doing: what was sold, what is waiting, and who is buying."
             buttons='[]'
  grid       grid           
             columns=4
    stat       revenue        Revenue of Order  [reads records]
               format=money  measure=sum:total  range=page  date=created_at  poll=null
               where='{"status":{"in":["paid","shipped"]}}'  compare=true  trend=true  up=good
…
```

A block is checked as it is added, with the prop it still needs:

```console
$ highlevel add block Reports stat model=Order measure=count
error[page]: a stat needs `label`
  --> highlevel/pages/Reports.json: Reports: blocks.stat
  = help: `label`: What the number is, in a few words.

1 problem found. Nothing was changed.
```

## `page data`

```
highlevel page data <Page> [--block <id>] [--as <who>] [--record <id>] [--query <json>] [--range <range>] [--records <json>] [--now <moment>]
```

```console
$ highlevel page data Overview --block revenue --now 2026-03-14
Overview at /overview, as Ada Lovelace (admin), over 30d

  stat revenue Revenue (Order)
    6364.4 over 30d, 4923.33 the range before, trend 352.54 0 272.06 1095.46 22.49 0 402.42 8.27 …
```

A dry run of a page. The blocks are read as the generated controller reads them: the page's `allow`, each block's policy, its `where`, its range, and what it computes, in the shapes the page receives. Nothing is touched and no PHP is run.

The records are made up: about a hundred of every model, twice that of one that belongs to another. They are made over the past year, most of them lately, each after what it belongs to. Or `--records` gives them:

```
highlevel page data Overview --range 90d
highlevel page data Order.record --record 3 --as staff
highlevel page data Order.list --query '{"records": {"search": "ada", "filter": {"status": ["paid"]}, "sort": "-total", "page": 2}}'
highlevel page data Overview --block revenue --now 2026-03-14 --records '{"Order": [{"id": 1, "total": 120, "status": "paid"}]}'
```

`--as` opens it as `guest`, a user's id or a role such as `staff`; left out, the first user it lets in. `--record` is the record of a record's page (left out, the first). `--query` is what blocks are asked, by id. A page or block the user may not see says why:

```console
$ highlevel page data Overview --as guest
Overview at /overview, as nobody signed in, over 30d
  The page does not open: nobody signed in is not a signed-in user.
```

**The tests `apply` writes from it.** In PHP, `apply` writes each page as a PHPUnit test of the generated app, in `tests/Feature/Highlevel/Pages/{Page}Test.php` (`Order.list` is `OrderListTest`), held to (asserted against) this dry run. It starts from a smaller sample: eight of every model, sixteen of one that belongs to another, at the moment tests are played (2026-01-15 09:00). It checks:

- that a guest is answered 401 by the page and by each of its blocks; or, for a page open to anyone, that a guest opens it and reads from each block what the dry run reads for a guest;
- that each user of the sample opens the page, drawn by the page's component, or is refused it and its blocks (403), as the dry run says;
- for each user it opens for, that the record a record's page shows, and what each block reads, are what the dry run shows and reads; a block hidden from the user reads nothing.

Each table is then read each way it can be, by the first user it is shown to:

- each column it sorts by, both ways;
- a search in its own columns, and one through a relation;
- each filter, with a value taken from the records so that it narrows the rows without emptying them (a date filter both as a range and as one day);
- each view and each grouping, and a second page.

Each read holds the records the dry run holds, in its order, and how many there are, with how many each value of a filter has, and each group's count and sums. A page is asked for as the browser asks for it once the app is loaded (with `X-Inertia`), so what is checked is what the page is given, not its HTML. A Go or Rust app is held to the same dry runs by [`conform`](conformance.md).

## `change block`

```
highlevel change block <Page> <id> [prop=value…]
highlevel change block <Page> <id> --before <id> | --into <id> [--tab <label>] | --last
```

```console
$ highlevel change block Overview revenue range=90d
Changed range of block revenue on Overview
  highlevel/pages/Overview.json
Run `highlevel plan` to see what it changes.
```

Sets props of a block on a page. A value is read as JSON when it is JSON (`compare=true`, `columns='["number","total"]'`) and as text otherwise. `prop=null` takes a prop out, and the block does what its component does without it. A block keeps its type: remove it and add another. The ids are those `page show` gives.

Given no props, it moves the block: `--before <id>`, `--into <id>` (with `--tab <label>` for a tabs block), or `--last` for the end of the page, or of `--into`. A block cannot go into itself.

A model's page with no entry of its own is written out from its default blocks first, then changed.

## Design tokens

```
highlevel ui show
highlevel ui token <name> <value> [--mode light|dark|theme]
highlevel ui token <name> --reset [--mode …]
highlevel ui import <file|-> [--merge]
highlevel ui import --theme '<json>'
highlevel ui export
```

```console
$ highlevel ui show
Pages for the react starter kit, drawn from API v1, served at /…
  PageView       /page-views              table, new
  Customer       /customers               table, new, record (edit)
  Order          /orders                  table, new, record (edit)
…
Navigation: a sidebar, inset, that closes to its icons, a heading for each domain.
Appearance: light and dark, starting as the visitor's system is, with a light/dark button in the top bar.
Brand: the kit's mark on a tile, beside the app's name.
Shape: corners of 0.5rem, the kit's spacing, the kit's shadows.

Design tokens laid over the kit's:
  light  primary                      oklch(0.546 0.245 262.881)   (kit: oklch(0.205 0 0))
  light  radius                       0.5rem   (kit: 0.625rem)
…
```

How the pages look is the kit's design tokens: the CSS variables shadcn/ui names `--primary`, `--background`, `--radius`, `--sidebar-primary`, `--chart-1` and so on, in a light and a dark set. The app keeps only the tokens it changes, in `highlevel/ui.json`. `apply` lays them over the kit's in `resources/css/highlevel.css`.

That file's selectors (`html:root`, `html.dark`) weigh a little more than the kit's. So whatever order the stylesheets load in, a token set by the app wins and every other keeps the kit's value. A light token changes light mode only, a dark one dark mode only. A `theme` token (`font-sans`, or a name of your own such as `font-heading`) holds in both and is given to Tailwind's `@theme`, so it makes classes.

```json
{
  "kind": "ui",
  "kit": "react",
  "api": "v1",
  "prefix": "admin",
  "tokens": {
    "theme": { "font-sans": "Inter, sans-serif" },
    "light": { "primary": "oklch(0.546 0.245 262.881)", "radius": "0.5rem" },
    "dark": { "primary": "oklch(0.707 0.165 254.624)" }
  },
  "icons": { "Order": "Receipt" }
}
```

A token is any CSS value. One that could reach out of its declaration (`;`, `{`, `}`, `<`, `>`, `\`, a line break, unbalanced brackets or quotes) is refused:

```console
$ highlevel ui token radius 'x;y'
error: radius: the value may not hold ; { } < > \ or a line break.
```

Bare HSL channels, as older shadcn themes give them (`222.2 47.4% 11.2%`), are written as `hsl(…)`.

**Themes made for shadcn.** Highlevel's tokens are shadcn's registry format. A theme from [tweakcn](https://tweakcn.com) or [ui.shadcn.com/themes](https://ui.shadcn.com/themes), or any `registry:theme` item, comes in as it is. The app's tokens go out as one that `npx shadcn add` takes in another project.

| Command | Does |
| --- | --- |
| `ui show` | the pages (model, path, which pages, which endpoints, the icon), the navigation and its links as `apply` writes them, the modes, how many slots have an icon set or by default, and every token: the value, the kit's, and whether the app sets it |
| `ui token <name> <value> [--mode light\|dark\|theme]` | sets a token over the kit's. A value the kit already has is left out |
| `ui token <name> --reset [--mode …]` | gives a token back to the kit |
| `ui import <file\|-> [--merge]`, `ui import --theme '<json>'` | brings in a theme: a registry item (`{"type": "registry:theme", "cssVars": {…}}`) or its `cssVars`. It takes the place of the tokens there are, or with `--merge` is laid over them |
| `ui export` | prints the tokens as a registry item, whole (every token the pages use), with the `$schema` of shadcn's registry |

## Navigation, light and dark, shape, brand

```
highlevel ui nav [sidebar|header] [--variant inset|sidebar|floating] [--collapsible icon|offcanvas|none] [--groups|--no-groups]
                 [--bottom <name>]… [--top <name>]…
highlevel ui appearance [--dark|--no-dark] [--default system|light|dark] [--toggle|--no-toggle]
highlevel ui shape [--radius 0.5rem|8px] [--density compact|default|comfortable|0.75–1.25] [--shadows flat|kit|raised]
highlevel ui brand [--letters S | --icon ShoppingBag | --image <file> | --kit-mark] [--image-dark <file> | --no-image-dark]
                   [--name <text> | --no-name | --app-name] [--tile|--no-tile] [--favicon|--no-favicon] [--reset]
```

```console
$ highlevel ui nav header
Set the navigation: a header across the top, a menu for each domain
  highlevel/ui.json
Run `highlevel plan` to see what it changes.
```

**Navigation.** The pages are listed in the kit's sidebar, down the side, or in its header, across the top; both are the kit's own layouts. In the sidebar each domain's pages are under its name. In the header a domain of more than one page is a menu, and every other page a link. The pages of their own come first, then each model's list.

`--variant` is the sidebar's look: `inset` (the page sits on the sidebar's colour), `sidebar` (edge to edge) or `floating` (a card of its own). `--collapsible` is what its button does: close it to its icons, slide it away, or there is no button. A sidebar setting made in the header layout is kept for when the sidebar is drawn again.

**The top bar.** In the sidebar layout, a bar above each page stays at the top as the page scrolls. It holds the sidebar's button, a thin rule, and the breadcrumbs: where the page is, the same in PHP, Go and Rust. A model's pages read `Orders`, `Orders / New order` and `Orders / A-1001`, the first a link back to the list. A page of the app's own gives its title. At the bar's right are the notification bell, the light/dark button and the account menu. The account menu is the user's avatar, and opens the kit's own menu: their name and email, Settings, Log out. The header layout has the same three, in the same order, at its right. On a narrow screen the breadcrumbs are cut short, never the buttons. The sidebar's foot no longer has the account menu or a light and dark row.

**Top or bottom.** A link can sit at the foot of the sidebar instead, smaller and quieter, as the kit draws its footer's links. That suits a page looked at less, or a domain of reports. `--bottom` moves a link there, and `--top` moves it back; each can be given more than once. A link is named as its icon's slot is: a model (`Order`), a page of the app's own (`Overview`), or a domain with all its links (`domain:Analytics`). The links at the foot keep the order they were moved in, and the rest stay where they were. Closed to its icons, the sidebar keeps them at its foot, each with its tooltip. In the header layout they come last, and a domain of more than one page is still a menu. Alone, `ui nav` lists where each link is and the name that moves it:

```console
$ highlevel ui nav --bottom domain:Analytics --bottom Overview
Set the navigation: a sidebar, inset, that closes to its icons, a heading for each domain; at the foot: `domain:Analytics`, `Overview`
  highlevel/ui.json
Run `highlevel plan` to see what it changes.
$ highlevel ui nav
Navigation: a sidebar, inset, that closes to its icons, a heading for each domain; at the foot: `domain:Analytics`, `Overview`.
…
Links:
  top     Customers    Customer   domain:Sales
  top     Orders       Order      domain:Sales
  top     Order items  OrderItem  domain:Sales
  top     Products     Product    domain:Sales
  bottom  Page views   PageView   domain:Analytics
  bottom  Overview     Overview
Move one with `--bottom <name>` or `--top <name>`, by its name or its domain's.
$ highlevel ui nav --top PageView
error: `PageView` is at the foot with the rest of its domain: move them all with `--top domain:Analytics`.
```

`ui.json` keeps them as `"nav": {"bottom": ["domain:Analytics", "Overview"]}`. Moving a domain down takes in its links that were moved one by one. `check` refuses a name that is nothing in the navigation, with the one it may have meant. Renaming a model or a domain renames it there too. Removing a page, a model or what put it in the navigation takes it out, and says so: `` `Overview` goes from the foot of the sidebar too: it names nothing in the navigation now. ``

**Light and dark.** Whether the app has a dark mode is a choice too. Without one, every page is light whatever the computer says, Settings offers no other mode, and a visitor with dark stored is kept in light. With one, the top bar has a light/dark button, unless the mode is left to Settings. It shows a sun in light and a moon in dark, and one press turns the app to the other mode. A visitor who follows their system is given the other mode as their own choice. Settings keeps light, dark and system. `ui appearance` sets whether the app has a dark mode, the mode a first visit opens in, and whether the top bar has the button (`--toggle`):

```console
$ highlevel ui appearance --no-dark
Set light and dark: light only
  highlevel/ui.json
Run `highlevel plan` to see what it changes.
$ highlevel ui appearance --default dark
error: The app cannot start dark without a dark mode: turn it on with --dark, or start it light.
```

**Shape.** `ui shape` sets the shape of the pages, as tokens. Alone, it says what the shape is.

- `--radius`: how round the corners are.
- `--density`: how close things sit. It sets Tailwind's `spacing`, the step that `p-4`, `gap-4` and `h-9` are counted in, as a share of the kit's 0.25rem.
- `--shadows`: how shadows fall (`shadow-2xs` to `shadow-2xl`, in light and dark). `flat` lays buttons, fields and cards flat and keeps the shadows of menus and dialogs. `raised` makes them softer and wider, and darker in dark mode.

```console
$ highlevel ui shape --radius 8px --density compact
Set the shape: corners of 0.5rem, compact spacing (90%), the kit's shadows
  highlevel/ui.json
Run `highlevel plan` to see what it changes.
```

**Brand.** `ui brand` sets the app's mark where the kit draws its logo, the name beside it, and the browser's icon drawn from it. A new mark takes the place of the one there was. Alone, it says what the brand is. `add ui` starts it as the kit's mark beside the app's name; `--app-name` puts `APP_NAME` there instead, and `--reset` gives the kit's logo back.

```console
$ highlevel ui brand --letters S --name Shop
Set the brand: the letters “S” on a tile, beside “Shop”; the browser's icon drawn from it
  highlevel/ui.json
Run `highlevel plan` to see what it changes.
```

An image (SVG, PNG, JPEG, WebP or GIF, at most 1 MB) is brought into `highlevel/brand/` as SVG. `--image-data` and `--image-dark-data` take it as a `data:` URL instead of a file. An SVG that could run or load anything is refused, and so is an icon that is neither lucide's nor one of the app's own ([below](#icons)). `--icon` takes either.

## Icons

```
highlevel ui icon [--json]                     every slot, with its icon and where it comes from
highlevel ui icon <slot> <Icon>                sets the icon of a slot
highlevel ui icon <slot> --reset               gives it back its default
highlevel ui icon --add <Name> <file.svg>      an icon of your own (or --add <Name> --add-data <data: URL>)
highlevel ui icon --remove <Name>
```

An icon is [lucide](https://lucide.dev)'s, by its lucide-react name (`Receipt`), or one of the app's own. What it marks is a slot, the key of the `icons` object in `highlevel/ui.json`:

| Slot | Key | Marks |
| --- | --- | --- |
| a model | `Order` | the model in the navigation, its pages' headers and their empty states |
| an endpoint | `Order.pay` | its button |
| a value of an enum | `Order.status=paid` | its badge, its filter and its option in a select |
| a domain | `domain:Sales` | the domain's heading in the navigation |
| a notification | `notification:OrderPaid` | its line under the bell |

```console
$ highlevel ui icon Order.status=paid BadgeCheck
Set the icon of Order.status=paid: BadgeCheck
  highlevel/ui.json
Run `highlevel plan` to see what it changes.
$ highlevel ui icon Order.create Plus
error: `create` is a standard action, drawn with Plus on every model so that it reads the same everywhere. Order's own endpoints take icons: pay, ship. Nothing was changed.
```

The standard actions take no key: `create` is `Plus`, `edit` `Pencil`, `delete` `Trash2`, `export` `Download` and `import` `Upload` on every model, so that a button means one thing wherever it is. A page keeps its own `icon` (a model's list page's takes the place of the model's in the navigation), and so do the blocks with a title: `section`, `stat`, `progress`, `chart`, `table`, `list`, `timeline`, `kanban`, `details`, `form` and `action` take one beside their title, and `callout` one in place of its tone's.

**Where they are drawn.** A model's icon is in the navigation, beside the title at the head of its pages, and in place of a table's empty picture while it has no records. An endpoint's is on its button in a record's header, in a row's menu, among the actions on the rows chosen, and on the button of an `action` block that runs it. A value's is in its badge in a table, a list, a record's details and a kanban's lane, and beside its option in a filter, a select, a group's heading and the menu that sets it on the rows chosen. A domain's is beside its heading in the navigation, when the navigation is grouped by domain (`ui nav --groups`). A notification's is on its line under the bell, in its tone's colour. A page's is in the navigation and beside the title at its head, as a model's is at the head of the model's pages; with none set, it is `LayoutGrid` in both. A block's is beside its title.

A block's icon is drawn only beside its title: on a block with none it is not drawn, and `apply` leaves it out of the app, since an icon alone, with no words beside it, says nothing a reader can tell.

`page show --json` and `ui show --json` say which: a block names its icons (`icon`, and `icons`, by value, on a column, a filter, a group, a field or a kanban; `model_icon` on a table; `submit_icon` on an action), and so do the pages' endpoints and the navigation's domains. `apply` writes the icons the pages draw to `resources/js/components/highlevel/page-icons.tsx`, each imported by its name, lucide's from lucide-react and the app's own from `./icons`, so that the app's bundle holds those and no others. A line under the bell carries the name of its notification, the same from each backend, and its icon is looked up there.

**Defaults.** A slot with no icon set takes one from the words of its name, in a table of about 650 of them: `OrderItem` is `order` and `item`, `ship_paid` is `ship` and `paid`, each looked up in the singular and as its verb (`shipped` is `ship`, `Truck`). A model is matched by its last word first, as it is named for what it is; an endpoint by its first, as it is named for what it does. A model the table has no word for is `Table2`, and a notification `Bell`; an endpoint, a domain or a value with no word has none. The values of an enum take their defaults all together or not at all: when one of them has no icon, from its name or set, none takes a default, so that no badge has an icon its neighbour lacks. An icon set always wins, and `--reset` goes back to the default. `ui icon` alone lists every slot, `set` or `default`, and `ui show` counts them.

**Names are checked before `npm install`.** Highlevel carries the names lucide-react 0.475.0 exports, its older names too, and the shapes of its icons, so that a name is checked, and the browser's icon drawn, before the app has its packages. Once lucide-react is installed, its names are the ones that count. An icon that is not there is refused with the name it may have been: ``There is no icon `Recipt`. Did you mean `Receipt`?`` Lucide's icons are under the ISC licence, which Highlevel carries beside them.

**Icons of your own** are SVG files in `highlevel/icons/`, one to an icon, named as lucide names its own (`Ledger.svg` is `Ledger`). They share one set of names with lucide's, so a name lucide has is refused, with one it has not: ``error: `Receipt` is lucide's: an icon of your own takes a name lucide does not have, so that each name is one icon, such as `ShopReceipt`.`` `--add <Name> <file>` brings one in, and `--add-data` takes it as a `data:` URL. It is checked as the brand's image is (nothing in it may run or load), and may not hold a `<style>` or a picture or be more than 64 KB. It is kept in a square box, the drawing in its middle, and what was black or had no colour is drawn in the colour of the text around it; other colours stay. An icon of your own goes wherever one of lucide's does: in a slot, as a page's or a block's `icon`, or as the brand's mark. `apply` writes them as components in `resources/js/components/highlevel/icons.tsx`, drawn at lucide's size and taking its props. `--remove` takes one out, unless something still draws it:

```console
$ highlevel ui icon --remove Ledger
error: The icon Ledger is still drawn: `Order` and the brand's mark. Give them other icons first, then remove it. Nothing was changed.
```

**Keys stay true.** `check` refuses a key that names nothing, with what it may have meant (``unknown model `Ordr` … did you mean `Order`?``), a standard action, a field without a value, and an icon that is not there. Renaming a model, a field, a notification, an endpoint, a value or a domain renames its keys. Removing what a key marks (a model, an endpoint, a field, a value an enum no longer has, a domain or a notification) takes the key out too, and says so: ``The icon set for `Order.pay` goes too: it marks nothing now.``

## What `apply` changes in the kit

What only says the same as the kit is left out of `highlevel/ui.json`. `apply` writes the sidebar's groups, the header's menus, the light/dark button and the account menu in `resources/js/components/highlevel/`, and beside them the layout of the pages open to anyone (`public-layout.tsx`) when the app has one. It wires them into the kit's files with one-line changes:

- the layout `resources/js/layouts/app-layout.tsx` imports them;
- the `<Sidebar>`'s `variant` and `collapsible`, and its foot without the kit's account menu (`<NavUser />`), which is in the top bar;
- the menus in `app-header.tsx`, and the bell and the light/dark button just before its account menu;
- the top bar, in `app-sidebar-header.tsx`: kept at the top with the page's background and a hairline under it, a rule after the sidebar's button, breadcrumbs that are cut short, and at its right the bell (it draws nothing until the app keeps notifications for its users), the light/dark button and the account menu;
- the modes kept, in `app.tsx`;
- the Appearance tab and its Settings link, left out when there is one mode;
- the kit's two links to its own repository and documentation, taken out of the sidebar and the header. They are the kit's, left for an app to replace; a list the app has changed is kept.

With pages or without, the kit's sign-up and profile check an email address with `new Email` in place of Laravel's `email` (`app/Concerns/ProfileValidationRules.php`). So the app takes the same addresses on its web pages as in its API, and in every language.

A second `apply` changes nothing, and removing the pages takes the lines back out, the sidebar's account menu included. An app an earlier Highlevel wired, with a light, dark and system menu among the header's buttons and the bell alone at the end of the bar, is moved to the top bar at its next `apply`; `plan` shows it. `plan` lists each change still to come, marked `≈`; every one is in the table of [files of yours that `apply` edits](change.md#files-of-yours-that-apply-edits). A kit file changed so that a line has no place to go is left alone, with a note saying what to add by hand. When the modes are not the kit's, the service provider gives the page's first paint a mode the app has, from the `appearance` cookie, so it never flashes dark.

**The brand's files.** The brand is written to `resources/js/components/highlevel/brand.tsx` (the logo with its name) and `brand-mark.tsx` (the mark alone). They take the places of the kit's `app-logo` and `app-logo-icon`, with one import changed in `app-sidebar.tsx`, `app-header.tsx` and the three sign-in layouts.

Its images are served from `public/highlevel/brand/`, and the browser's icon is `public/highlevel/favicon.svg`. In PHP it is linked by `resources/views/highlevel/icons.blade.php`, which one `@include` puts in place of the kit's three icon links in `app.blade.php`. Each file's address carries a hash of it, so a browser never keeps an old one. Giving the brand back to the kit restores its imports and links.
