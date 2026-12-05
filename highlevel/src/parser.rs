//! Parsing: token trees into the spec.
//!
//! A bad line produces a diagnostic and is skipped, so one run reports
//! every syntax problem in the project.

use crate::ast::*;
use crate::diag::{Diagnostic, Sources, Span};
use crate::syntax::{lex, Cur, Line, Node, Tok};

type R<T> = Result<T, Diagnostic>;

pub fn parse(sources: &Sources) -> (Spec, Vec<Diagnostic>) {
    let mut spec = Spec::default();
    let mut diags = Vec::new();
    for (file, text) in sources {
        let nodes = lex(file, text, &mut diags);
        // A `domain` line files everything declared after it in the same file.
        let mut domain: Option<String> = None;
        for node in &nodes {
            if let Err(d) = top(node, &mut spec, &mut diags, &mut domain) {
                diags.push(d);
            }
        }
    }
    (spec, diags)
}

fn first_word(line: &Line) -> &str {
    match line.toks.first().map(|t| &t.tok) {
        Some(Tok::Ident(s)) => s.as_str(),
        _ => "",
    }
}

fn top(
    node: &Node,
    spec: &mut Spec,
    diags: &mut Vec<Diagnostic>,
    domain: &mut Option<String>,
) -> R<()> {
    match first_word(&node.line) {
        "domain" => {
            no_children(node, diags);
            let mut cur = Cur::new(&node.line);
            cur.expect_kw("domain")?;
            let (name, span) = cur.ident("a domain name such as `Sales`")?;
            cur.done()?;
            let valid = name.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                && name.chars().all(|c| c.is_ascii_alphanumeric());
            if !valid {
                return Err(Diagnostic::new("name", &span, "domain names are one capitalised word")
                    .help("for example `domain Sales` or `domain CustomerCare`"));
            }
            *domain = Some(name);
            Ok(())
        }
        "app" => app(node, spec, diags),
        "primitives" => primitives(node, spec, diags),
        "entity" => entity(node, diags).map(|mut e| {
            e.domain = domain.clone();
            spec.entities.push(e)
        }),
        "api" => api(node, diags).map(|a| spec.apis.push(a)),
        "native" => native(node, diags).map(|n| spec.natives.push(n)),
        "job" => job(node, diags).map(|mut j| {
            j.domain = domain.clone();
            spec.jobs.push(j)
        }),
        "schedule" => schedule(node, spec, diags),
        _ => Err(Diagnostic::new("syntax", &node.line.tok_span(0), "unknown declaration")
            .help("a file can declare: app, primitives, domain, entity, api, native fn, job, schedule")),
    }
}

fn no_children(node: &Node, diags: &mut Vec<Diagnostic>) {
    if let Some(child) = node.children.first() {
        diags.push(Diagnostic::new(
            "syntax",
            &child.line.span(),
            "this line cannot be nested under the line above it",
        ));
    }
}

/// Run a per-line parser over each child, collecting diagnostics.
fn each_child(
    node: &Node,
    diags: &mut Vec<Diagnostic>,
    mut f: impl FnMut(&Node, &mut Vec<Diagnostic>) -> R<()>,
) {
    for child in &node.children {
        if let Err(d) = f(child, diags) {
            diags.push(d);
        }
    }
}

fn ident_list(cur: &mut Cur, what: &str) -> R<Vec<(String, Span)>> {
    let mut out = vec![cur.ident(what)?];
    while cur.eat(&Tok::Comma) {
        out.push(cur.ident(what)?);
    }
    cur.done()?;
    Ok(out)
}

fn number(cur: &mut Cur, what: &str) -> R<(u32, Span)> {
    let span = cur.span();
    match cur.peek() {
        Some(Tok::Num(n)) => match n.parse::<u32>() {
            Ok(v) => {
                cur.bump();
                Ok((v, span))
            }
            Err(_) => Err(Diagnostic::new("syntax", &span, format!("expected {what}"))),
        },
        _ => Err(cur.err(what)),
    }
}

fn literal(cur: &mut Cur) -> R<(Literal, Span)> {
    let span = cur.span();
    let lit = match cur.peek() {
        Some(Tok::Num(n)) => Literal::Num(n.clone()),
        Some(Tok::Str(s)) => Literal::Str(s.clone()),
        Some(Tok::Ident(s)) if s == "true" => Literal::Bool(true),
        Some(Tok::Ident(s)) if s == "false" => Literal::Bool(false),
        Some(Tok::Ident(s)) => Literal::Ident(s.clone()),
        _ => return Err(cur.err("a value")),
    };
    cur.bump();
    Ok((lit, span))
}

fn run_mode(cur: &mut Cur) -> R<RunMode> {
    let span = cur.span();
    let (mode, _) = cur.ident("`sync` or `async`")?;
    cur.done()?;
    match mode.as_str() {
        "sync" => Ok(RunMode::Sync),
        "async" => Ok(RunMode::Async),
        _ => Err(Diagnostic::new("syntax", &span, "expected `sync` or `async`")),
    }
}

// ---------------------------------------------------------------- app

fn app(node: &Node, spec: &mut Spec, diags: &mut Vec<Diagnostic>) -> R<()> {
    let mut cur = Cur::new(&node.line);
    cur.expect_kw("app")?;
    let (name, span) = cur.ident("an app name")?;
    cur.done()?;
    if spec.app.is_some() {
        return Err(Diagnostic::new("name", &span, "the app is declared more than once"));
    }
    let mut app = App { name, span, targets: Vec::new(), timezone: None };
    each_child(node, diags, |child, diags| {
        no_children(child, diags);
        let mut c = Cur::new(&child.line);
        let (key, key_span) = c.ident("an app setting")?;
        match key.as_str() {
            "targets" => app.targets = ident_list(&mut c, "a language")?,
            "timezone" => {
                let tz = c.rest_raw();
                if tz.is_empty() {
                    return Err(c.err("a timezone such as `UTC`"));
                }
                app.timezone = Some(tz);
            }
            _ => {
                return Err(Diagnostic::new(
                    "syntax",
                    &key_span,
                    format!("unknown app setting `{key}`"),
                )
                .help("app settings: targets, timezone"))
            }
        }
        Ok(())
    });
    spec.app = Some(app);
    Ok(())
}

fn primitives(node: &Node, spec: &mut Spec, diags: &mut Vec<Diagnostic>) -> R<()> {
    let mut cur = Cur::new(&node.line);
    cur.expect_kw("primitives")?;
    cur.done()?;
    each_child(node, diags, |child, diags| {
        no_children(child, diags);
        let mut c = Cur::new(&child.line);
        let (name, span) = c.ident("a primitive name")?;
        let (mut provider, _) = c.ident("a provider")?;
        // `db analytics pgsql`: a name before the provider.
        let mut connection = None;
        if !c.at_end() {
            let (second, _) = c.ident("a provider")?;
            connection = Some(std::mem::replace(&mut provider, second));
        }
        c.done()?;
        spec.primitives.push(Primitive { name, connection, provider, span });
        Ok(())
    });
    Ok(())
}

// ------------------------------------------------------------- entity

fn entity(node: &Node, diags: &mut Vec<Diagnostic>) -> R<Entity> {
    let mut cur = Cur::new(&node.line);
    cur.expect_kw("entity")?;
    let (name, span) = cur.ident("an entity name")?;
    cur.done()?;
    let mut entity = Entity {
        name,
        span,
        domain: None,
        connection: None,
        fields: Vec::new(),
        policy: Vec::new(),
        hooks: Vec::new(),
        last_field_line: node.line.no,
        end_line: last_line(node),
    };
    each_child(node, diags, |child, diags| {
        let word = first_word(&child.line);
        if word == "policy" && child.line.toks.len() == 1 {
            each_child(child, diags, |rule, diags| {
                no_children(rule, diags);
                entity.policy.push(policy_rule(&rule.line)?);
                Ok(())
            });
        } else if word == "connection" && child.line.toks.len() == 2 {
            no_children(child, diags);
            let mut c = Cur::new(&child.line);
            c.expect_kw("connection")?;
            entity.connection = Some(c.ident("a connection name")?);
        } else if word == "on" {
            entity.hooks.push(hook(child, diags)?);
        } else {
            no_children(child, diags);
            entity.fields.push(field(&child.line)?);
            entity.last_field_line = child.line.no;
        }
        Ok(())
    });
    Ok(entity)
}

/// The last source line of a declaration, however deeply it nests.
fn last_line(node: &Node) -> usize {
    node.children.last().map(last_line).unwrap_or(node.line.no)
}

fn field(line: &Line) -> R<Field> {
    let mut cur = Cur::new(line);
    let (name, span) = cur.ident("a field name")?;
    let (ty, ty_span) = if cur.eat(&Tok::Arrow) {
        let (target, target_span) = cur.ident("an entity name")?;
        if cur.eat(&Tok::LBracket) {
            cur.expect(&Tok::RBracket, "`]`")?;
            (FieldType::HasMany(target), target_span)
        } else {
            (FieldType::BelongsTo(target), target_span)
        }
    } else {
        let (type_name, type_span) = cur.ident("a field type")?;
        if type_name == "enum" {
            cur.expect(&Tok::LParen, "`(`")?;
            let mut values = vec![cur.ident("an enum value")?.0];
            while cur.eat(&Tok::Comma) {
                values.push(cur.ident("an enum value")?.0);
            }
            cur.expect(&Tok::RParen, "`)`")?;
            (FieldType::Enum(values), type_span)
        } else {
            match Scalar::from_name(&type_name) {
                Some(s) => (FieldType::Scalar(s), type_span),
                None => (FieldType::Unknown(type_name), type_span),
            }
        }
    };
    let optional = cur.eat(&Tok::Question);
    // Rules use Laravel's validation vocabulary: unique, min(n), max(n).
    let (mut unique, mut min, mut max) = (false, None, None);
    loop {
        if cur.eat_kw("unique") {
            unique = true;
        } else if matches!(cur.peek(), Some(Tok::Ident(s)) if s == "min" || s == "max") {
            let (word, _) = cur.ident("a rule")?;
            cur.expect(&Tok::LParen, "`(`")?;
            let span = cur.span();
            let value = match cur.peek() {
                Some(Tok::Num(n)) => n.clone(),
                _ => return Err(cur.err("a number")),
            };
            cur.bump();
            cur.expect(&Tok::RParen, "`)`")?;
            if word == "min" {
                min = Some((value, span));
            } else {
                max = Some((value, span));
            }
        } else {
            break;
        }
    }
    let default = if cur.eat(&Tok::Eq) { Some(literal(&mut cur)?) } else { None };
    cur.done()?;
    Ok(Field { name, span, ty, ty_span, optional, unique, min, max, default })
}

fn policy_rule(line: &Line) -> R<PolicyRule> {
    let mut cur = Cur::new(line);
    let mut ops = vec![cur.ident("an operation")?];
    while cur.eat(&Tok::Comma) {
        ops.push(cur.ident("an operation")?);
    }
    cur.expect(&Tok::Colon, "`:`")?;
    let mut rules = vec![rule_atom(&mut cur)?];
    while cur.eat_kw("or") {
        rules.push(rule_atom(&mut cur)?);
    }
    cur.done()?;
    let rule = if rules.len() == 1 { rules.remove(0) } else { Rule::Or(rules) };
    Ok(PolicyRule { ops, rule })
}

fn rule_atom(cur: &mut Cur) -> R<Rule> {
    let (word, span) = cur.ident("a policy rule")?;
    match word.as_str() {
        "public" => Ok(Rule::Public),
        "authenticated" => Ok(Rule::Authenticated),
        "role" => {
            cur.expect(&Tok::LParen, "`(`")?;
            let (role, _) = cur.ident("a role name")?;
            cur.expect(&Tok::RParen, "`)`")?;
            Ok(Rule::Role(role))
        }
        "owner" => {
            cur.expect(&Tok::LParen, "`(`")?;
            let (field, field_span) = cur.ident("a field name")?;
            cur.expect(&Tok::RParen, "`)`")?;
            Ok(Rule::Owner(field, field_span))
        }
        _ => Err(Diagnostic::new("policy", &span, format!("unknown policy rule `{word}`"))
            .help("rules: public, authenticated, role(name), owner(field), joined with `or`")),
    }
}

fn hook(node: &Node, diags: &mut Vec<Diagnostic>) -> R<Hook> {
    let mut cur = Cur::new(&node.line);
    cur.expect_kw("on")?;
    let (event, event_span) = cur.ident("an event")?;
    cur.expect(&Tok::Arrow, "`->`")?;
    cur.expect_kw("job")?;
    let (job, job_span) = cur.ident("a job name")?;
    cur.done()?;
    let mut mode = None;
    each_child(node, diags, |child, diags| {
        no_children(child, diags);
        let mut c = Cur::new(&child.line);
        c.expect_kw("run")?;
        mode = Some(run_mode(&mut c)?);
        Ok(())
    });
    Ok(Hook { event, event_span, job, job_span, mode })
}

// ---------------------------------------------------------------- api

fn api(node: &Node, diags: &mut Vec<Diagnostic>) -> R<Api> {
    let mut cur = Cur::new(&node.line);
    cur.expect_kw("api")?;
    let (version, span) = cur.ident("an API version such as `v1`")?;
    cur.done()?;
    let mut api = Api { version, span, auth: Auth::Token, resources: Vec::new() };
    each_child(node, diags, |child, diags| {
        let mut c = Cur::new(&child.line);
        let (word, word_span) = c.ident("`auth` or `resource`")?;
        match word.as_str() {
            "auth" => {
                no_children(child, diags);
                let (kind, kind_span) = c.ident("`token` or `none`")?;
                c.done()?;
                api.auth = match kind.as_str() {
                    "token" => Auth::Token,
                    "none" => Auth::None,
                    _ => {
                        return Err(Diagnostic::new(
                            "api",
                            &kind_span,
                            "expected `token` or `none`",
                        ))
                    }
                };
            }
            "resource" => {
                let (entity, span) = c.ident("an entity name")?;
                c.done()?;
                let mut res = Resource {
                    entity,
                    span,
                    only: Vec::new(),
                    fields: Vec::new(),
                    filters: Vec::new(),
                    sorts: Vec::new(),
                };
                each_child(child, diags, |line, diags| {
                    no_children(line, diags);
                    let mut c = Cur::new(&line.line);
                    let (key, key_span) = c.ident("a resource setting")?;
                    match key.as_str() {
                        "only" => res.only = ident_list(&mut c, "an operation")?,
                        "fields" => res.fields = path_list(&mut c)?,
                        "filter" => res.filters = ident_list(&mut c, "a field name")?,
                        "sort" => res.sorts = ident_list(&mut c, "a field name")?,
                        _ => {
                            return Err(Diagnostic::new(
                                "api",
                                &key_span,
                                format!("unknown resource setting `{key}`"),
                            )
                            .help("resource settings: only, fields, filter, sort"))
                        }
                    }
                    Ok(())
                });
                api.resources.push(res);
            }
            "endpoint" => {
                return Err(Diagnostic::new(
                    "api",
                    &word_span,
                    "custom endpoints are not part of v0.1",
                )
                .help("v0.1 supports `resource`; custom endpoints arrive with the logic language"))
            }
            _ => return Err(Diagnostic::new("api", &word_span, "expected `auth` or `resource`")),
        }
        Ok(())
    });
    Ok(api)
}

fn path_list(cur: &mut Cur) -> R<Vec<FieldPath>> {
    let mut out = Vec::new();
    loop {
        let (first, first_span) = cur.ident("a field name")?;
        let mut parts = vec![first];
        let mut end = first_span.col + first_span.len;
        while cur.eat(&Tok::Dot) {
            let (part, part_span) = cur.ident("a field name")?;
            end = part_span.col + part_span.len;
            parts.push(part);
        }
        let span = Span { len: end - first_span.col, ..first_span };
        out.push(FieldPath { parts, span });
        if !cur.eat(&Tok::Comma) {
            break;
        }
    }
    cur.done()?;
    Ok(out)
}

// ------------------------------------------------------------- native

fn type_ref(cur: &mut Cur) -> R<TypeRef> {
    let (name, span) = cur.ident("a type")?;
    let optional = cur.eat(&Tok::Question);
    let name = match Scalar::from_name(&name) {
        Some(s) => TypeName::Scalar(s),
        None => TypeName::Entity(name),
    };
    Ok(TypeRef { name, optional, span })
}

fn params(cur: &mut Cur) -> R<Vec<Param>> {
    let mut out = Vec::new();
    cur.expect(&Tok::LParen, "`(`")?;
    if cur.eat(&Tok::RParen) {
        return Ok(out);
    }
    loop {
        let (name, span) = cur.ident("a parameter name")?;
        cur.expect(&Tok::Colon, "`:` and a type")?;
        let ty = type_ref(cur)?;
        out.push(Param { name, ty, span });
        if !cur.eat(&Tok::Comma) {
            break;
        }
    }
    cur.expect(&Tok::RParen, "`)`")?;
    Ok(out)
}

fn native(node: &Node, diags: &mut Vec<Diagnostic>) -> R<NativeFn> {
    let mut cur = Cur::new(&node.line);
    cur.expect_kw("native")?;
    cur.expect_kw("fn")?;
    let (name, span) = cur.ident("a function name")?;
    let params = params(&mut cur)?;
    let ret = if cur.eat(&Tok::Arrow) { Some(type_ref(&mut cur)?) } else { None };
    cur.done()?;
    let mut func = NativeFn { name, span, params, ret, uses: Vec::new(), examples: Vec::new() };
    each_child(node, diags, |child, diags| {
        no_children(child, diags);
        let mut c = Cur::new(&child.line);
        let (key, key_span) = c.ident("`uses` or `example`")?;
        match key.as_str() {
            "uses" => func.uses = ident_list(&mut c, "a primitive name")?,
            "example" => func.examples.push(c.rest_raw()),
            _ => {
                return Err(Diagnostic::new("native", &key_span, "expected `uses` or `example`"))
            }
        }
        Ok(())
    });
    Ok(func)
}

// ---------------------------------------------------------------- job

fn job(node: &Node, diags: &mut Vec<Diagnostic>) -> R<Job> {
    let mut cur = Cur::new(&node.line);
    cur.expect_kw("job")?;
    let (name, span) = cur.ident("a job name")?;
    let params = if cur.peek() == Some(&Tok::LParen) { params(&mut cur)? } else { Vec::new() };
    cur.done()?;
    let mut job = Job {
        name,
        span,
        domain: None,
        params,
        mode: RunMode::Async,
        queue: None,
        retries: 0,
        timeout: None,
        steps: Vec::new(),
    };
    each_child(node, diags, |child, diags| {
        no_children(child, diags);
        let mut c = Cur::new(&child.line);
        let (key, key_span) = c.ident("a job setting or `do`")?;
        match key.as_str() {
            "run" => job.mode = run_mode(&mut c)?,
            "queue" => {
                job.queue = Some(c.ident("a queue name")?.0);
                c.done()?;
            }
            "retries" => {
                job.retries = number(&mut c, "a number of retries")?.0;
                c.done()?;
            }
            "timeout" => {
                job.timeout = Some(number(&mut c, "a number of seconds")?);
                c.done()?;
            }
            "do" => {
                let (func, func_span) = c.ident("a function name")?;
                c.expect(&Tok::LParen, "`(`")?;
                let mut args = Vec::new();
                if !c.eat(&Tok::RParen) {
                    loop {
                        let (lit, lit_span) = literal(&mut c)?;
                        args.push(match lit {
                            Literal::Ident(name) => Arg::Ident(name, lit_span),
                            other => Arg::Lit(other, lit_span),
                        });
                        if !c.eat(&Tok::Comma) {
                            break;
                        }
                    }
                    c.expect(&Tok::RParen, "`)`")?;
                }
                c.done()?;
                job.steps.push(Step { func, func_span, args });
            }
            _ => {
                return Err(Diagnostic::new(
                    "job",
                    &key_span,
                    format!("unknown job line `{key}`"),
                )
                .help("job lines: run, queue, retries, timeout, do"))
            }
        }
        Ok(())
    });
    Ok(job)
}

// ----------------------------------------------------------- schedule

fn schedule(node: &Node, spec: &mut Spec, diags: &mut Vec<Diagnostic>) -> R<()> {
    let mut cur = Cur::new(&node.line);
    cur.expect_kw("schedule")?;
    cur.done()?;
    each_child(node, diags, |child, diags| {
        spec.schedules.push(schedule_entry(child, diags)?);
        Ok(())
    });
    Ok(())
}

fn schedule_entry(node: &Node, diags: &mut Vec<Diagnostic>) -> R<Schedule> {
    let line = &node.line;
    let arrow = line.toks.iter().position(|t| t.tok == Tok::Arrow).ok_or_else(|| {
        Diagnostic::new("schedule", &line.end_span(), "expected `-> job Name` after the cadence")
    })?;
    let cron = cadence(line, arrow)?;
    let start = line.toks[0].col - 1;
    let end = line.toks[arrow].col - 1;
    let text: String = line.raw.chars().skip(start).take(end - start).collect();

    let mut cur = Cur::new(line);
    cur.i = arrow + 1;
    cur.expect_kw("job")?;
    let (job, job_span) = cur.ident("a job name")?;
    cur.done()?;

    let mut entry = Schedule {
        text: text.trim().to_string(),
        cron,
        span: line.span(),
        job,
        job_span,
        mode: None,
        timezone: None,
        overlap: Overlap::Skip,
        one_server: true,
        paused: false,
    };
    each_child(node, diags, |child, diags| {
        no_children(child, diags);
        let mut c = Cur::new(&child.line);
        let (key, key_span) = c.ident("a schedule setting")?;
        match key.as_str() {
            "run" => entry.mode = Some(run_mode(&mut c)?),
            "timezone" => {
                let tz = c.rest_raw();
                if tz.is_empty() {
                    return Err(c.err("a timezone such as `Asia/Dubai`"));
                }
                entry.timezone = Some(tz);
            }
            "overlap" => {
                let (value, value_span) = c.ident("`skip` or `allow`")?;
                c.done()?;
                entry.overlap = match value.as_str() {
                    "skip" => Overlap::Skip,
                    "allow" => Overlap::Allow,
                    _ => {
                        return Err(Diagnostic::new(
                            "schedule",
                            &value_span,
                            "expected `skip` or `allow`",
                        )
                        .help("`overlap queue` is planned and not part of v0.1"))
                    }
                };
            }
            "servers" => {
                let (value, value_span) = c.ident("`one` or `all`")?;
                c.done()?;
                entry.one_server = match value.as_str() {
                    "one" => true,
                    "all" => false,
                    _ => {
                        return Err(Diagnostic::new(
                            "schedule",
                            &value_span,
                            "expected `one` or `all`",
                        ))
                    }
                };
            }
            "paused" => {
                c.done()?;
                entry.paused = true;
            }
            _ => {
                return Err(Diagnostic::new(
                    "schedule",
                    &key_span,
                    format!("unknown schedule setting `{key}`"),
                )
                .help("schedule settings: run, timezone, overlap, servers, paused"))
            }
        }
        Ok(())
    });
    Ok(entry)
}

const WEEKDAYS: [&str; 7] =
    ["sunday", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday"];

/// Translate the cadence before `->` into a five-field cron expression.
fn cadence(line: &Line, end: usize) -> R<String> {
    let help = "cadences: hourly, daily at HH:MM, weekly on monday at HH:MM, monthly, \
                every minute, every N minutes, every N hours, every monday at HH:MM, \
                cron \"* * * * *\"";
    let mut cur = Cur::new(line);
    // Laravel's scheduler words come first: hourly, daily, weekly, monthly.
    let cron = if cur.eat_kw("hourly") {
        "0 * * * *".to_string()
    } else if cur.eat_kw("daily") {
        let (h, m) = at_time(&mut cur)?;
        format!("{m} {h} * * *")
    } else if cur.eat_kw("weekly") {
        let mut day = 0;
        if cur.eat_kw("on") {
            let (name, span) = cur.ident("a weekday")?;
            day = WEEKDAYS.iter().position(|d| *d == name).ok_or_else(|| {
                Diagnostic::new("schedule", &span, format!("`{name}` is not a weekday"))
            })?;
        }
        let (h, m) = at_time(&mut cur)?;
        format!("{m} {h} * * {day}")
    } else if cur.eat_kw("monthly") {
        let (h, m) = at_time(&mut cur)?;
        format!("{m} {h} 1 * *")
    } else if cur.eat_kw("cron") {
        let span = cur.span();
        match cur.peek() {
            Some(Tok::Str(expr)) => {
                if expr.split_whitespace().count() != 5 {
                    return Err(Diagnostic::new(
                        "schedule",
                        &span,
                        "a cron expression has five fields",
                    )
                    .help("minute hour day-of-month month day-of-week"));
                }
                cur.bump();
                expr.split_whitespace().collect::<Vec<_>>().join(" ")
            }
            _ => return Err(cur.err("a quoted cron expression")),
        }
    } else {
        cur.expect_kw("every").map_err(|d| d.help(help))?;
        let span = cur.span();
        match cur.peek() {
            Some(Tok::Num(_)) => {
                let (n, n_span) = number(&mut cur, "a whole number")?;
                let (unit, unit_span) = cur.ident("`minutes` or `hours`")?;
                match unit.as_str() {
                    "minute" | "minutes" if (1..=59).contains(&n) => format!("*/{n} * * * *"),
                    "hour" | "hours" if (1..=23).contains(&n) => format!("0 */{n} * * *"),
                    "minute" | "minutes" | "hour" | "hours" => {
                        return Err(Diagnostic::new(
                            "schedule",
                            &n_span,
                            "this interval is out of range",
                        )
                        .help("minutes go from 1 to 59 and hours from 1 to 23"))
                    }
                    _ => {
                        return Err(Diagnostic::new(
                            "schedule",
                            &unit_span,
                            "expected `minutes` or `hours`",
                        ))
                    }
                }
            }
            Some(Tok::Ident(unit)) => {
                cur.bump();
                match unit.as_str() {
                    "minute" => "* * * * *".to_string(),
                    "hour" => "0 * * * *".to_string(),
                    "day" => {
                        let (h, m) = at_time(&mut cur)?;
                        format!("{m} {h} * * *")
                    }
                    day if WEEKDAYS.contains(&day) => {
                        let index = WEEKDAYS.iter().position(|d| *d == day).unwrap();
                        let (h, m) = at_time(&mut cur)?;
                        format!("{m} {h} * * {index}")
                    }
                    _ => {
                        return Err(Diagnostic::new(
                            "schedule",
                            &span,
                            format!("unknown cadence `every {unit}`"),
                        )
                        .help(help))
                    }
                }
            }
            _ => return Err(cur.err("a cadence").help(help)),
        }
    };
    if cur.i != end {
        return Err(cur.err("`->`"));
    }
    Ok(cron)
}

/// Optional `at HH:MM`; midnight when absent.
fn at_time(cur: &mut Cur) -> R<(u32, u32)> {
    if !cur.eat_kw("at") {
        return Ok((0, 0));
    }
    let (h, h_span) = number(cur, "a time such as `02:00`")?;
    cur.expect(&Tok::Colon, "`:` in a time such as `02:00`")?;
    let (m, m_span) = number(cur, "minutes")?;
    if h > 23 {
        return Err(Diagnostic::new("schedule", &h_span, "hours go from 00 to 23"));
    }
    if m > 59 {
        return Err(Diagnostic::new("schedule", &m_span, "minutes go from 00 to 59"));
    }
    Ok((h, m))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_one(text: &str) -> (Spec, Vec<Diagnostic>) {
        let mut sources = Sources::new();
        sources.insert("test.hl".into(), text.into());
        parse(&sources)
    }

    #[test]
    fn entity_fields() {
        let (spec, diags) = parse_one(
            "entity Order\n  customer -> Customer\n  items -> OrderItem[]\n  total money\n  \
             status enum(pending, paid) = pending\n  note text?\n  policy\n    list, show: public\n    \
             update: owner(customer) or role(admin)\n  on created -> job Notify\n",
        );
        assert!(diags.is_empty(), "{diags:?}");
        let order = &spec.entities[0];
        assert_eq!(order.fields.len(), 5);
        assert_eq!(order.fields[0].ty, FieldType::BelongsTo("Customer".into()));
        assert_eq!(order.fields[1].ty, FieldType::HasMany("OrderItem".into()));
        assert!(order.fields[4].optional);
        assert_eq!(order.policy.len(), 2);
        assert!(matches!(order.policy[1].rule, Rule::Or(_)));
        assert_eq!(order.hooks[0].job, "Notify");
    }

    #[test]
    fn cadences() {
        let (spec, diags) = parse_one(
            "schedule\n  every day at 02:00 -> job A\n  every monday at 09:30 -> job B\n  \
             every 15 minutes -> job C\n  cron \"0 */6 * * *\" -> job D\n    timezone Asia/Dubai\n  \
             every hour -> job E\n  daily at 13:05 -> job F\n  weekly on friday at 17:00 -> job G\n  \
             hourly -> job H\n  monthly -> job I\n",
        );
        assert!(diags.is_empty(), "{diags:?}");
        let crons: Vec<&str> = spec.schedules.iter().map(|s| s.cron.as_str()).collect();
        assert_eq!(
            crons,
            [
                "0 2 * * *",
                "30 9 * * 1",
                "*/15 * * * *",
                "0 */6 * * *",
                "0 * * * *",
                "5 13 * * *",
                "0 17 * * 5",
                "0 * * * *",
                "0 0 1 * *"
            ]
        );
        assert_eq!(spec.schedules[3].timezone.as_deref(), Some("Asia/Dubai"));
        assert_eq!(spec.schedules[0].text, "every day at 02:00");
    }

    #[test]
    fn reports_every_bad_line() {
        let (_, diags) = parse_one("entity Order\n  total\n  status enum(\nwidget Foo\n");
        assert_eq!(diags.len(), 3, "{diags:?}");
    }
}
