//! Validation: the rules that make whole classes of bugs impossible to express.
//!
//! Everything here runs before any code is generated. If `check` passes,
//! the emitters can assume every name resolves and every rule holds.

use crate::ast::*;
use crate::diag::{Diagnostic, Span};
use std::collections::HashSet;

pub const LANGUAGES: [&str; 3] = ["php", "go", "rust"];
const PRIMITIVES: [&str; 9] =
    ["db", "queue", "scheduler", "cache", "storage", "mail", "auth", "realtime", "http"];
const RESERVED_FIELDS: [&str; 6] = ["id", "created_at", "updated_at", "policy", "on", "connection"];
/// Database drivers Laravel ships with.
const DB_DRIVERS: [&str; 5] = ["sqlite", "mysql", "mariadb", "pgsql", "sqlsrv"];
/// Names kept for the standard library, so a native function can never shadow one.
const RESERVED_FUNCTIONS: [&str; 12] = [
    "sum", "count", "min", "max", "avg", "round", "len", "today", "now", "lower", "upper",
    "contains",
];

pub fn check(spec: &Spec) -> Vec<Diagnostic> {
    let mut d = Vec::new();
    check_app(spec, &mut d);
    check_entities(spec, &mut d);
    check_apis(spec, &mut d);
    check_natives(spec, &mut d);
    check_jobs(spec, &mut d);
    check_schedules(spec, &mut d);
    d
}

fn err(d: &mut Vec<Diagnostic>, code: &'static str, span: &Span, msg: impl Into<String>) {
    d.push(Diagnostic::new(code, span, msg));
}

fn err_help(
    d: &mut Vec<Diagnostic>,
    code: &'static str,
    span: &Span,
    msg: impl Into<String>,
    help: impl Into<String>,
) {
    d.push(Diagnostic::new(code, span, msg).help(help));
}

/// "did you mean" for a mistyped name.
fn suggest<'a>(name: &str, options: impl Iterator<Item = &'a str>) -> Option<String> {
    let mut best: Option<(usize, &str)> = None;
    for option in options {
        let dist = distance(&name.to_lowercase(), &option.to_lowercase());
        if dist <= 2 && best.map_or(true, |(b, _)| dist < b) {
            best = Some((dist, option));
        }
    }
    best.map(|(_, o)| format!("did you mean `{o}`?"))
}

fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut prev = row[0];
        row[0] = i;
        for j in 1..=b.len() {
            let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            let next = (row[j] + 1).min(row[j - 1] + 1).min(prev + cost);
            prev = row[j];
            row[j] = next;
        }
    }
    row[b.len()]
}

fn unknown(
    d: &mut Vec<Diagnostic>,
    code: &'static str,
    span: &Span,
    what: &str,
    name: &str,
    options: Vec<&str>,
) {
    let diag = Diagnostic::new(code, span, format!("unknown {what} `{name}`"));
    d.push(match suggest(name, options.into_iter()) {
        Some(hint) => diag.help(hint),
        None => diag,
    });
}

fn is_upper_name(name: &str) -> bool {
    name.chars().next().is_some_and(|c| c.is_ascii_uppercase())
}

fn dup<'a>(seen: &mut HashSet<&'a str>, name: &'a str) -> bool {
    !seen.insert(name)
}

// ---------------------------------------------------------------- app

fn check_app(spec: &Spec, d: &mut Vec<Diagnostic>) {
    let Some(app) = &spec.app else {
        err_help(
            d,
            "app",
            &Span { file: "highlevel/app.hl".into(), line: 1, col: 1, len: 1 },
            "the project has no `app` declaration",
            "add `app YourAppName` to highlevel/app.hl",
        );
        return;
    };
    for (target, span) in &app.targets {
        if !LANGUAGES.contains(&target.as_str()) {
            err_help(
                d,
                "app",
                span,
                format!("unknown target language `{target}`"),
                "targets: php, go, rust",
            );
        }
    }
    let mut seen = HashSet::new();
    let mut connections: HashSet<&str> = HashSet::new();
    for p in &spec.primitives {
        if !PRIMITIVES.contains(&p.name.as_str()) {
            unknown(d, "app", &p.span, "primitive", &p.name, PRIMITIVES.to_vec());
        }
        if p.name == "db" {
            if !DB_DRIVERS.contains(&p.provider.as_str()) {
                unknown(d, "app", &p.span, "database driver", &p.provider, DB_DRIVERS.to_vec());
            }
            if p.connection.as_deref() == Some("default") {
                err_help(
                    d,
                    "app",
                    &p.span,
                    "`default` cannot be used as a connection name",
                    "the `db` line without a name is the default connection",
                );
            }
        } else if p.connection.is_some() {
            err_help(
                d,
                "app",
                &p.span,
                format!("`{}` takes one provider", p.name),
                "only `db` can be declared more than once, as `db <name> <driver>`",
            );
        }
        // Each named database connection is an entry of its own.
        match (&p.connection, p.name.as_str()) {
            (Some(c), "db") => {
                if !connections.insert(c.as_str()) {
                    err(d, "app", &p.span, format!("database connection `{c}` is declared twice"));
                }
            }
            _ => {
                if dup(&mut seen, &p.name) {
                    let help = if p.name == "db" {
                        "name the second database: `db <name> <driver>`, for example `db analytics pgsql`"
                    } else {
                        "remove one of them"
                    };
                    err_help(d, "app", &p.span, format!("primitive `{}` is declared twice", p.name), help);
                }
            }
        }
    }
}

// ----------------------------------------------------------- entities

fn entity_names(spec: &Spec) -> Vec<&str> {
    let mut names: Vec<&str> = spec.entities.iter().map(|e| e.name.as_str()).collect();
    names.push("User");
    names
}

fn check_entities(spec: &Spec, d: &mut Vec<Diagnostic>) {
    let mut seen = HashSet::new();
    for e in &spec.entities {
        if e.name == "User" {
            err_help(
                d,
                "name",
                &e.span,
                "`User` is built in and cannot be redeclared in v0.1",
                "relate to it with `-> User`",
            );
        }
        if !is_upper_name(&e.name) {
            err(d, "name", &e.span, "entity names start with a capital letter");
        }
        if dup(&mut seen, &e.name) {
            err(d, "name", &e.span, format!("entity `{}` is declared twice", e.name));
        }
        if let Some((name, span)) = &e.connection {
            let known: Vec<&str> = spec.connections().iter().map(|(c, _)| *c).collect();
            if !known.contains(&name.as_str()) {
                let diag = Diagnostic::new("app", span, format!("unknown database connection `{name}`"));
                d.push(match suggest(name, known.into_iter()) {
                    Some(hint) => diag.help(hint),
                    None => diag.help(format!(
                        "declare it under `primitives`: `db {name} <driver>`, for example `db {name} pgsql`"
                    )),
                });
            }
        }
        check_fields(spec, e, d);
        check_policy(e, d);
        check_hooks(spec, e, d);
    }
}

fn check_fields(spec: &Spec, e: &Entity, d: &mut Vec<Diagnostic>) {
    let mut seen = HashSet::new();
    for f in &e.fields {
        if RESERVED_FIELDS.contains(&f.name.as_str()) {
            err(d, "name", &f.span, format!("`{}` is a reserved field name", f.name));
        }
        if is_upper_name(&f.name) {
            err(d, "name", &f.span, "field names start with a lowercase letter");
        }
        if dup(&mut seen, &f.name) {
            err(d, "name", &f.span, format!("field `{}` is declared twice", f.name));
        }
        match &f.ty {
            FieldType::Unknown(name) => {
                if spec.entity(name).is_some() || name == "User" {
                    err_help(
                        d,
                        "type",
                        &f.ty_span,
                        format!("`{name}` is an entity, not a field type"),
                        format!("write a relation: `{} -> {name}`", f.name),
                    );
                } else {
                    err_help(
                        d,
                        "type",
                        &f.ty_span,
                        format!("unknown type `{name}`"),
                        format!("types: {}, enum(...), or a relation `-> Entity`", Scalar::ALL),
                    );
                }
            }
            FieldType::BelongsTo(target) => {
                if target != "User" && spec.entity(target).is_none() {
                    unknown(d, "type", &f.ty_span, "entity", target, entity_names(spec));
                }
                if f.default.is_some() || f.unique || f.min.is_some() || f.max.is_some() {
                    err(d, "type", &f.span, "a relation cannot take a default or rules");
                }
            }
            FieldType::HasMany(target) => match spec.entity(target) {
                None => unknown(d, "type", &f.ty_span, "entity", target, entity_names(spec)),
                Some(other) => {
                    let has_inverse = other
                        .fields
                        .iter()
                        .any(|of| of.ty == FieldType::BelongsTo(e.name.clone()));
                    if !has_inverse {
                        err_help(
                            d,
                            "type",
                            &f.ty_span,
                            format!("`{target}` has no relation back to `{}`", e.name),
                            format!(
                                "add `{} -> {}` to entity {target}",
                                crate::names::snake(&e.name),
                                e.name
                            ),
                        );
                    }
                    if f.optional
                        || f.unique
                        || f.default.is_some()
                        || f.min.is_some()
                        || f.max.is_some()
                    {
                        err(d, "type", &f.span, "a to-many relation takes no `?`, rules or default");
                    }
                }
            },
            FieldType::Enum(values) => {
                let mut seen_values = HashSet::new();
                for v in values {
                    if dup(&mut seen_values, v) {
                        err(d, "type", &f.ty_span, format!("enum value `{v}` is listed twice"));
                    }
                }
                if f.min.is_some() || f.max.is_some() {
                    err(d, "type", &f.span, "`min` and `max` do not apply to an enum");
                }
                if let Some((lit, span)) = &f.default {
                    match lit {
                        Literal::Ident(v) if values.contains(v) => {}
                        _ => err_help(
                            d,
                            "type",
                            span,
                            "the default is not one of the enum's values",
                            format!("values: {}", values.join(", ")),
                        ),
                    }
                }
            }
            FieldType::Scalar(s) => {
                if let Some((lit, span)) = &f.default {
                    let ok = match (s, lit) {
                        (Scalar::Integer, Literal::Num(n)) => !n.contains('.'),
                        (Scalar::Decimal | Scalar::Money, Literal::Num(_)) => true,
                        (Scalar::Text | Scalar::LongText | Scalar::Email, Literal::Str(_)) => true,
                        (Scalar::Boolean, Literal::Bool(_)) => true,
                        _ => false,
                    };
                    if !ok {
                        err(
                            d,
                            "type",
                            span,
                            format!("this default does not fit the type `{}`", s.name()),
                        );
                    }
                }
                if matches!(s, Scalar::Boolean | Scalar::Date | Scalar::DateTime) {
                    for rule in [&f.min, &f.max].into_iter().flatten() {
                        err(
                            d,
                            "type",
                            &rule.1,
                            format!("`min` and `max` do not apply to `{}`", s.name()),
                        );
                    }
                }
                if f.unique && matches!(s, Scalar::LongText | Scalar::Boolean) {
                    err(d, "type", &f.span, format!("a `{}` field cannot be unique", s.name()));
                }
            }
        }
    }
}

fn check_policy(e: &Entity, d: &mut Vec<Diagnostic>) {
    let mut seen = HashSet::new();
    for rule in &e.policy {
        for (op, span) in &rule.ops {
            if !OPS.contains(&op.as_str()) {
                err_help(
                    d,
                    "policy",
                    span,
                    format!("unknown operation `{op}`"),
                    "operations: list, show, create, update, delete",
                );
            }
            if dup(&mut seen, op) {
                err(d, "policy", span, format!("`{op}` already has a policy rule"));
            }
        }
        for (field, span) in rule.rule.owners() {
            match e.field(field) {
                Some(f) if f.ty == FieldType::BelongsTo("User".into()) => {}
                Some(_) => err_help(
                    d,
                    "policy",
                    span,
                    format!("`{field}` is not a relation to User"),
                    "owner(field) needs a field declared as `-> User`",
                ),
                None => unknown(
                    d,
                    "policy",
                    span,
                    "field",
                    field,
                    e.fields.iter().map(|f| f.name.as_str()).collect(),
                ),
            }
            for (op, op_span) in &rule.ops {
                if op == "list" || op == "create" {
                    err_help(
                        d,
                        "policy",
                        op_span,
                        format!("`owner(...)` cannot guard `{op}`"),
                        "there is no record to own yet; use authenticated or role(name)",
                    );
                }
            }
        }
    }
}

fn check_hooks(spec: &Spec, e: &Entity, d: &mut Vec<Diagnostic>) {
    for hook in &e.hooks {
        if !["created", "updated", "deleted"].contains(&hook.event.as_str()) {
            err_help(
                d,
                "job",
                &hook.event_span,
                format!("unknown event `{}`", hook.event),
                "events: created, updated, deleted",
            );
        }
        let Some(job) = spec.job(&hook.job) else {
            unknown(
                d,
                "job",
                &hook.job_span,
                "job",
                &hook.job,
                spec.jobs.iter().map(|j| j.name.as_str()).collect(),
            );
            continue;
        };
        let fits = job.params.len() == 1
            && job.params[0].ty.name == TypeName::Entity(e.name.clone());
        if !fits {
            err_help(
                d,
                "job",
                &hook.job_span,
                format!("job `{}` cannot be started by a hook on `{}`", job.name, e.name),
                format!(
                    "a hooked job takes the record as its only parameter: `job {}({}: {})`",
                    job.name,
                    crate::names::snake(&e.name),
                    e.name
                ),
            );
        }
        check_trigger_mode(spec, job, hook.mode, &hook.job_span, d);
    }
}

/// A trigger may override the job's run mode; the same requirements then apply.
fn check_trigger_mode(
    spec: &Spec,
    job: &Job,
    mode: Option<RunMode>,
    span: &Span,
    d: &mut Vec<Diagnostic>,
) {
    match mode {
        Some(RunMode::Async) if !spec.has_primitive("queue") => err_help(
            d,
            "job",
            span,
            format!("`{}` is started async here, but the app has no `queue` primitive", job.name),
            "add `queue database` under `primitives`, or use `run sync`",
        ),
        Some(RunMode::Sync) if job.timeout.is_none() => err_help(
            d,
            "job",
            span,
            format!("`{}` is started sync here, but it declares no time limit", job.name),
            format!("add `timeout 30` to job {}", job.name),
        ),
        _ => {}
    }
}

// ---------------------------------------------------------------- api

fn check_apis(spec: &Spec, d: &mut Vec<Diagnostic>) {
    let mut versions = HashSet::new();
    for api in &spec.apis {
        if dup(&mut versions, &api.version) {
            err(d, "api", &api.span, format!("api `{}` is declared twice", api.version));
        }
        let mut seen = HashSet::new();
        for res in &api.resources {
            if dup(&mut seen, &res.entity) {
                err(d, "api", &res.span, format!("`{}` is already a resource here", res.entity));
            }
            let Some(entity) = spec.entity(&res.entity) else {
                if res.entity == "User" {
                    err(d, "api", &res.span, "the built-in User cannot be a resource in v0.1");
                } else {
                    unknown(d, "api", &res.span, "entity", &res.entity, entity_names(spec));
                }
                continue;
            };
            check_resource(spec, entity, res, d);
        }
    }
}

fn check_resource(spec: &Spec, entity: &Entity, res: &Resource, d: &mut Vec<Diagnostic>) {
    for (op, span) in &res.only {
        if !OPS.contains(&op.as_str()) {
            err_help(
                d,
                "api",
                span,
                format!("unknown operation `{op}`"),
                "operations: list, show, create, update, delete",
            );
        }
    }
    // No endpoint without a policy: the rule that removes "forgot to protect it".
    for op in res.ops() {
        if OPS.contains(&op.as_str()) && entity.rule_for(&op).is_none() {
            err_help(
                d,
                "policy",
                &res.span,
                format!("`{}` exposes `{op}` but has no policy rule for it", entity.name),
                format!(
                    "add `{op}: <rule>` under `policy` in entity {}, or leave `{op}` out with `only`",
                    entity.name
                ),
            );
        }
    }
    // Responses carry only the fields listed.
    if res.fields.is_empty() {
        err_help(
            d,
            "api",
            &res.span,
            format!("resource `{}` lists no fields", entity.name),
            "add a `fields` line; a response only contains the fields it names",
        );
    }
    let builtin = ["id", "created_at", "updated_at"];
    let field_names: Vec<&str> = entity.fields.iter().map(|f| f.name.as_str()).collect();
    for path in &res.fields {
        let head = path.parts[0].as_str();
        match (entity.field(head), path.parts.len()) {
            (None, 1) if builtin.contains(&head) => {}
            (None, _) => unknown(d, "api", &path.span, "field", head, field_names.clone()),
            (Some(f), 1) => match &f.ty {
                FieldType::BelongsTo(_) | FieldType::HasMany(_) => err_help(
                    d,
                    "api",
                    &path.span,
                    format!("`{head}` is a relation; name the field to expose"),
                    format!("for example `{head}.id`"),
                ),
                _ => {}
            },
            (Some(f), 2) => match &f.ty {
                FieldType::BelongsTo(target) => {
                    let leaf = path.parts[1].as_str();
                    let ok = builtin.contains(&leaf)
                        || match spec.entity(target) {
                            Some(t) => t.field(leaf).is_some_and(|tf| {
                                !matches!(tf.ty, FieldType::BelongsTo(_) | FieldType::HasMany(_))
                            }),
                            None => target == "User" && ["name", "email"].contains(&leaf),
                        };
                    if !ok {
                        err(
                            d,
                            "api",
                            &path.span,
                            format!("`{target}` has no plain field `{leaf}`"),
                        );
                    }
                }
                _ => err_help(
                    d,
                    "api",
                    &path.span,
                    format!("`{head}` is not a to-one relation"),
                    "dotted paths go through a `-> Entity` field",
                ),
            },
            (Some(_), _) => {
                err(d, "api", &path.span, "paths can go one relation deep in v0.1");
            }
        }
    }
    for (name, span) in &res.filters {
        match entity.field(name) {
            Some(f) if !matches!(f.ty, FieldType::HasMany(_)) => {}
            Some(_) => err(d, "api", span, format!("cannot filter by the to-many relation `{name}`")),
            None => unknown(d, "api", span, "field", name, field_names.clone()),
        }
    }
    for (name, span) in &res.sorts {
        let ok = builtin.contains(&name.as_str())
            || entity
                .field(name)
                .is_some_and(|f| matches!(f.ty, FieldType::Scalar(_) | FieldType::Enum(_)));
        if !ok {
            let mut options = field_names.clone();
            options.extend(builtin);
            unknown(d, "api", span, "sortable field", name, options);
        }
    }
}

// ------------------------------------------------------------ natives

fn check_type(spec: &Spec, ty: &TypeRef, d: &mut Vec<Diagnostic>) {
    if let TypeName::Entity(name) = &ty.name {
        if name != "User" && spec.entity(name).is_none() {
            let diag = Diagnostic::new("type", &ty.span, format!("unknown type `{name}`"));
            d.push(match suggest(name, entity_names(spec).into_iter()) {
                Some(hint) => diag.help(hint),
                None => diag.help(format!("types: {}, or an entity name", Scalar::ALL)),
            });
        }
    }
}

fn check_params(spec: &Spec, params: &[Param], d: &mut Vec<Diagnostic>) {
    let mut seen = HashSet::new();
    for p in params {
        if dup(&mut seen, &p.name) {
            err(d, "name", &p.span, format!("parameter `{}` is declared twice", p.name));
        }
        check_type(spec, &p.ty, d);
    }
}

fn check_natives(spec: &Spec, d: &mut Vec<Diagnostic>) {
    let mut seen = HashSet::new();
    for n in &spec.natives {
        // One name, one signature, in every language.
        if dup(&mut seen, &n.name) {
            err_help(
                d,
                "native",
                &n.span,
                format!("native function `{}` is declared twice", n.name),
                "a function name is reserved in every language once declared",
            );
        }
        if RESERVED_FUNCTIONS.contains(&n.name.as_str()) {
            err(
                d,
                "native",
                &n.span,
                format!("`{}` is reserved for the standard library", n.name),
            );
        }
        if is_upper_name(&n.name) {
            err(d, "native", &n.span, "function names are lowercase with underscores");
        }
        check_params(spec, &n.params, d);
        if let Some(ret) = &n.ret {
            check_type(spec, ret, d);
        }
        for (prim, span) in &n.uses {
            if !PRIMITIVES.contains(&prim.as_str()) {
                unknown(d, "native", span, "primitive", prim, PRIMITIVES.to_vec());
            }
        }
    }
}

// --------------------------------------------------------------- jobs

fn check_jobs(spec: &Spec, d: &mut Vec<Diagnostic>) {
    let mut seen = HashSet::new();
    for job in &spec.jobs {
        if dup(&mut seen, &job.name) {
            err(d, "job", &job.span, format!("job `{}` is declared twice", job.name));
        }
        if !is_upper_name(&job.name) {
            err(d, "job", &job.span, "job names start with a capital letter");
        }
        check_params(spec, &job.params, d);
        match job.mode {
            RunMode::Async if !spec.has_primitive("queue") => err_help(
                d,
                "job",
                &job.span,
                format!("job `{}` runs async, but the app has no `queue` primitive", job.name),
                "add `queue database` under `primitives`, or add `run sync` to the job",
            ),
            RunMode::Sync if job.timeout.is_none() => err_help(
                d,
                "job",
                &job.span,
                format!("sync job `{}` declares no time limit", job.name),
                "a sync job holds up whatever started it; add `timeout 30`",
            ),
            _ => {}
        }
        if job.steps.is_empty() {
            err_help(
                d,
                "job",
                &job.span,
                format!("job `{}` does nothing", job.name),
                "add a step: `do some_function()`",
            );
        }
        for step in &job.steps {
            check_step(spec, job, step, d);
        }
    }
}

fn check_step(spec: &Spec, job: &Job, step: &Step, d: &mut Vec<Diagnostic>) {
    let Some(func) = spec.native(&step.func) else {
        let diag = Diagnostic::new(
            "job",
            &step.func_span,
            format!("unknown function `{}`", step.func),
        );
        let hint = suggest(&step.func, spec.natives.iter().map(|n| n.name.as_str()))
            .unwrap_or_else(|| {
                format!("declare it with `highlevel add native {}`", step.func)
            });
        d.push(diag.help(hint));
        return;
    };
    if step.args.len() != func.params.len() {
        err(
            d,
            "job",
            &step.func_span,
            format!(
                "`{}` takes {} argument(s), but {} were given",
                func.name,
                func.params.len(),
                step.args.len()
            ),
        );
        return;
    }
    for (arg, param) in step.args.iter().zip(&func.params) {
        match arg {
            Arg::Ident(name, span) => match job.params.iter().find(|p| &p.name == name) {
                None => unknown(
                    d,
                    "job",
                    span,
                    "job parameter",
                    name,
                    job.params.iter().map(|p| p.name.as_str()).collect(),
                ),
                Some(p) => {
                    if p.ty.name != param.ty.name || (p.ty.optional && !param.ty.optional) {
                        err(
                            d,
                            "type",
                            span,
                            format!(
                                "`{}` is `{}`, but `{}` expects `{}` for `{}`",
                                name,
                                p.ty.describe(),
                                func.name,
                                param.ty.describe(),
                                param.name
                            ),
                        );
                    }
                }
            },
            Arg::Lit(lit, span) => {
                let ok = match (&param.ty.name, lit) {
                    (TypeName::Scalar(Scalar::Integer), Literal::Num(n)) => !n.contains('.'),
                    (TypeName::Scalar(Scalar::Decimal | Scalar::Money), Literal::Num(_)) => true,
                    (
                        TypeName::Scalar(Scalar::Text | Scalar::LongText | Scalar::Email),
                        Literal::Str(_),
                    ) => true,
                    (TypeName::Scalar(Scalar::Boolean), Literal::Bool(_)) => true,
                    _ => false,
                };
                if !ok {
                    err(
                        d,
                        "type",
                        span,
                        format!(
                            "this value does not fit `{}`, the type of `{}`",
                            param.ty.describe(),
                            param.name
                        ),
                    );
                }
            }
        }
    }
}

// ---------------------------------------------------------- schedules

fn check_schedules(spec: &Spec, d: &mut Vec<Diagnostic>) {
    if let Some(first) = spec.schedules.first() {
        if !spec.has_primitive("scheduler") {
            err_help(
                d,
                "schedule",
                &first.span,
                "the app has schedules but no `scheduler` primitive",
                "add `scheduler cron` under `primitives`, so a deploy knows to run one",
            );
        }
    }
    for s in &spec.schedules {
        // A schedule always runs a job that exists.
        let Some(job) = spec.job(&s.job) else {
            unknown(
                d,
                "schedule",
                &s.job_span,
                "job",
                &s.job,
                spec.jobs.iter().map(|j| j.name.as_str()).collect(),
            );
            continue;
        };
        if !job.params.is_empty() {
            err_help(
                d,
                "schedule",
                &s.job_span,
                format!("job `{}` takes parameters, so a schedule cannot start it", job.name),
                "schedule a job with no parameters",
            );
        }
        check_trigger_mode(spec, job, s.mode, &s.job_span, d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diag::Sources;
    use crate::parser::parse;

    fn messages(text: &str) -> Vec<String> {
        let mut sources = Sources::new();
        sources.insert("test.hl".into(), text.into());
        let (spec, diags) = parse(&sources);
        assert!(diags.is_empty(), "syntax: {diags:?}");
        check(&spec).into_iter().map(|d| d.message).collect()
    }

    #[test]
    fn endpoint_without_policy_is_rejected() {
        let msgs = messages(
            "app Shop\nentity Note\n  body text\n  policy\n    list: public\napi v1\n  \
             resource Note\n    only list, delete\n    fields id, body\n",
        );
        assert_eq!(msgs, ["`Note` exposes `delete` but has no policy rule for it"]);
    }

    #[test]
    fn async_job_needs_a_queue() {
        let msgs = messages(
            "app Shop\nnative fn ping()\njob Ping\n  do ping()\n",
        );
        assert_eq!(msgs, ["job `Ping` runs async, but the app has no `queue` primitive"]);
    }

    #[test]
    fn sync_job_needs_a_timeout() {
        let msgs = messages("app Shop\nnative fn ping()\njob Ping\n  run sync\n  do ping()\n");
        assert_eq!(msgs, ["sync job `Ping` declares no time limit"]);
    }

    #[test]
    fn to_many_needs_an_inverse() {
        let msgs = messages(
            "app Shop\nentity Order\n  items -> Item[]\nentity Item\n  name text\n",
        );
        assert_eq!(msgs, ["`Item` has no relation back to `Order`"]);
    }

    #[test]
    fn suggests_close_names() {
        let mut sources = Sources::new();
        sources.insert("t.hl".into(), "app Shop\nentity Order\n  buyer -> Custmer\nentity Customer\n  name text\n".into());
        let (spec, _) = parse(&sources);
        let diags = check(&spec);
        assert_eq!(diags[0].help.as_deref(), Some("did you mean `Customer`?"));
    }
}
