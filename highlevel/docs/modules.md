# Modules

A module is a set of prebuilt, tested entries for a service apps often speak to: Stripe, Slack, Claude and others. They come with Highlevel itself, and are added to a project only when it asks for one.

```console
$ highlevel add module stripe
Added module stripe 1.0.0: StripeCheckout, StripePaid and StripeRefund
  highlevel/modules/stripe/module.json
  highlevel/modules/stripe/actions/StripeCheckout.json
  highlevel/modules/stripe/actions/StripePaid.json
  highlevel/modules/stripe/actions/StripeRefund.json
  highlevel/app.json
Note: The app's primitives now have `http` (`laravel`), which Stripe calls on.
Note: Stripe reads `STRIPE_SECRET` from .env. `apply` lists it in .env.example, and `highlevel modules stripe` says where it is found.
```

What a module adds are entries like any others: actions written in [steps](spec.md#steps) that send requests with `http.send` and read their keys with `secret.get`, each with its [tests](run.md#fn-test). Once added, they are the app's own. They are generated in every language the app is, checked by `check`, played by `try` and `fn test`, and called from an endpoint, a job or another action's steps like any action:

```json
{"call": "StripeCheckout", "args": ["$order.number", 1950, "usd", "https://shop.test/paid?session={CHECKOUT_SESSION_ID}", "https://shop.test/cart", "$order.number"], "as": "checkout"}
```

## The commands

| Command | What it does |
| --- | --- |
| `highlevel modules` | The catalogue, by category, with the modules the project has added. Works outside a project too. |
| `highlevel modules <name>` | One module: what it adds, the settings it reads from `.env` and where each is found. |
| `highlevel add module <name>` | Adds it. Run again when Highlevel has a newer version of it, to update it, or to put back a file that was taken out. |
| `highlevel remove module <name>` | Takes it out, with the entries it added. |

With `--json`, `modules` gives every module with its `settings`, its `entries` (each action with its `params`, what it `returns` and how many `tests` it has) and, in a project, a `project` object: whether it is `added`, at which `version`, whether an `update` is out, the files `changed` by hand or `gone` since, whether there is a `.env` (`env`) and which settings it sets (`set`, names only). MCP has the same as `modules`, `add_module` and `remove` with `what: "module"`.

The console's [Modules](console.md#modules) section does the same from a page, and writes a setting typed into it to `.env`.

## Settings

The keys a module needs are read from the app's `.env` by name, such as `STRIPE_SECRET`. Nothing secret is written to a file git keeps: `apply` lists every name the steps read in `.env.example`, `doctor` says which ones `.env` leaves empty, and `highlevel modules <name>` says where the service gives each one. In the console, a module's page takes each value and writes it to `.env` alone, and from then on shows only that it is set.

## Tests without the service

A module's tests send nothing. Each request is answered by the reply the test stands in (`pretend`), and the test says what was sent (`expect.sends`), so the address, the headers and the body are held as well as what comes back. The dry run (`fn test`) and the PHPUnit tests made from the tests both work this way, so a module is tested without a key or a network.

## Changing a module

A module's files are yours to change. `module.json` keeps the SHA-256 of each file as the module wrote it, so Highlevel knows which ones you changed:

- `add module` again, to update, writes over the files you left alone and stops at those you changed, naming them. `--force` writes over them as well.
- `remove module` stops at the files you changed. `--force` takes them out too.
- An entry of the app's own with the name of one a module adds stops `add module`: rename yours first.
- An entry that is still used, such as an action another action calls, stops `remove module`: `check` names what uses it.

## The catalogue

Each module is tested in the dry run and as the PHPUnit tests of a Laravel app, and its steps are generated and compiled in Go and Rust.

| Module | What it does | Actions | Reads from .env |
| --- | --- | --- | --- |
| `stripe` · Payments | Take a payment on Stripe Checkout, see whether it was paid, and refund it. | StripeCheckout, StripePaid, StripeRefund | `STRIPE_SECRET` |
| `paddle` · Payments | Take a payment on Paddle's checkout, as the merchant of record, and see whether it was paid. | PaddleCheckout, PaddlePaid | `PADDLE_API_KEY` |
| `lemonsqueezy` · Payments | Sell on a Lemon Squeezy checkout, as the merchant of record, and see whether an order was paid. | LemonCheckout, LemonPaid | `LEMONSQUEEZY_API_KEY`, `LEMONSQUEEZY_STORE_ID` |
| `slack` · Messaging | Post a message to a Slack channel. | SlackPost | `SLACK_WEBHOOK_URL` |
| `discord` · Messaging | Post a message to a Discord channel. | DiscordPost | `DISCORD_WEBHOOK_URL` |
| `telegram` · Messaging | Send a message from your Telegram bot to a chat. | TelegramSend | `TELEGRAM_BOT_TOKEN` |
| `twilio` · Messaging | Send a text message to a phone with Twilio. | TwilioSms | `TWILIO_ACCOUNT_SID`, `TWILIO_AUTH_TOKEN`, `TWILIO_FROM` |
| `whatsapp` · Messaging | Send WhatsApp messages from your business number, through Meta's Cloud API. | WhatsAppText, WhatsAppTemplate | `WHATSAPP_TOKEN`, `WHATSAPP_PHONE_NUMBER_ID` |
| `onesignal` · Messaging | Send a push notification to a person's phones and browsers, through OneSignal. | PushNotify | `ONESIGNAL_APP_ID`, `ONESIGNAL_API_KEY` |
| `mailchimp` · Marketing | Add a person to your Mailchimp audience. | MailchimpSubscribe | `MAILCHIMP_API_KEY`, `MAILCHIMP_AUDIENCE_ID` |
| `hubspot` · Marketing | Add a contact to HubSpot's CRM. | HubSpotContact | `HUBSPOT_TOKEN` |
| `claude` · AI | Ask Claude, Anthropic's model, and get its answer as text. | ClaudeAsk, ClaudeAskWith | `ANTHROPIC_API_KEY`, `ANTHROPIC_MODEL` |
| `turnstile` · Security | Tell people from bots on a form, without a puzzle, with Cloudflare Turnstile. | TurnstilePassed | `TURNSTILE_SECRET_KEY` |
| `webhooks` · Developer | Tell another system what happened, with a signature it can check. | WebhookSend | `WEBHOOK_SECRET` |
| `github` · Developer | Open an issue in a GitHub repository. | GitHubIssue | `GITHUB_TOKEN`, `GITHUB_REPOSITORY` |
| `linear` · Developer | Open an issue in a Linear team. | LinearIssue | `LINEAR_API_KEY`, `LINEAR_TEAM` |
| `gravatar` · Developer | A person's picture and name from their email, as they set them on Gravatar. | GravatarUrl, GravatarName | nothing |
| `notion` · Productivity | Add a page to a Notion database. | NotionPage | `NOTION_TOKEN`, `NOTION_DATABASE_ID` |
| `airtable` · Productivity | Add a record to an Airtable table, and find one by a field. | AirtableAdd, AirtableFind | `AIRTABLE_TOKEN`, `AIRTABLE_BASE_ID` |
| `calendar` · Productivity | An event as an .ics invite any calendar opens, or a link that adds it to Google Calendar. | CalendarInvite, CalendarLink | nothing |
| `posthog` · Analytics | Record what people do in the app in PostHog, and ask whether a feature flag is on for someone. | PostHogCapture, PostHogFlag | `POSTHOG_PROJECT_KEY`, `POSTHOG_HOST` |
| `mapbox` · Location | Turn an address into the place it names: its full address, and where it is on the map. | MapboxAddress, MapboxCoordinates | `MAPBOX_TOKEN` |
| `ipinfo` · Location | Tell which country a visitor is in from their IP address. | IpCountry | `IPINFO_TOKEN` |
| `frankfurter` · Finance | Today's exchange rate between two currencies, and an amount converted with it. | CurrencyRate, CurrencyConvert | nothing |
| `vat` · Finance | Check that a business's EU VAT number is registered, with the EU's own VIES service. | VatNumberValid | nothing |
