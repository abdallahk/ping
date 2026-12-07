# Glossary

The words these docs use, with the standard term beside each house term. This is not the app's own glossary, the terms `highlevel add term` keeps for the people who use the app.

## The parts of an app

These are the console's nouns too.

| Word | Meaning |
| --- | --- |
| entry | A JSON file under `highlevel/` that describes one part of the app. The entries are the source; the code is generated from them. |
| model | A kind of record kept in the database, with its fields and relations: an Eloquent model in PHP. |
| policy | Who may list, show, create, update and delete a model's records, and call its other endpoints. |
| resource | A model's place in the API: the controller, the requests it accepts and the resource it answers with. |
| endpoint | One route of the API: a method and a path. Beyond the usual five, an endpoint of a model's own runs an action. |
| action | Work with a name, made of steps, that an endpoint or another step calls. It runs in one database transaction. |
| job | Work that runs on its own: in place, or on the queue. |
| hook | A job started when a record is created, updated or deleted: an event and a listener. |
| schedule | When a job runs by itself: a cron expression, in a time zone. |
| command | A job run from the command line, as artisan runs it: `php artisan job:prune-drafts`. |
| notification | A message to a user: by mail, and kept in the app for the bell. |
| step | One thing an action or a job does: a call, a query, a write, `if`, `each`, `dispatch`, `notify`, `fail`, `return`. |
| native function | A function written by hand, in `highlevel/native/`, in each language. A stub is one not written yet. |
| standard function | A function Highlevel gives every app: `str.slug`, `num.round`, `date.format` and the rest. |
| page, block, component | A web page of the app is a list of blocks; each block is a component (a table, a chart, a form) and its props. |
| primitive | An infrastructure service the app uses: the queue, scheduler, mail, search, cache or storage. |
| domain | A group of models and their code, filed together: `app/Domains/Sales` in PHP. |
| connection | A database the app keeps records in. `default` is the main one. |
| target | A language the app is generated in: `php`, `go` or `rust`. |
| kit | The starter kit an app is made from: php-react, go-react or rust-react. |

## What Highlevel does

| House term | Standard term | Meaning |
| --- | --- | --- |
| dry run | simulation | A request, job, action, command or schedule played in memory from the entries, on sample records. Nothing is written, sent or queued. |
| what is sent | the request | The body and query of a call, or the arguments of a job or action. |
| stood in for | mocked | A native function, or a call outside the app, which a dry run does not run: it answers with what `--pretend` says. |
| held to | asserted against | A test, or a conformance case, checks the app's answer against what is expected. |
| sets off | side effects | What a write causes beyond its answer: mail sent, jobs started, events announced, notifications kept. |
| a record that is not there | 404 Not Found | A path names a record id that does not exist. |
| refusal | an error answer, or a command that exits with 1 | A check that stops a request (401, 403, 404, 422) or a command that would do harm. Nothing is changed. |
| escaped | a generated file edited by hand | A generated file whose content no longer matches what Highlevel wrote. `apply` will not overwrite it without `--force`. |
| yours | owned | A file Highlevel writes once and then leaves to you, such as a model's class of your own. |
| ejected | unmanaged | A generated file taken out of Highlevel's hands with `eject`. It is never written again. |
| consent | an explicit flag | `--allow-destructive`, `--allow-breaking`, `--allow-stubs` or `--no-app`: what `apply` needs before it does something that loses data, breaks API clients, writes stubs, or writes code with no app to run it. |
| manifest | an intermediate representation | `highlevel/state/app.json`: the entries as of the last apply, with everything that follows from them worked out. |
| batch | a migration | One set of schema changes, written once as a migration in each language. |
| conformance host | a test server | A program beside the app's tests that serves the app for `conform`, on databases of its own. |
| case | a test case | One request or page that `conform` plays against the app and asserts against the dry run. |
