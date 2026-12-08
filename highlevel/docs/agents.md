# Agents: `mcp`

```
highlevel [-C <dir>] mcp
```

An agent's settings start it like this:

```json
{
  "mcpServers": {
    "highlevel": { "command": "highlevel", "args": ["-C", "/path/to/project", "mcp"] }
  }
}
```

Serves the commands to a coding agent as tools, over the Model Context Protocol (MCP) on standard input and output. Without `-C` it works on the project in the folder it is started in. The console's [agent panel](console.md#the-agent-panel) runs Claude Code with this server.

Here a client starts the server and calls one tool (the lines are trimmed):

```console
$ highlevel mcp
→ {"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18",…}}
← {"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-06-18",…,"serverInfo":{"name":"highlevel","title":"Highlevel","version":"0.1.0"},"instructions":"Highlevel keeps an app as JSON entries in the project's highlevel/ folder and writes ordinary Laravel code from them.\n1. Change the app only through its entries: …"}}
→ {"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"add_field","arguments":{"model":"Order","field":"gift:boolean=false"}}}
← {"jsonrpc":"2.0","id":2,"result":{"content":[{"type":"text","text":"Added field Order.gift, in OrderResource, both requests and the Order.list table: highlevel/domains/sales/models/Order.json, …"}],"structuredContent":{"ok":true,"files":[…],"deleted":[],"added":"field Order.gift, in OrderResource, both requests and the Order.list table","notes":[]},"isError":false}}
```

Each tool is one command, run with `--json`: the same checks, the same refusals, the same data. A refusal comes back as the tool's result, marked as an error, with what the command said: the diagnostics, or what `apply` would need to be allowed.

**The rules an agent is given.** When an agent connects, the server's instructions give it five rules:

1. change the app only through its entries;
2. call `check` after a change;
3. call `apply` only when the person wants the change made;
4. never pass `allow_destructive` or `allow_breaking` unless the person said so;
5. use the dry runs (`try`, `fn_call`, `fn_test`) to see that logic does what was meant.

## What a result holds

- **The data, once.** The command's JSON is the result's structured content. Beside it are a few lines of text saying what happened: `Added model Order: highlevel/models/Order.json.`, a plan's counts and its schema and API changes, or a refusal's problems with their file, place and fix. A dry run of a request begins with its status: `409 POST /api/v1/orders/2/pay as Ada Lovelace (admin)`. A client older than structured content (before the protocol of 2025-06-18) gets the data after that text instead.
- **A summary of the large answers.** `status`, `plan`, `apply`, `try`, `fn_call`, `openapi`, `routes`, `functions`, `components`, `ui_show`, `page_data` and `diff` leave out what is rarely needed, and say what they left out, in `more`. A plan's new files are counted, not listed. A dry run leaves out the records before and after, and the HTML of each mail it would send. `openapi` gives each path's operations and the schemas' names; `routes` gives one line a route. `verbose: true` gives the whole answer. A refusal is never shortened.
- **Help in tool terms.** Where the command line would say `highlevel add policy Order list=authenticated`, an agent reads `add_policy {"model": "Order", "rules": ["list=authenticated"]}`. Where a refusal or a note names a flag of the command, an agent reads the tool's argument: `apply` says "run `apply {"no_app": true}`", not "run `highlevel apply --no-app`". A command that has no tool, such as `new` or `apply --force`, is for the person: it is left as they type it, and where the command line says to run it, an agent reads "ask the person to run `highlevel apply --force`".
- **A file's difference in the text.** `diff` with a `file` puts its hunks at the end of the text as well as in `diff`, as the file has them, for a client that passes on the text alone.

In a folder with no project, every tool says to call `init`.

## The tools

| Tools | Command |
| --- | --- |
| `init` | `init`, with an optional `name` and `lang`: the project's `highlevel/` folder, and what to call next. It refuses where there is a project already |
| `reference` | none: the entry reference, `docs/spec.md`, one `topic` at a time. A kind of entry (`model`, `policy`), a step (`find`, `when`), a standard function (`str.slug`, with its step and its short form), a namespace (`is.`) or a section. With no topic, the topics there are |
| `check`, `status`, `plan`, `diff`, `routes`, `openapi`, `registry`, `functions`, `schedule_list` | the commands of the same name; they only read, and are marked so. `plan` takes a `lang`; `diff` takes a `file`, and `next` to compare it with what the next apply would write |
| `doctor` | `doctor`, with an optional `lang`. It only reads. What is still to do is its answer, not an error: each step with its fix, in the text and in `languages`. A `lang` the app is not generated in is answered with the `target` call that adds it |
| `target` | `target add` and `target remove`: `do` is `add` or `remove`, and `lang` the language |
| `try` | `try`, with `entry` as one text (`"POST /api/v1/orders/1/pay"`), `as`, `now`, and `data`, `records` and `pretend` as objects. It only reads. An agent can check what it built before anything is applied |
| `fn_test` | `fn test`, with the `name` of one action or none for all. It only reads. A failing test is an error result that says what happened in place of what was expected |
| `fn_call` | `fn call`, with the function's `name`, its `args` in order or `data` by name, and `as`, `records`, `pretend`, `now`. It only reads |
| `add_test` | `add test`, with `given`, `records`, `pretend` and `leaves` as objects, and `returns`, `fails`, `status`, `tells`, `starts`, and `sends` as a list of request objects |
| `apply` | `apply`, with `allow_destructive`, `allow_breaking`, `allow_stubs`, `no_app` and `lang`. A refusal says in full what stands in the way and the ways on, in `help` |
| `eject` | `eject`, with a `target` (a file, or an entry such as `models/Order`), or `all` with `yes`. Its description steers an agent to the classes that are yours and the `custom` block first, and to `all` only when the person asked to leave |
| `format` | `format` |
| `add_model`, `add_field`, `add_policy`, `add_api`, `add_resource`, `add_search`, `add_native`, `add_job`, `add_action`, `add_notification`, `add_endpoint`, `add_hook`, `add_schedule`, `add_term` | `add …`, with the same arguments by name. The `steps` of a job or an action are a list: a call as text (`"log.info(order.number)"`) or any step as a JSON object |
| `remove`, `rename` | `remove <what> …` and `rename <what> …`: `what` and the list of `names` that follow it |
| `change_field` | `change field` |
| `write` | `write`, with the `file` and its `content` as JSON text, or `delete` |
| `schedule_run` | `schedule run` |
| `add_ui`, `ui_show`, `ui_token`, `ui_import`, `ui_export`, `ui_icon`, `ui_nav`, `ui_appearance`, `ui_shape`, `ui_brand` | `add ui` and `ui …` |
| `components`, `page_list`, `page_show`, `page_data` | `components` and `page …`. They only read. `page_data` takes `query` and `records` as objects |
| `deployments`, `deployment_logs`, `deploy` | `deploy status`, `deploy logs` and `deploy` (see [deploying](deploy.md#for-agents)). The first two only read; `deploy` tells an agent to deploy only when the person asks, and `mcp --no-deploy` leaves it out |
| `add_page`, `add_block`, `change_block` | `add page`, `add block` with the `block` as an object, and `change block` with its `props` as a list of `prop=value`, or `into`, `tab`, `before` or `last` to move it. `remove` takes `page` and `block` too |

**The `ui` tools.** `ui_nav`, `ui_appearance` and `ui_brand` take their switches as `true` or `false`, and `ui_nav` the links to move as lists (`bottom`, `top`). `ui_import` takes the `theme` as an object, never a file. `ui_brand` takes its `image` and `image_dark` as `data:` URLs, never paths; they reach the command on its standard input, so an image of a megabyte fits. `ui_show` and `ui_export` only read.

**Left to people.** `new`, `dev`, `console`, `state --repair` and `upgrade` have no tools. `new` downloads and installs an app; `dev` and `console` run until stopped; `state --repair` mends what a person should look at; and `upgrade` moves the project to the Highlevel that is installed, which is for a person to decide.

## Resources

The server also has resources, for clients that read them:

| Resource | What it holds |
| --- | --- |
| `highlevel://reference` | the entry reference, whole |
| `highlevel://reference/<section>` | one section of it, such as `highlevel://reference/model` or `highlevel://reference/steps`, with a description of each in the list. Any topic the `reference` tool takes is read this way too |
| `highlevel://project/<path>` | one of the project's entry files, by its path under `highlevel/`: `highlevel://project/models/Order.json`. Read one before `write` |

There are no prompts.
