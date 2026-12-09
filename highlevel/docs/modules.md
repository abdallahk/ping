# Modules

A module is a set of prebuilt, tested entries that comes with Highlevel itself and is added to a project only when it asks for one. There are two kinds:

- A **feature** is a part of an app of its own, such as teams with their invitations: its models, the API and pages for them, the actions and jobs that do the work, with their tests.
- An **integration** speaks to a service apps often use, such as Stripe, Slack or Claude: actions that send requests with `http.send` and read their keys with `secret.get`.

```console
$ highlevel add module teams
Added module teams 1.0.0: Invitation, Membership and Team, with AcceptInvitation, HandOverTeam, InviteToTeam, PruneInvitations and RemoveMember
  highlevel/modules/teams/module.json
  highlevel/modules/teams/models/Team.json
  …
  highlevel/app.json
Note: The app's primitives now have `search` (`database`) and `mail` (`log`), which Teams calls on.
Note: Teams reads `APP_URL` from .env. `apply` lists it in .env.example, and `highlevel modules teams` says where it is found.
```

What a module adds are entries like any others, written in the same [spec](spec.md). Once added, they are the app's own. They are generated in every language the app is, checked by `check`, played by `try` and `fn test`, and used from the app's own entries like any of theirs: a model of yours can belong to a `Team`, and an action of an integration is called from an endpoint, a job or another action's steps:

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

With `--json`, `modules` gives every module with its `type` (`feature` or `integration`), its `settings`, its `entries` (each model with its `fields`, each action with its `params`, what it `returns` and how many `tests` it has, each controller with its `model` and `endpoints`) and, in a project, a `project` object: whether it is `added`, at which `version`, whether an `update` is out, the files `changed` by hand or `gone` since, whether there is a `.env` (`env`) and which settings it sets (`set`, names only). MCP has the same as `modules`, `add_module` and `remove` with `what: "module"`.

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
- `remove module` takes a feature's models out of the entries; the next `apply` drops their tables, and asks first, as it does for any model taken out.
- An entry that is still used, such as an action another action calls, stops `remove module`: `check` names what uses it.

## What a feature brings with it

A feature stands on parts of the app it may not have yet, and `add module` sees to them:

- The [primitives](spec.md#app) it calls on are turned on, each with the provider a new app would have: `mail` for a notification sent by mail, `queue` for a job or notification that is queued, `scheduler` for a schedule, `search` for a searchable model and `storage` for a file or image field. One the app has already is kept as it is.
- Its records are served through the app's API: the one its pages use, else its first. An app with no API is given one, `v1`, signed into with a token.
- Its pages are added once the app has pages. In an app without them yet, `add module` again after `highlevel add ui` adds them.
- A model of the app's own with the name of one it adds stops it, with the `rename` that clears the way.

## The catalogue

Each module's action tests are played in the dry run, as the PHPUnit tests of a Laravel app, and by [`highlevel conform`](conformance.md) against the app in PHP, Go and Rust. CI adds every module to one app in each language and holds all three to the same cases.

### Features

| Module | What it does | What it adds | Reads from .env |
| --- | --- | --- | --- |
| `teams` · Accounts | Teams of users with roles, invitations by email, and handing a team over. | Team, Membership, Invitation; InviteToTeam, AcceptInvitation, RemoveMember, HandOverTeam; the invitation email; the Join a team page; expired invitations cleared nightly | `APP_URL` |
| `activity` · Operations | A record of who did what in the app, kept ninety days, for the admins and for each person's own. | Activity; RecordActivity, PruneActivity; the admins' log, filtered by who, what and which model, and each person's own entries; entries over ninety days old cleared nightly | — |
| `settings` · Operations | Settings the admins change while the app runs, read anywhere with a fallback. | AppSetting; SettingValue, ChangeSetting; the admins' settings pages; the API's `value` endpoint for the ones marked public | — |
| `flags` · Operations | Turn a feature on for everyone, for a share of people, or for one person, without a deploy. | Flag, FlagOverride; FlagOnFor, FlagOn, SetFlagFor; the admins' flag pages; the API's `check` endpoint for the front end | — |
| `subscriptions` · Billing | Plans with a price, a period and a trial; subscriptions that start, renew, change plan, cancel and end. | Plan, Subscription; Subscribe, RenewSubscription, CancelSubscription, ResumeSubscription, SwapPlan, EndSubscriptions; the email when one ends; lapsed subscriptions ended every hour | — |
| `wallets` · Billing | A balance of credits for each person, with every credit, debit and transfer kept as an entry. | Wallet, WalletEntry; WalletOf, CreditWallet, DebitWallet, SendCredits, MyWallet; the API's `mine` endpoint | — |
| `comments` · Content | Comments on any record of the app, with replies, editing, and hiding by the admins. | Comment; AddComment, CommentsOn, EditComment, HideComment; the API's `thread` endpoint; the email when someone replies | — |
| `reviews` · Content | Ratings from one to five with a few words, one a person for each record, and the average. | Review; LeaveReview, ReviewsOf, RatingOf, HideReview; the API's `of` and `rating` endpoints | — |
| `coupons` · Billing | Codes that take a share or an amount off, with an end date, a limit, and one use a person. | Coupon, Redemption; ValidCoupon, CouponDiscount, PriceWithCoupon, RedeemCoupon; the API's `price` and `redeem` endpoints; the admins' coupon pages | — |
| `tickets` · Support | A help desk: people open tickets, the admins answer them, and quiet ones close themselves. | Ticket, TicketReply; OpenTicket, ReplyToTicket, CloseTicket, RepliesOn, CloseQuietTickets; the email when an admin answers; quiet tickets closed nightly | — |
| `bookings` · Scheduling | Book a room, a table or someone's time: no double booking, cancelling, and a reminder the day before. | Bookable, Booking; Book, CancelBooking, TakenBetween, RemindBookings; the API's `taken` endpoint; the reminder email, sent hourly for the next day | — |
| `follows` · Social | People follow one another: who follows whom, who follows back, and an email for each new follower. | Follow; FollowUser, UnfollowUser, FollowersOf, FollowedBy, FollowsBack; the API's `follow`, `unfollow`, `followers`, `following` and `mutual` endpoints; the email to the person followed | — |
| `favorites` · Social | People keep the records they like, such as products or posts, and each record says how many keep it. | Favorite; AddFavorite, RemoveFavorite, ToggleFavorite, MyFavorites, FavoriteCount; the API's `favorite`, `unfavorite`, `toggle`, `mine` and `count` endpoints | — |
| `tasks` · Productivity | To-dos with someone to do them, a priority and a due date: started, done and reopened, with an email when one is handed over and a day before it is due. | Task; AddTask, AssignTask, StartTask, CompleteTask, ReopenTask, MyTasks, RemindDueTasks; the email when a task is handed over, and a day before it is due, from a check every hour | — |
| `invoices` · Billing | Invoices with lines and a total, numbered without gaps as they are issued, then paid or voided, with an email when one is ready. | Invoice, InvoiceLine; DraftInvoice, AddInvoiceLine, IssueInvoice, PayInvoice, VoidInvoice, OverdueInvoices, MyInvoices, InvoiceLines; the email when one is issued | — |
| `polls` · Content | A question with answers to choose from: one vote a person, a closing time, and the results. | Poll, PollOption, PollVote; StartPoll, Vote, ClosePoll, PollResults; the API's `start`, `vote`, `close` and `results` endpoints | — |

### Integrations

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

## Credits

The features are written from nothing as Highlevel entries, in PHP, Go and Rust alike, and none of these packages' code is in them. What each one does, and how, follows the packages Laravel developers reach for most when they build it themselves, as Packagist counts them. With thanks to their authors.

| Feature | Follows the design of | Licence |
| --- | --- | --- |
| `teams` | [laravel/jetstream](https://github.com/laravel/jetstream), [mpociot/teamwork](https://github.com/mpociot/teamwork) | MIT |
| `activity` | [spatie/laravel-activitylog](https://github.com/spatie/laravel-activitylog) | MIT |
| `settings` | [spatie/laravel-settings](https://github.com/spatie/laravel-settings) | MIT |
| `flags` | [laravel/pennant](https://github.com/laravel/pennant) | MIT |
| `subscriptions` | [laravelcm/laravel-subscriptions](https://github.com/laravelcm/laravel-subscriptions), [rinvex/laravel-subscriptions](https://github.com/rinvex/laravel-subscriptions), [laravel/cashier](https://github.com/laravel/cashier-stripe) | MIT |
| `wallets` | [bavix/laravel-wallet](https://github.com/bavix/laravel-wallet) | MIT |
| `comments` | [beyondcode/laravel-comments](https://github.com/beyondcode/laravel-comments) | MIT |
| `reviews` | [codebyray/laravel-review-rateable](https://github.com/codebyray/laravel-review-rateable), [willvincent/laravel-rateable](https://github.com/willvincent/laravel-rateable) | MIT |
| `coupons` | [zgabievi/laravel-promocodes](https://github.com/zgabievi/laravel-promocodes), [frittenkeez/laravel-vouchers](https://github.com/FrittenKeeZ/laravel-vouchers) | MIT |
| `tickets` | [coderflex/laravel-ticket](https://github.com/coderflexx/laravel-ticket), [kordy/ticketit](https://github.com/thekordy/ticketit) | MIT |
| `bookings` | [laraveljutsu/zap](https://github.com/ludoguenet/laravel-zap), [rinvex/laravel-bookings](https://github.com/rinvex/laravel-bookings) | MIT |
| `follows` | [overtrue/laravel-follow](https://github.com/overtrue/laravel-follow) | MIT |
| `favorites` | [overtrue/laravel-favorite](https://github.com/overtrue/laravel-favorite), [christiankuri/laravel-favorite](https://github.com/ChristianKuri/laravel-favorite) | MIT |
| `invoices` | [elegantly/laravel-invoices](https://github.com/ElegantEngineeringTech/laravel-invoices), [laraveldaily/laravel-invoices](https://github.com/LaravelDaily/laravel-invoices) | MIT; GPL-3.0 |
| `polls` | [inani/larapoll](https://github.com/akiyamaSM/larapoll) | MIT |

`tasks` follows no one package: it is the to-do list most apps write for themselves. Each feature names its packages in its `module.json` (`credits`), and `highlevel modules <name>` and its page in the console show them. An integration speaks to its service's own API, as that service's documentation describes it; each names its documentation in `docs`.
