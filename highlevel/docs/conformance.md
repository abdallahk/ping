# Conformance: `conform`

```
highlevel conform [--lang php|go|rust] [--host <address>] [--only <text>]
```

Here against a Go app with one model, its API and its pages:

```console
$ highlevel conform --lang go
............................................................................
76 cases played against 127.0.0.1:36065: each fits its dry run.
```

Plays the dry runs against the running app and holds the app to them: each case is asserted against what [`try`](run.md#try) and [`page data`](pages.md#page-data) say. The cases are sent over HTTP, so the same suite checks an app in any language Highlevel writes: PHP, Go or Rust.

```
highlevel conform
highlevel conform --only orders
highlevel conform --host 127.0.0.1:8765 --json
highlevel conform --lang rust
```

| Option | Meaning |
| --- | --- |
| `--lang <php\|go\|rust>` | The app to play against. Default: the language last applied. |
| `--host <address>` | Play against a host that is already answering there, instead of starting one. |
| `--only <text>` | Play only the cases whose name holds this text: `orders`, `as a guest`. |

**The host.** Without `--host`, `conform` starts the app's conformance host on a free port of this machine and stops it after. The host serves the app as it is, with jobs run in place, mail and the cache kept in memory, and search by the collection engine. It keeps its databases under `storage/framework/testing/highlevel`, never the app's. How each language's host works is on [a page of its own](conformance-hosts.md).

**The report.** The exit code is 1 when a case does not fit. A case that fails with a 500 because a native function it calls is still a stub in that language says so, by the function's name, and where to write it. A case the dry run played with a stand-in (a mock of a native function, or of a call outside the app) says so: the app ran the real one.

Cases a language does not serve yet are set aside, not played, and the report says how many and why. Today Go and Rust serve every case PHP serves. Two kinds of action test are set aside in every language: one that stands in for what the action asks of another server or of a native function (`pretend`), and one given a list. The dry run plays those (`highlevel fn test`), and so do the PHPUnit tests `apply` writes.

With `--json` the report holds `ok`, `played`, `failed`, `set_aside` (each reason, with how many cases it kept from being played) and every case with its `problems`.

## The cases of the API

Every endpoint is played as `try` plays it:

- as a guest, and as each user of the sample, sending what fits;
- for a record that is not there (404), for every endpoint with `{id}` in its path;
- each write with nothing sent;
- each write sent values a language could read differently: a moment with an offset, a date in words, a day not on the calendar, a password longer than 72 bytes, one of 72 bytes exactly, one that is too short and unconfirmed, and an email address at a host with no dot, in quotes, or with two dots in a row;
- each list read each way it can be: by each filter with a value a record holds, sorted by each column both ways, searched, and a second page.

A list is searched for a word one record holds, and for one several hold: in the engine's order, sorted, and a page at a time. A list's links to its pages are held too, as paths with their query.

## The cases of the pages

Every page is played as `page data` plays it:

- a guest is let in only by a page open to anyone (`"allow": ["public"]`), and reads from each of its blocks what a guest may;
- each user is let in or refused, the page and each of its blocks;
- a page that opens draws its component and its record, asked for as the browser asks once the app is loaded;
- a page refused is Laravel's error page (403, `This action is unauthorized.`); the first page refused is also loaded in full, as a browser loads an address typed in, and asked for as JSON, which gets Laravel's message;
- a record's page for a record that is not there is Laravel's error page (404, `Not Found`), and asked for as JSON names the model: `No query results for model [Order] 999`;
- each block reads what the dry run reads, or nothing where the user may not see it;
- each table is read each way its page tests read it.

An error page fits when it is HTML with the title and the words of Laravel's (`Forbidden`, `403 This action is unauthorized.`), whatever its markup. An address no route has is asked for as JSON once, and must be answered as Laravel names it: `The route nowhere could not be found.` To a browser, each kit draws it with its own error page, so that is not held.

Each table's actions, exports and imports are played too:

- actions: nothing sent, an action it does not have, each action on chosen rows, on every row of each view and as each user who opens the page, and a cell edited, with a value it refuses;
- records refused or skipped;
- exports: a CSV export held byte for byte (its byte-order mark, quoting and moments), a sheet by its status, type and name, and a format it does not write;
- imports: a CSV import, only checked and then made, with rows in error, a relation named by its label in any case, a file in Windows-1252 with semicolons, a file with no rows, a column missing and one past the last.

## The cases of the actions

Every action's tests are played too, each in every language, through the host's `action` endpoint (see [the hosts](conformance-hosts.md)). Each starts from the rows the test gives and at its moment, as the signed-in user it names, with what it is given. What the action gives back must fit what the dry run gave back, a record by its id; a `fail` step must answer with its status and message; and the rows it leaves and what it set off (mail, jobs, events) are held as a write's are. This is how a module's actions are held alike in PHP, Go and Rust.

## The notification bell

Where the app keeps notifications for its users, every page also holds the bell's share: where the user's notifications are (a path, not an address in full) and how many are unread. The bell's routes are played as the bell in the header calls them:

- the list, newest first, a page at a time, its second page by the cursor the first gives, and only the unread ones;
- all marked read; one marked read and unread again; one deleted.

Each is played as its owner, as another user (404, as Laravel words it for `DatabaseNotification`), as a guest (401), and for one that is not there. A yes or no that is not Laravel's `boolean` is refused.

## What each case starts from

An endpoint's case starts from the sample records. A page's case starts from the larger set the pages' tests start from, with notifications for two users: read and unread, with a notice and without, one of a class with an acronym in its name, and one kept for a record of another kind. Both are played at the moment the tests are played, `2026-01-15 09:00:00`.

## What must fit

A case's status and its body must fit the dry run's. After a write, so must:

- every model's records;
- the notifications the app keeps. One the write made fits whatever its new id, by what it holds: its class, whose it is, what it holds, unread;
- what the write set off, its side effects (below).

**The mail it sent.** To whom, the subject, each line as Laravel's `MailMessage::line` keeps it, and the button. The whole email is held as Laravel writes it: its text and its HTML, each byte for byte, with the app's name and address as `app.name` and `app.url` give them, and the footer's year on the held clock.

**The jobs and events.** The app's jobs it started, each by its name, with what it was given (a record by its id), and whether it was handed to the queue or run in place, in order. The app's events it announced, each by its name and its record, in order.

**How a write is played.** The dry run plays a write as the host runs it. Each job handed to the queue runs there and then, as on Laravel's `sync` queue. One that fails there fails the write that handed it over, whose writes stay kept once they were, as the `sync` queue throws the job's failure again. A function of the app's own that sends mail, which the dry run stands in for (mocks), may send any.

**What counts as a fit.** A case fits as the generated tests do:

- what the dry run leaves out of a record is not held;
- a moment fits to the second, however it is written;
- an address fits in full or signed;
- a new token fits when it has the form Laravel Sanctum gives one;
- in the records, a yes or no kept as 1 or 0, and a list kept as JSON text, are what they stand for.

## Commands and the scheduler

**Commands.** Each of the app's commands is run through the host as artisan runs it, by the name artisan knows it by: as it is, and with `--queue` (`command job:prune-drafts --queue`). What it exits with, and what it prints on standard output as plain text, must fit the dry run (`try command`). So must the records afterwards, and what it set off: its job run in place, or handed to the queue.

**`highlevel:user`.** The command every app has, which makes a user or gives one a role ([users and roles](users-and-roles.md)), is played too: an admin made with a password, who then signs in to the API with it where the API takes tokens; a sample user given another role; a user made with a password at random, which fits wherever the dry run says `dry-run-password`; and a role the policies do not name, refused. The users afterwards must fit, without their passwords' hashes. Against the example shop that is 4 cases.

The hosts' queue is Laravel's `sync`. It runs a job as it is handed over, and throws what the job throws to whoever handed it. So a job that fails fails the command with `--queue` as it does when run in place: the command exits with 1 before it says its line.

**The scheduler.** The scheduler is asked what is due at the minutes that show when each task runs, on the clock of its own time zone, as Laravel's `->timezone()` reads it:

- for each task, the first minute it is due after the test moment;
- where its zone changes its clocks, for each change in the year after the test moment (the clocks put forward and put back), the last minute it is due before the change, and the first minute after it;
- beside each of them, the hour before, the hour after and the same minute the next day.

In the example shop that is 02:00 UTC for the daily task. For the one kept on Mondays at 09:00 in London, it is 09:00 UTC in the winter, 08:00 UTC from the week the clocks are put forward (29 March 2026), and 09:00 UTC again from the week they are put back (25 October 2026). With the hours beside them, and the Tuesdays after, where nothing is due, that makes 24 minutes.

At each minute, the host runs the scheduler as `schedule:run` does then, from the sample as it is at that minute. The app's own tasks that start (each named `highlevel:<Job>:<n>`, in any order) must fit the dry run's (`try schedule --now`). So must those of them that fail, their job run in place or by the `sync` queue as it is handed over: Laravel reports each (`ScheduledTaskFailed`) and goes on to the next. In the shop none does, as only a native function fails its jobs. So must the records afterwards, and what their jobs set off, each job run in place or handed to the queue as its task says.

A command or a task whose job is given values, which neither gives, is not played. The zones' rules are the tz database's (2026e), as POSIX writes them. Against the example shop, commands and the scheduler make 26 cases.
