//! Modules: prebuilt, tested entries kept in the binary and added to a
//! project when it asks for one. A feature is a part of an app, such as
//! teams with their invitations: models, their API and pages, and the work on
//! them. An integration speaks to a service apps often use, such as Stripe,
//! Slack or Claude.
//!
//! A module is entries like any others: models, actions written in steps with
//! their tests, notifications, jobs and schedules. Added,
//! they live in `highlevel/modules/<name>/`, beside a `module.json` that says
//! which module and version they came from and holds the SHA-256 of each file
//! as it was written. So a file changed by hand since is neither overwritten
//! by a newer version nor taken out unasked.

use crate::ops::{self, Ctx, Edit, Failure};
use crate::source::{pretty, ModuleDecl, Source};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

/// One module as the binary holds it: its manifest and its files, by their
/// path under the module's folder.
pub struct Packed {
    pub name: &'static str,
    manifest: &'static str,
    files: &'static [(&'static str, &'static str)],
}

macro_rules! packed {
    ($name:literal: $($file:literal),* $(,)?) => {
        Packed {
            name: $name,
            manifest: include_str!(concat!("modules/", $name, "/module.json")),
            files: &[$(($file, include_str!(concat!("modules/", $name, "/", $file)))),*],
        }
    };
}

/// Every module, in the order the catalogue lists them.
pub const CATALOGUE: &[Packed] = &[
    // Features: parts of an app, with their models, pages and the work on them.
    packed!("teams": "actions/AcceptInvitation.json", "actions/HandOverTeam.json", "actions/InviteToTeam.json", "actions/PruneInvitations.json", "actions/RemoveMember.json", "controllers/InvitationController.json", "controllers/MembershipController.json", "controllers/TeamController.json", "events/TeamCreated.json", "jobs/AddTeamOwner.json", "jobs/ClearExpiredInvitations.json", "listeners/AddOwnerToNewTeam.json", "models/Invitation.json", "models/Membership.json", "models/Team.json", "notifications/TeamInvitation.json", "pages/JoinTeam.json", "policies/InvitationPolicy.json", "policies/MembershipPolicy.json", "policies/TeamPolicy.json", "requests/StoreTeamRequest.json", "requests/UpdateMembershipRequest.json", "requests/UpdateTeamRequest.json", "resources/InvitationResource.json", "resources/MembershipResource.json", "resources/TeamResource.json", "schedules/teams.json"),
    packed!("activity": "actions/PruneActivity.json", "actions/RecordActivity.json", "controllers/ActivityController.json", "jobs/ClearOldActivity.json", "models/Activity.json", "policies/ActivityPolicy.json", "resources/ActivityResource.json", "schedules/activity.json"),
    packed!("settings": "actions/ChangeSetting.json", "actions/PublicSetting.json", "actions/SettingValue.json", "controllers/AppSettingController.json", "models/AppSetting.json", "policies/AppSettingPolicy.json", "requests/StoreAppSettingRequest.json", "requests/UpdateAppSettingRequest.json", "resources/AppSettingResource.json"),
    packed!("flags": "actions/FlagOn.json", "actions/FlagOnFor.json", "actions/SetFlagFor.json", "controllers/FlagController.json", "controllers/FlagOverrideController.json", "models/Flag.json", "models/FlagOverride.json", "policies/FlagOverridePolicy.json", "policies/FlagPolicy.json", "requests/StoreFlagRequest.json", "requests/UpdateFlagOverrideRequest.json", "requests/UpdateFlagRequest.json", "resources/FlagOverrideResource.json", "resources/FlagResource.json"),
    packed!("subscriptions": "actions/CancelSubscription.json", "actions/EndSubscriptions.json", "actions/RenewSubscription.json", "actions/ResumeSubscription.json", "actions/Subscribe.json", "actions/SwapPlan.json", "controllers/PlanController.json", "controllers/SubscriptionController.json", "jobs/EndLapsedSubscriptions.json", "models/Plan.json", "models/Subscription.json", "notifications/SubscriptionEnded.json", "policies/PlanPolicy.json", "policies/SubscriptionPolicy.json", "requests/StorePlanRequest.json", "requests/UpdatePlanRequest.json", "resources/PlanResource.json", "resources/SubscriptionResource.json", "schedules/subscriptions.json"),
    packed!("wallets": "actions/CreditWallet.json", "actions/DebitWallet.json", "actions/MyWallet.json", "actions/SendCredits.json", "actions/WalletOf.json", "controllers/WalletController.json", "controllers/WalletEntryController.json", "models/Wallet.json", "models/WalletEntry.json", "policies/WalletEntryPolicy.json", "policies/WalletPolicy.json", "resources/WalletEntryResource.json", "resources/WalletResource.json"),
    packed!("comments": "actions/AddComment.json", "actions/CommentsOn.json", "actions/EditComment.json", "actions/HideComment.json", "controllers/CommentController.json", "models/Comment.json", "notifications/CommentReplied.json", "policies/CommentPolicy.json", "resources/CommentResource.json"),
    packed!("reviews": "actions/HideReview.json", "actions/LeaveReview.json", "actions/RatingOf.json", "actions/ReviewsOf.json", "controllers/ReviewController.json", "models/Review.json", "policies/ReviewPolicy.json", "resources/ReviewResource.json"),
    packed!("coupons": "actions/CouponDiscount.json", "actions/PriceWithCoupon.json", "actions/RedeemCoupon.json", "actions/ValidCoupon.json", "controllers/CouponController.json", "controllers/RedemptionController.json", "models/Coupon.json", "models/Redemption.json", "policies/CouponPolicy.json", "policies/RedemptionPolicy.json", "requests/StoreCouponRequest.json", "requests/UpdateCouponRequest.json", "resources/CouponResource.json", "resources/RedemptionResource.json"),
    packed!("tickets": "actions/CloseQuietTickets.json", "actions/CloseTicket.json", "actions/OpenTicket.json", "actions/RepliesOn.json", "actions/ReplyToTicket.json", "controllers/TicketController.json", "controllers/TicketReplyController.json", "jobs/CloseQuietWeekOld.json", "models/Ticket.json", "models/TicketReply.json", "notifications/TicketAnswered.json", "policies/TicketPolicy.json", "policies/TicketReplyPolicy.json", "resources/TicketReplyResource.json", "resources/TicketResource.json", "schedules/tickets.json"),
    packed!("bookings": "actions/Book.json", "actions/CancelBooking.json", "actions/RemindBookings.json", "actions/TakenBetween.json", "controllers/BookableController.json", "controllers/BookingController.json", "jobs/SendBookingReminders.json", "models/Bookable.json", "models/Booking.json", "notifications/BookingReminder.json", "policies/BookablePolicy.json", "policies/BookingPolicy.json", "requests/StoreBookableRequest.json", "requests/UpdateBookableRequest.json", "resources/BookableResource.json", "resources/BookingResource.json", "schedules/bookings.json"),
    packed!("follows": "actions/FollowUser.json", "actions/FollowedBy.json", "actions/FollowersOf.json", "actions/FollowsBack.json", "actions/UnfollowUser.json", "controllers/FollowController.json", "models/Follow.json", "notifications/NewFollower.json", "policies/FollowPolicy.json", "resources/FollowResource.json"),
    packed!("favorites": "actions/AddFavorite.json", "actions/FavoriteCount.json", "actions/MyFavorites.json", "actions/RemoveFavorite.json", "actions/ToggleFavorite.json", "controllers/FavoriteController.json", "models/Favorite.json", "policies/FavoritePolicy.json", "resources/FavoriteResource.json"),
    packed!("tasks": "actions/AddTask.json", "actions/AssignTask.json", "actions/CompleteTask.json", "actions/MyTasks.json", "actions/RemindDueTasks.json", "actions/ReopenTask.json", "actions/StartTask.json", "controllers/TaskController.json", "jobs/SendTaskReminders.json", "models/Task.json", "notifications/TaskAssigned.json", "notifications/TaskDue.json", "policies/TaskPolicy.json", "requests/UpdateTaskRequest.json", "resources/TaskResource.json", "schedules/tasks.json"),
    packed!("invoices": "actions/AddInvoiceLine.json", "actions/DraftInvoice.json", "actions/InvoiceLines.json", "actions/IssueInvoice.json", "actions/MyInvoices.json", "actions/OverdueInvoices.json", "actions/PayInvoice.json", "actions/VoidInvoice.json", "controllers/InvoiceController.json", "controllers/InvoiceLineController.json", "models/Invoice.json", "models/InvoiceLine.json", "notifications/InvoiceIssued.json", "policies/InvoiceLinePolicy.json", "policies/InvoicePolicy.json", "resources/InvoiceLineResource.json", "resources/InvoiceResource.json"),
    packed!("polls": "actions/ClosePoll.json", "actions/PollResults.json", "actions/StartPoll.json", "actions/Vote.json", "controllers/PollController.json", "controllers/PollOptionController.json", "controllers/PollVoteController.json", "models/Poll.json", "models/PollOption.json", "models/PollVote.json", "policies/PollOptionPolicy.json", "policies/PollPolicy.json", "policies/PollVotePolicy.json", "resources/PollOptionResource.json", "resources/PollResource.json", "resources/PollVoteResource.json"),
    // Integrations: actions that speak to a service.
    packed!("stripe": "actions/StripeCheckout.json", "actions/StripePaid.json", "actions/StripeRefund.json"),
    packed!("paddle": "actions/PaddleCheckout.json", "actions/PaddlePaid.json"),
    packed!("lemonsqueezy": "actions/LemonCheckout.json", "actions/LemonPaid.json"),
    packed!("slack": "actions/SlackPost.json"),
    packed!("discord": "actions/DiscordPost.json"),
    packed!("telegram": "actions/TelegramSend.json"),
    packed!("twilio": "actions/TwilioSms.json"),
    packed!("whatsapp": "actions/WhatsAppText.json", "actions/WhatsAppTemplate.json"),
    packed!("onesignal": "actions/PushNotify.json"),
    packed!("mailchimp": "actions/MailchimpSubscribe.json"),
    packed!("hubspot": "actions/HubSpotContact.json"),
    packed!("claude": "actions/ClaudeAsk.json", "actions/ClaudeAskWith.json"),
    packed!("turnstile": "actions/TurnstilePassed.json"),
    packed!("webhooks": "actions/WebhookSend.json"),
    packed!("github": "actions/GitHubIssue.json"),
    packed!("linear": "actions/LinearIssue.json"),
    packed!("gravatar": "actions/GravatarUrl.json", "actions/GravatarName.json"),
    packed!("notion": "actions/NotionPage.json"),
    packed!("airtable": "actions/AirtableAdd.json", "actions/AirtableFind.json"),
    packed!("calendar": "actions/CalendarInvite.json", "actions/CalendarLink.json"),
    packed!("posthog": "actions/PostHogCapture.json", "actions/PostHogFlag.json"),
    packed!("mapbox": "actions/MapboxAddress.json", "actions/MapboxCoordinates.json"),
    packed!("ipinfo": "actions/IpCountry.json"),
    packed!("frankfurter": "actions/CurrencyRate.json", "actions/CurrencyConvert.json"),
    packed!("vat": "actions/VatNumberValid.json"),
];

/// Where the modules of a project are written.
pub const DIR: &str = "highlevel/modules";

impl Packed {
    /// What the module is, as its manifest says.
    pub fn decl(&self) -> ModuleDecl {
        let mut value: Value = serde_json::from_str(self.manifest).expect("a module's manifest is JSON");
        if let Some(object) = value.as_object_mut() {
            object.shift_remove("kind");
        }
        serde_json::from_value(value).expect("a module's manifest is a module")
    }

    /// Its entries as `modules` lists them: kind and name, and for an action
    /// what it takes, what it gives back and how many tests it carries.
    pub fn described(&self) -> Vec<Value> {
        let mut out = Vec::new();
        for (entry, (kind, name)) in self.all().iter().filter(|e| e["kind"].is_string()).zip(self.entries()) {
            let mut one = json!({ "kind": kind, "name": name });
            match kind.as_str() {
                "model" => {
                    let fields: Vec<String> = entry["fields"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|f| {
                            let ty = match f["type"].as_str().unwrap_or_default() {
                                "belongs_to" => f["model"].as_str().unwrap_or_default().to_string(),
                                "has_many" => format!("{} list", f["model"].as_str().unwrap_or_default()),
                                other => other.to_string(),
                            };
                            format!("{}: {ty}{}", f["name"].as_str().unwrap_or_default(), if f["optional"] == true { "?" } else { "" })
                        })
                        .collect();
                    one["fields"] = json!(fields);
                }
                "controller" => {
                    one["model"] = entry["model"].clone();
                    let endpoints: Vec<&str> = entry["endpoints"].as_array().into_iter().flatten().filter_map(|e| e["name"].as_str()).collect();
                    one["endpoints"] = json!(endpoints);
                }
                "notification" => one["to"] = json!(entry["to"].as_str().unwrap_or("User")),
                "schedule" => one["when"] = entry["when"].clone(),
                "action" => {
                    let params: Vec<String> = entry["params"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|p| format!("{}: {}{}", p["name"].as_str().unwrap_or_default(), p["type"].as_str().unwrap_or_default(), if p["optional"] == true { "?" } else { "" }))
                        .collect();
                    one["params"] = json!(params);
                    one["returns"] = entry["returns"]["type"].clone();
                    one["tests"] = json!(entry["tests"].as_array().map_or(0, Vec::len));
                }
                _ => {}
            }
            out.push(one);
        }
        out
    }

    /// The names of the entries it adds, by kind: `action` → `StripeRefund`.
    /// A model's page is named for its model and view (`Team.list`), a
    /// form for its model, a schedule for its job.
    pub fn entries(&self) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for entry in self.all() {
            let Some(kind) = entry["kind"].as_str() else { continue };
            let name = match kind {
                "page" if entry["name"].is_null() => format!("{}.{}", entry["resource"].as_str().unwrap_or_default(), entry["view"].as_str().unwrap_or_default()),
                "form" => entry["model"].as_str().unwrap_or_default().to_string(),
                "schedule" => entry["job"].as_str().unwrap_or_default().to_string(),
                _ => entry["name"].as_str().unwrap_or_default().to_string(),
            };
            out.push((kind.to_string(), name));
        }
        out
    }

    /// Every entry of its files, in their order.
    fn all(&self) -> Vec<Value> {
        let mut out = Vec::new();
        for (_, text) in self.files {
            match serde_json::from_str(text).unwrap_or(Value::Null) {
                Value::Array(list) => out.extend(list),
                one => out.push(one),
            }
        }
        out
    }

    /// Whether it serves records through an API: then the app needs one.
    fn serves(&self) -> bool {
        self.all().iter().any(|e| matches!(e["kind"].as_str(), Some("controller" | "request" | "resource")))
    }

    /// The primitives its steps call on, with the provider each is given
    /// when the app has none: a module that sends requests needs `http`.
    fn primitives(&self) -> Vec<(&'static str, &'static str)> {
        let mut uses: Vec<&'static str> = Vec::new();
        for f in crate::stdlib::FUNCTIONS.iter().filter(|f| f.uses.is_some()) {
            let quoted = format!("\"{}\"", f.name);
            if self.files.iter().any(|(_, text)| text.contains(&quoted)) {
                uses.push(f.uses.unwrap_or_default());
            }
        }
        // What its entries do: mail, a queue, a schedule, search and files.
        for entry in self.all() {
            match entry["kind"].as_str().unwrap_or_default() {
                "notification" => {
                    let via: Vec<&str> = entry["via"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                    if via.is_empty() || via.contains(&"mail") {
                        uses.push("mail");
                    }
                    if entry["queued"] == true {
                        uses.push("queue");
                    }
                }
                "job" if entry["run"].as_str() != Some("sync") => uses.push("queue"),
                "schedule" => uses.push("scheduler"),
                "model" => {
                    if entry["searchable"].as_array().is_some_and(|s| !s.is_empty()) {
                        uses.push("search");
                    }
                    if entry["fields"].as_array().into_iter().flatten().any(|f| matches!(f["type"].as_str(), Some("file" | "image"))) {
                        uses.push("storage");
                    }
                }
                _ => {}
            }
        }
        let mut out: Vec<(&'static str, &'static str)> = Vec::new();
        for primitive in uses {
            if !out.iter().any(|(p, _)| *p == primitive) {
                out.push((primitive, provider(primitive)));
            }
        }
        out
    }
}

/// The provider a primitive is given when a module turns it on.
fn provider(primitive: &str) -> &'static str {
    match primitive {
        "storage" => "local",
        "cache" => "file",
        "mail" => "log",
        "queue" => "database",
        "scheduler" => "cron",
        "search" => "database",
        _ => "laravel",
    }
}

pub fn find(name: &str) -> Option<&'static Packed> {
    CATALOGUE.iter().find(|m| m.name == name)
}

fn folder(name: &str) -> String {
    format!("{DIR}/{name}")
}

fn hash(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// How a module stands in the project: not added, added as the catalogue
/// has it, or added at an older version; and the files changed by hand or gone.
pub fn standing(source: &Source, files: &std::collections::BTreeMap<String, String>, packed: &Packed) -> Value {
    let Some(added) = source.modules.iter().find(|m| m.name == packed.name) else {
        return json!({ "added": false });
    };
    let base = folder(packed.name);
    let mut changed = Vec::new();
    let mut gone = Vec::new();
    for (rel, sum) in &added.files {
        match files.get(&format!("{base}/{rel}")) {
            Some(text) if hash(text) != *sum => changed.push(rel.clone()),
            Some(_) => {}
            None => gone.push(rel.clone()),
        }
    }
    let latest = packed.decl().version;
    json!({ "added": true, "version": added.version, "update": added.version != latest, "changed": changed, "gone": gone })
}

/// Whether a module of the catalogue reads this setting.
pub fn reads(name: &str) -> bool {
    CATALOGUE.iter().any(|packed| packed.decl().settings.iter().any(|s| s.name == name))
}

/// The catalogue, each module with how it stands in the project, and which
/// of its settings the project's `.env` gives a value: their names alone.
pub fn list(source: Option<&Source>, files: Option<&std::collections::BTreeMap<String, String>>, env: Option<&str>) -> Value {
    let modules: Vec<Value> = CATALOGUE
        .iter()
        .map(|packed| {
            let decl = packed.decl();
            let mut out = serde_json::to_value(&decl).unwrap_or(Value::Null);
            if let Some(object) = out.as_object_mut() {
                object.remove("files");
                object.insert("type".into(), json!(decl.r#type));
                object.insert("entries".into(), Value::Array(packed.described()));
                if let (Some(source), Some(files)) = (source, files) {
                    let mut project = standing(source, files, packed);
                    let set: Vec<&str> = decl.settings.iter().map(|s| s.name.as_str()).filter(|name| crate::doctor::env_sets(env, name)).collect();
                    project["set"] = json!(set);
                    project["env"] = json!(env.is_some());
                    object.insert("project".into(), project);
                }
            }
            out
        })
        .collect();
    json!({ "ok": true, "modules": modules })
}

/// The catalogue as text, for the terminal: by category, what each does,
/// and which are added.
pub fn render(list: &Value) -> String {
    let mut out = String::new();
    let mut category = "";
    let modules = list["modules"].as_array().cloned().unwrap_or_default();
    let mut sorted: Vec<&Value> = modules.iter().collect();
    sorted.sort_by_key(|m| (m["type"] != "feature", m["category"].as_str().unwrap_or_default().to_string()));
    let mut kind = "";
    // Every summary starts in one column, past the longest name.
    let wide = sorted.iter().map(|m| m["name"].as_str().unwrap_or_default().len()).max().unwrap_or(0).max(10);
    for m in sorted {
        let this_kind = if m["type"] == "feature" { "Features: parts of the app, with their models, pages and tests" } else { "Integrations: actions that speak to a service" };
        if this_kind != kind {
            out.push_str(&format!("{}{this_kind}\n\n", if kind.is_empty() { "" } else { "\n" }));
            kind = this_kind;
            category = "";
        }
        let this = m["category"].as_str().unwrap_or_default();
        if this != category {
            out.push_str(&format!("{}{this}\n", if category.is_empty() { "" } else { "\n" }));
            category = this;
        }
        let project = &m["project"];
        let mark = match (project["added"].as_bool(), project["update"].as_bool()) {
            (Some(true), Some(true)) => format!("  added at {}, {} is out", project["version"].as_str().unwrap_or_default(), m["version"].as_str().unwrap_or_default()),
            (Some(true), _) => "  added".to_string(),
            _ => String::new(),
        };
        out.push_str(&format!("  {:<wide$}  {}{mark}\n", m["name"].as_str().unwrap_or_default(), m["summary"].as_str().unwrap_or_default()));
    }
    out.push_str("\nAdd one with `highlevel add module <name>`; `highlevel modules <name>` says what it adds and reads.\n");
    out
}

/// One module as text: what it adds, the settings it reads and where they are found.
pub fn render_one(m: &Value) -> String {
    let mut out = format!("{} {} ({})\n\n{}\n", m["title"].as_str().unwrap_or_default(), m["version"].as_str().unwrap_or_default(), m["category"].as_str().unwrap_or_default(), m["summary"].as_str().unwrap_or_default());
    if let Some(about) = m["about"].as_str() {
        out.push_str(&format!("\n{about}\n"));
    }
    out.push_str("\nIt adds:\n");
    // Models and what works on them first; what serves them over the API last.
    const ORDER: [&str; 14] = ["model", "action", "notification", "job", "event", "listener", "schedule", "command", "page", "form", "controller", "request", "resource", "policy"];
    let mut entries: Vec<&Value> = m["entries"].as_array().into_iter().flatten().collect();
    entries.sort_by_key(|e| ORDER.iter().position(|k| e["kind"] == *k).unwrap_or(ORDER.len()));
    for e in entries {
        let fields: Vec<&str> = e["fields"].as_array().into_iter().flatten().filter_map(Value::as_str).filter_map(|f| f.split(':').next()).collect();
        let more = match e["when"].as_str() {
            Some(when) => format!(", {when}"),
            None if fields.is_empty() => String::new(),
            None => format!(": {}", fields.join(", ")),
        };
        out.push_str(&format!("  {} {}{more}\n", e["kind"].as_str().unwrap_or_default(), e["name"].as_str().unwrap_or_default()));
    }
    let settings = m["settings"].as_array().cloned().unwrap_or_default();
    if !settings.is_empty() {
        out.push_str("\nIt reads from .env:\n");
        let set: Vec<&str> = m["project"]["set"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let env = m["project"]["env"].as_bool();
        for s in &settings {
            let name = s["name"].as_str().unwrap_or_default();
            let mark = match env {
                Some(true) if set.contains(&name) => "  (set)",
                Some(_) => "  (not set yet)",
                None => "",
            };
            out.push_str(&format!("  {:<24} {}{mark}\n", name, s["about"].as_str().unwrap_or_default()));
            if let Some(found) = s["where"].as_str() {
                out.push_str(&format!("  {:<24} {found}\n", ""));
            }
        }
    }
    if let Some(docs) = m["docs"].as_str() {
        out.push_str(&format!("\nThe service's own documentation: {docs}\n"));
    }
    let credits = m["credits"].as_array().cloned().unwrap_or_default();
    if !credits.is_empty() {
        out.push_str("\nIt follows the design of these packages, with thanks to their authors; none of their code is in it:\n");
        for c in &credits {
            out.push_str(&format!("  {:<34} {} licence, {}\n", c["name"].as_str().unwrap_or_default(), c["licence"].as_str().unwrap_or_default(), c["url"].as_str().unwrap_or_default()));
        }
    }
    let project = &m["project"];
    out.push_str(&match project["added"].as_bool() {
        Some(true) => format!("\nAdded at {}. `highlevel remove module {}` takes it out.\n", project["version"].as_str().unwrap_or_default(), m["name"].as_str().unwrap_or_default()),
        Some(false) => format!("\n`highlevel add module {}` adds it.\n", m["name"].as_str().unwrap_or_default()),
        None => String::new(),
    });
    out
}

/// What is said of a module the catalogue does not have.
pub fn no_such(name: &str) -> String {
    let hint = crate::check::suggest(name, CATALOGUE.iter().map(|m| m.name)).map(|s| format!(" {}", capital(&s))).unwrap_or_default();
    format!("There is no module `{name}`.{hint} `highlevel modules` lists them.")
}

fn unknown(name: &str) -> Failure {
    Failure::Usage(no_such(name))
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map(|c| c.to_uppercase().collect::<String>() + chars.as_str()).unwrap_or_default()
}

/// The file of an entry of the app's own by this kind and name, if it has one.
fn declared(source: &Source, kind: &str, name: &str) -> Option<String> {
    let file = |f: &str| Some(f.to_string());
    match kind {
        "model" => source.model(name).and_then(|e| file(&e.file)),
        "action" => source.action(name).and_then(|e| file(&e.file)),
        "job" => source.job(name).and_then(|e| file(&e.file)),
        "notification" => source.notification(name).and_then(|e| file(&e.file)),
        "event" => source.event(name).and_then(|e| file(&e.file)),
        "service" => source.service(name).and_then(|e| file(&e.file)),
        "policy" => source.policies.iter().find(|e| e.name == name).and_then(|e| file(&e.file)),
        "listener" => source.listeners.iter().find(|e| e.name == name).and_then(|e| file(&e.file)),
        "command" => source.commands.iter().find(|e| e.name == name).and_then(|e| file(&e.file)),
        "request" => source.requests.iter().find(|e| e.name == name).and_then(|e| file(&e.file)),
        "resource" => source.resources.iter().find(|e| e.name == name).and_then(|e| file(&e.file)),
        "controller" => source.controllers.iter().find(|e| e.name == name).and_then(|e| file(&e.file)),
        "form" => source.forms.iter().find(|e| e.model == name).and_then(|e| file(&e.file)),
        "page" => source
            .pages
            .iter()
            .find(|p| p.name.as_deref() == Some(name) || p.resource.as_ref().zip(p.view.as_ref()).is_some_and(|(r, v)| format!("{r}.{v}") == name))
            .and_then(|e| file(&e.file)),
        _ => None,
    }
}

/// Whether a file holds pages and forms alone, which are drawn only when the app has pages.
fn drawn(text: &str) -> bool {
    let entries = match serde_json::from_str(text).unwrap_or(Value::Null) {
        Value::Array(list) => list,
        one => vec![one],
    };
    !entries.is_empty() && entries.iter().all(|e| matches!(e["kind"].as_str(), Some("page" | "form")))
}

/// A file as it is written for this app: its API entries for the app's API.
fn written_for(text: &str, api: Option<&str>) -> String {
    let Some(api) = api.filter(|api| *api != "v1") else { return text.to_string() };
    if !text.contains("\"api\"") {
        return text.to_string();
    }
    let mut value: Value = serde_json::from_str(text).unwrap_or(Value::Null);
    let entries: Vec<&mut Value> = match &mut value {
        Value::Array(list) => list.iter_mut().collect(),
        one => vec![one],
    };
    for entry in entries {
        if let Some(Value::String(at)) = entry.get_mut("api") {
            *at = api.to_string();
        }
    }
    pretty(&value)
}

/// Add a module, or bring one added before up to the catalogue's version.
/// A file changed by hand since it was added is kept unless `force`.
pub fn add(ctx: &Ctx, name: &str, force: bool) -> Result<Edit, Failure> {
    let packed = find(name).ok_or_else(|| unknown(name))?;
    let decl = packed.decl();
    let base = folder(name);
    let manifest_path = format!("{base}/module.json");
    let before = ctx.source.modules.iter().find(|m| m.name == name);
    // An entry of the app's own with a name the module uses would be declared twice.
    // A model is named first: what else clashes usually comes with it.
    let mut entries = packed.entries();
    entries.sort_by_key(|(kind, _)| kind != "model");
    for (kind, entry) in &entries {
        let Some(file) = declared(ctx.source, kind, entry).filter(|file| !file.starts_with(&format!("{base}/"))) else { continue };
        let a = if matches!(kind.as_str(), "action" | "event") { "an" } else { "a" };
        let then = if matches!(kind.as_str(), "model" | "action" | "job" | "notification") {
            format!("Rename yours first: `highlevel rename {kind} {entry} <new name>`.")
        } else {
            "Take yours out or rename it first.".to_string()
        };
        return Err(Failure::Usage(format!("The app has {a} {kind} `{entry}` of its own, in {file}, and {} adds one of that name. {then}", decl.title)));
    }
    // What it serves goes through the app's API: the pages' own, else the first.
    let app_api = ctx.source.ui.as_ref().and_then(|u| u.api.clone()).or_else(|| ctx.source.app.as_ref().and_then(|a| a.apis.first().map(|api| api.version.clone())));
    let serves = packed.serves();
    let api = serves.then(|| app_api.clone().unwrap_or_else(|| "v1".to_string()));
    let pages = ctx.source.ui.is_some();
    let wanted: Vec<(&str, String)> = packed.files.iter().filter(|(_, text)| pages || !drawn(text)).map(|(rel, text)| (*rel, written_for(text, api.as_deref()))).collect();
    let mut files = Vec::new();
    let mut kept = Vec::new();
    for (rel, text) in &wanted {
        let path = format!("{base}/{rel}");
        match ctx.files.get(&path) {
            Some(now) if now == text => {}
            Some(now) => {
                let as_added = before.and_then(|b| b.files.get(*rel)).is_some_and(|sum| *sum == hash(now));
                if as_added || force {
                    files.push((path, text.clone()));
                } else {
                    kept.push(path);
                }
            }
            None => files.push((path, text.clone())),
        }
    }
    if !kept.is_empty() {
        return Err(Failure::Usage(format!(
            "{} {} changed since {} was added, and adding it again would write over {}. `--force` writes over {}; or keep yours and leave the module as it is.",
            ops::and_list(&kept),
            if kept.len() == 1 { "was" } else { "were" },
            decl.title,
            if kept.len() == 1 { "it" } else { "them" },
            if kept.len() == 1 { "it" } else { "them" },
        )));
    }
    // The files an older version had and this one has not go, unless they were changed.
    let mut delete = Vec::new();
    let mut notes = Vec::new();
    if let Some(before) = before {
        for (rel, sum) in &before.files {
            if packed.files.iter().any(|(r, _)| r == rel) {
                continue;
            }
            let path = format!("{base}/{rel}");
            match ctx.files.get(&path) {
                Some(now) if hash(now) == *sum || force => delete.push(path),
                Some(_) => notes.push(format!("{path} is no longer part of {}, and was changed since, so it stays: remove it when it is not needed.", decl.title)),
                None => {}
            }
        }
    }
    let same = before.is_some_and(|b| b.version == decl.version);
    if same && files.is_empty() && delete.is_empty() {
        return Err(Failure::Usage(format!("{} {} is added already. `highlevel modules {name}` says what it adds.", decl.title, decl.version)));
    }
    let mut written = decl.clone();
    written.files = wanted.iter().map(|(rel, text)| (rel.to_string(), hash(text))).collect();
    let mut manifest = serde_json::to_value(&written).unwrap_or(Value::Null);
    if let Value::Object(object) = &mut manifest {
        let mut ordered = Map::new();
        ordered.insert("kind".into(), json!("module"));
        ordered.extend(std::mem::take(object));
        *object = ordered;
    }
    files.insert(0, (manifest_path, pretty(&manifest)));
    // Whatever its entries call on, the app is given, and an API when it serves records.
    let missing: Vec<(&str, &str)> = packed.primitives().into_iter().filter(|(p, _)| !ctx.source.primitive(p)).collect();
    let add_api = serves && app_api.is_none();
    if !missing.is_empty() || add_api {
        let Some(app) = &ctx.source.app else {
            return Err(Failure::Usage("The project has no app entry.".into()));
        };
        files.push(ops::rewrite(ctx, &app.file, "app", None, |entry| {
            if !missing.is_empty() {
                let primitives = entry.entry("primitives").or_insert_with(|| json!({}));
                if let Value::Object(primitives) = primitives {
                    for (primitive, provider) in &missing {
                        primitives.insert(primitive.to_string(), Value::from(*provider));
                    }
                    primitives.sort_keys();
                }
            }
            if add_api {
                entry.insert("apis".into(), json!([{ "version": "v1", "auth": "token" }]));
            }
        })?);
        if !missing.is_empty() {
            let turned: Vec<String> = missing.iter().map(|(p, v)| format!("`{p}` (`{v}`)")).collect();
            notes.push(format!("The app's primitives now have {}, which {} calls on.", ops::and_list(&turned), decl.title));
        }
        if add_api {
            notes.push(format!("The app now has an API, `v1`, signed into with a token, which {} serves its records through.", decl.title));
        }
    }
    if !pages && packed.files.iter().any(|(_, text)| drawn(text)) {
        notes.push(format!("The app has no pages yet, so the pages of {} are left out: `highlevel add module {name}` again after `highlevel add ui` adds them.", decl.title));
    }
    if !decl.settings.is_empty() {
        let names: Vec<String> = decl.settings.iter().map(|s| format!("`{}`", s.name)).collect();
        let one = names.len() == 1;
        notes.push(format!("{} reads {} from .env. `apply` lists {} in .env.example, and `highlevel modules {name}` says where {} found.", decl.title, ops::and_list(&names), if one { "it" } else { "them" }, if one { "it is" } else { "each is" }));
    }
    // A feature is named by its models and what works on them; an integration by its actions.
    let named = |kind: &str| -> Vec<String> { entries.iter().filter(|(k, _)| k == kind).map(|(_, n)| n.clone()).collect() };
    let what = if decl.r#type == "feature" {
        let models = named("model");
        let actions = named("action");
        let mut said = ops::and_list(&models);
        if !actions.is_empty() {
            said.push_str(&format!(", with {}", ops::and_list(&actions)));
        }
        said
    } else {
        ops::and_list(&entries.iter().map(|(_, n)| n.clone()).collect::<Vec<_>>())
    };
    let summary = match before {
        Some(b) if b.version != decl.version => format!("module {name}, from {} to {}: {what}", b.version, decl.version),
        _ => format!("module {name} {}: {what}", decl.version),
    };
    Ok(Edit {
        files,
        delete,
        summary,
        notes,
        verb: before.filter(|b| b.version != decl.version).map(|_| "Updated").or(before.map(|_| "Restored")),
        ..Edit::default()
    })
}

/// Take a module out: its manifest and the files it added. A file changed
/// by hand since is kept unless `force`, and so is any entry that is still
/// used, which `check` would refuse to lose.
pub fn remove(ctx: &Ctx, name: &str, force: bool) -> Result<Edit, Failure> {
    let Some(added) = ctx.source.modules.iter().find(|m| m.name == name) else {
        return Err(match find(name) {
            Some(packed) => Failure::Usage(format!("{} is not added. `highlevel add module {name}` adds it.", packed.decl().title)),
            None => unknown(name),
        });
    };
    let base = folder(name);
    let mut delete = vec![added.file.clone()];
    let mut changed = Vec::new();
    for (rel, sum) in &added.files {
        let path = format!("{base}/{rel}");
        match ctx.files.get(&path) {
            Some(now) if hash(now) != *sum && !force => changed.push(path),
            Some(_) => delete.push(path),
            None => {}
        }
    }
    if !changed.is_empty() {
        return Err(Failure::Usage(format!(
            "{} {} changed since {} was added. `--force` takes {} out all the same.",
            ops::and_list(&changed),
            if changed.len() == 1 { "was" } else { "were" },
            added.title,
            if changed.len() == 1 { "it" } else { "them" },
        )));
    }
    let mut notes = Vec::new();
    if !added.settings.is_empty() {
        let names: Vec<String> = added.settings.iter().map(|s| format!("`{}`", s.name)).collect();
        notes.push(format!("{} may stay in .env; nothing reads {} now.", ops::and_list(&names), if names.len() == 1 { "it" } else { "them" }));
    }
    let models: Vec<String> = find(name).map(|p| p.entries()).unwrap_or_default().into_iter().filter(|(kind, _)| kind == "model").map(|(_, n)| format!("`{n}`")).collect();
    if !models.is_empty() {
        let one = models.len() == 1;
        notes.push(format!("The next `apply` drops the table{} of {}, with what {} hold{}, and asks first.", if one { "" } else { "s" }, ops::and_list(&models), if one { "it" } else { "they" }, if one { "s" } else { "" }));
    }
    Ok(Edit { delete, summary: format!("module {name}"), notes, ..Edit::default() })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every file in a module's folder is packed, and every packed file is in its folder.
    #[test]
    fn the_catalogue_holds_every_file_of_every_module() {
        let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src/modules"));
        let mut folders: Vec<String> = std::fs::read_dir(root).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
        folders.sort();
        let mut names: Vec<String> = CATALOGUE.iter().map(|m| m.name.to_string()).collect();
        names.sort();
        assert_eq!(folders, names, "a module's folder that the catalogue does not list, or the other way round");
        for packed in CATALOGUE {
            let decl = packed.decl();
            assert_eq!(decl.name, packed.name);
            let row = format!("| `{}` · {} | {} |", decl.name, decl.category, decl.summary);
            assert!(include_str!("../docs/modules.md").contains(&row), "docs/modules.md's catalogue has no row {row}");
            assert!(decl.files.is_empty(), "{}: the catalogue's manifest lists no files; adding a module does", packed.name);
            // A feature credits the packages it follows; an integration, the
            // service's own documentation. Each is named in the docs.
            if decl.r#type == "feature" {
                // Or the docs say it follows none, as for what most apps write for themselves.
                let none = format!("`{}` follows no one package", packed.name);
                assert!(
                    !decl.credits.is_empty() || include_str!("../docs/modules.md").contains(&none),
                    "{}: a feature names the packages whose design it follows, or the docs say it follows none",
                    packed.name
                );
            } else {
                assert!(decl.docs.as_deref().is_some_and(|d| d.starts_with("https://")), "{}: an integration names its service's documentation", packed.name);
            }
            for credit in &decl.credits {
                assert!(credit.url.starts_with("https://github.com/") && !credit.licence.is_empty(), "{}: {credit:?}", packed.name);
                let line = format!("[{}]({})", credit.name, credit.url);
                assert!(include_str!("../docs/modules.md").contains(&line), "docs/modules.md's credits have no {line}");
            }
            let mut on_disk = Vec::new();
            let mut stack = vec![root.join(packed.name)];
            while let Some(dir) = stack.pop() {
                for e in std::fs::read_dir(&dir).unwrap() {
                    let path = e.unwrap().path();
                    if path.is_dir() {
                        stack.push(path);
                    } else {
                        let rel = path.strip_prefix(root.join(packed.name)).unwrap().to_string_lossy().replace('\\', "/");
                        if rel != "module.json" {
                            on_disk.push(rel);
                        }
                    }
                }
            }
            on_disk.sort();
            let mut packed_files: Vec<String> = packed.files.iter().map(|(rel, _)| rel.to_string()).collect();
            packed_files.sort();
            assert_eq!(on_disk, packed_files, "{}: its files and the catalogue's list differ", packed.name);
            for (rel, text) in packed.files {
                assert_eq!(*text, pretty(&serde_json::from_str::<Value>(text).unwrap()), "{}/{rel} is not written as `highlevel format` writes it", packed.name);
            }
        }
    }
}
