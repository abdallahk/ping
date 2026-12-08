# Deploying to Laravel Cloud

```
highlevel deploy                 deploy, and wait until it is live
highlevel deploy status          where the app is deployed, and its latest deployments
highlevel deploy logs [id]       a deployment's steps and what each printed (default: the latest)
highlevel deploy ship [--name <name>] [--region <region>] [--database mysql|postgres|none]
```

Highlevel deploys through [Laravel Cloud's own CLI](https://cloud.laravel.com/docs/api/cli), `cloud`. That CLI signs in with the browser and keeps its token itself, so Highlevel holds no secret. Cloud builds the app from its repository, so it deploys what the repository's `origin` holds, not the files on this computer.

The same deploys are in the console, under [Deployments](console.md#deployments), and for agents, as [three tools](#for-agents).

## Before the first deploy

A deploy needs four things. `highlevel deploy status` checks each one and names the first that is missing, with how to set it right:

| | |
| --- | --- |
| The app | Made, with `highlevel new` or **Make the app** in the console. |
| Laravel Cloud's CLI | `npm install --global @laravel/cloud-cli`, which needs Node.js 22 or later. Setup in the console installs it into `~/.local`, as it installs the other tools. |
| A git repository | The app's folder, committed. The console's [Git](console.md#git) makes it one and commits it. |
| Its `origin` | On GitHub, GitLab or Bitbucket, where Cloud reads it from. The console's Git adds it and pushes to it. |

Then sign in, once for this computer:

```console
$ cloud auth
```

It opens the browser. Where there is none, as on a server, set `LARAVEL_CLOUD_TOKEN` to an API token from Cloud's dashboard instead.

## The first deploy

```console
$ highlevel deploy ship --name Shop --region eu-central-1
$ cloud ship --name Shop --region eu-central-1 --database mysql --json --no-interaction
  Application Shop created in eu-central-1, with a mysql database.
  Deployment depl-0001 started.
  It can be cancelled while it builds, on Laravel Cloud's dashboard.
  Building
    Build · Install Composer dependencies
      Installing dependencies from lock file
      …
  Going live
    Deploy · Run the deploy command
      php artisan migrate --force
      …
  Live in 1m 12s, at https://shop.laravel.cloud
The deployment's record and logs are kept in .highlevel/deployments/depl-0001.json.
```

`ship` makes the application on Cloud from the repository, with an environment that deploys the branch checked out, and deploys it once. Each step of the build and of the deploy is shown with what it prints, as it prints it. What the application costs is what your Cloud organization's plan says.

| Option | Meaning |
| --- | --- |
| `--name` | The application's name. Default: the folder's. |
| `--region` | Where it runs: `us-east-2` (the default), `us-east-1`, `ca-central-1`, `eu-central-1`, `eu-west-1`, `eu-west-2`, `eu-west-3`, `me-central-1`, `ap-southeast-1`, `ap-southeast-2` or `ap-northeast-1`. |
| `--database` | `mysql`, `postgres` or `none`. Default: the one the app runs on, PostgreSQL or MySQL (MariaDB's is MySQL). For an app on SQLite, which Cloud does not serve: MySQL in PHP, Postgres in Go and Rust. |

An app in a folder below the repository's root is deployed from that folder.

## Go and Rust apps

Laravel Cloud runs Laravel Go and Laravel Rust apps as it runs Laravel's, so a Go or Rust app made by Highlevel deploys the same way, from the console or with `highlevel deploy`. Cloud tells which it is from the repository: a Go app's `go.mod` requires `go.laravel.com`, and a Rust app's `Cargo.toml` depends on `laravel-rust`.

| | Go | Rust |
| --- | --- | --- |
| Cloud builds it with | `npm ci`, `npm run build`, then `go build`, to `./app` | `npm ci`, `npm run build`, then `cargo build --release`, which has 15 minutes |
| and runs | `./app` | the binary, named as `name` in `Cargo.toml` |
| With a database, before each deploy goes live | `./app migrate --force` | the binary's `migrate --force` |
| It needs | Go 1.27 or later, as `go.mod` says | Rust 1.99 or later, or the toolchain in `rust-toolchain.toml`. Commit `Cargo.lock`, which the first build here makes, so Cloud's cache serves each build |

Errors a Go or Rust app reports are in its logs on Cloud: Cloud's Issues does not gather them yet.

A Go or Rust app is built with the drivers of the databases it may run on, not every one. A Go app has those its bootstrap registers: the kit's Postgres, and those of the app's connections. A Rust app has those laravel-rust is built with, by its own features in `Cargo.toml` and by the app's default ones, which Highlevel keeps to the app's connections' and the kit's Postgres. So an app on SQLite here gets Postgres on Cloud, as Cloud gives a Laravel Go or Rust app. `ship` refuses a database the app's build has no driver for, before Cloud is asked anything, and says how to build one:

```console
$ highlevel deploy ship --database mysql
error: The app's Go build has no MySQL driver, so it could not reach a MySQL database on Laravel Cloud. Register `mysql.Driver` among the drivers in `bootstrap/app.go`, with `go.laravel.com/db/mysql` imported, run `go mod tidy`, then commit and push it. Or make it with Postgres instead.
```

In the console, such a database is marked "not in its build", with the same words.

## Deploying

```console
$ highlevel deploy
Deploying Shop to production on Laravel Cloud, from acme/shop.
$ cloud deploy app-9f2c production --json --no-interaction
  Deployment depl-0002 started.
  It can be cancelled while it builds, on Laravel Cloud's dashboard: https://cloud.laravel.com/acme/shop/production.
  …
```

The application is the one that deploys this repository: the one linked in `.cloud/config.json` if there is one, else the one whose repository is this one. Highlevel names it, and the environment, to Cloud itself, so a deploy never goes to an application Cloud happened to pick. The environment is the one that deploys the branch checked out, else the application's default.

Before it deploys, it says what Cloud will not see: files changed and not committed, and commits not pushed. A deploy that goes live exits with 0. One that fails exits with 1, after the step that failed and what it printed:

```console
    Build · Build assets
      > vite build
      error: Could not resolve "./missing"
  It failed at “Build assets”: The build command failed.
error: the deploy did not go live. `highlevel deploy logs` shows each step and what it printed.
```

## Cancelling a deployment

Laravel Cloud cancels a deployment on its dashboard, on the environment's page, while it waits or builds; its API and its CLI cannot cancel one, so Highlevel cannot either. As a deploy starts, it says where:

```console
  Deployment depl-0003 started.
  It can be cancelled while it builds, on Laravel Cloud's dashboard: https://cloud.laravel.com/acme/shop/production.
```

Ctrl-C stops the watching, not the deployment. A deployment cancelled on the dashboard ends the deploy with 1:

```console
  Cancelled on Laravel Cloud. What was live stays live.
error: the deploy was cancelled, so it did not go live.
```

Its record is kept as cancelled, with its log as far as it ran. `deploy status` names the environment's page on the dashboard, and in the console a deployment that builds has **Cancel**, which opens that page (see [deployments](console.md#deployments)). `CLOUD_BASE_URL`, which Cloud's CLI reads, changes where the dashboard is, as it changes it for the CLI.

## The record of each deployment

Each deployment started from here is kept in the project, in `.highlevel/deployments/<id>.json`, as it goes: the application and environment, the branch and commit, who started it and from where (the console, a terminal or an agent), when it started and how long it took, why it failed, what Cloud said at each turn, and the output of every step. The folder has a `.gitignore` of its own, so git leaves the records alone.

`highlevel deploy logs` reads a deployment back:

```console
$ highlevel deploy logs depl-0002
Deployment depl-0002: Build failed
  Application  Shop
  Environment  production
  Branch       main
  Commit       b50c526 Add routes
  Started      2026-12-08 18:16:19
  Took         2s
  Failed       The build command failed.

✓ Build · Install Composer dependencies  2s
    Installing dependencies from lock file
    …
✗ Build · Build assets  2s
    > vite build
    error: Could not resolve "./missing"
```

A deployment started elsewhere, from Cloud's dashboard or by a push, is read from Cloud, and kept here from then on.

`highlevel deploy status` lists the application, its address, its page on Cloud's dashboard and its latest deployments, which of them is live, and which are kept here. With `--json` it prints `local` (what this computer says: the CLI, the repository, what stops a deploy, what is not pushed, the records kept) and `cloud` (what Cloud says: the application, the environment, the deployments).

## For agents

`highlevel mcp` serves three tools for this:

| Tool | Does |
| --- | --- |
| `deployments` | `deploy status`. It only reads. |
| `deployment_logs` | `deploy logs`, with an optional `id`. It only reads. |
| `deploy` | `deploy`. Its description tells an agent to deploy only when the person asks. |

`highlevel mcp --no-deploy` leaves the `deploy` tool out, for an agent that is not to deploy on its own. The console's own agent is started that way: in the console, deploying is a button the person presses. A deployment an agent starts is kept with `from` set to `agent`.

## Using another program

`HIGHLEVEL_CLOUD` names a program to run in place of `cloud`, such as a pinned copy of it. Highlevel's own tests set it to a stand-in.
