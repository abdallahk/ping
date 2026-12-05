//! Operations: the edits `highlevel add …` makes to the spec.
//!
//! Each one builds the new file text in memory, checks the whole spec with
//! that text in place, and writes only if the result is valid. The console
//! and the agent interface will call the same functions.

use crate::ast::{FieldType, Spec};
use crate::check;
use crate::diag::{Diagnostic, Sources};
use crate::names::snake;
use crate::parser;
use crate::project::{Project, DIR};

/// A proposed change to one spec file.
pub struct Edit {
    pub path: String,
    pub content: String,
    pub summary: String,
}

pub enum Failure {
    /// The request itself is wrong (unknown entity, bad argument).
    Usage(String),
    /// The edit would leave the spec invalid; nothing was written.
    Invalid { diags: Vec<Diagnostic>, sources: Sources },
}

pub struct Ctx<'a> {
    pub project: &'a Project,
    pub sources: &'a Sources,
    pub spec: &'a Spec,
}

fn usage<T>(msg: impl Into<String>) -> Result<T, Failure> {
    Err(Failure::Usage(msg.into()))
}

/// Check the spec as it would be after the edit, then write the file.
pub fn commit(ctx: &Ctx, edit: &Edit) -> Result<(), Failure> {
    let mut sources = ctx.sources.clone();
    sources.insert(edit.path.clone(), edit.content.clone());
    let (spec, mut diags) = parser::parse(&sources);
    if diags.is_empty() {
        diags = check::check(&spec);
    }
    if !diags.is_empty() {
        return Err(Failure::Invalid { diags, sources });
    }
    ctx.project.write(&edit.path, &edit.content).map_err(Failure::Usage)?;
    // A new native function reserves its name in every language straight away.
    let app = crate::app::from_spec(&spec).map_err(Failure::Usage)?;
    ctx.project.ensure_stubs(&app).map_err(Failure::Usage)?;
    Ok(())
}

/// Where a new declaration goes, and the line that files it under its domain.
fn placed(domain: Option<&str>, folder: &str, name: &str) -> Result<(String, String), Failure> {
    match domain {
        None => Ok((format!("{DIR}/{folder}/{}.hl", snake(name)), String::new())),
        Some(d) => {
            let valid = d.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                && d.chars().all(|c| c.is_ascii_alphanumeric());
            if !valid {
                return usage(format!("`{d}` is not a domain name. Use one capitalised word, for example `Sales`."));
            }
            Ok((format!("{DIR}/domains/{}/{folder}/{}.hl", snake(d), snake(name)), format!("domain {d}\n\n")))
        }
    }
}

/// Text to append to a file, separated from what is there by one blank line.
fn appended(existing: Option<&String>, block: &str) -> String {
    match existing {
        Some(text) if !text.trim().is_empty() => format!("{}\n\n{block}", text.trim_end()),
        _ => block.to_string(),
    }
}

/// Turn `name:type[:rule…]` from the command line into a spec field line.
///
/// `total:money`, `sku:text:unique`, `qty:integer:min(1)`, `note:text?`,
/// `status:enum(draft,paid)=draft`, `customer:Customer`, `items:OrderItem[]`.
pub fn field_line(arg: &str) -> Result<String, String> {
    let Some((name, rest)) = arg.split_once(':') else {
        return Err(format!(
            "`{arg}` is not a field. Write it as name:type, for example `total:money` or `customer:Customer`."
        ));
    };
    let (rest, default) = match rest.split_once('=') {
        Some((r, d)) => (r, Some(d.trim())),
        None => (rest, None),
    };
    let mut parts = rest.split(':').map(str::trim).filter(|p| !p.is_empty());
    let Some(ty) = parts.next() else {
        return Err(format!("`{arg}` has no type. Write it as name:type."));
    };
    let ty = ty.replace(',', ", ");
    // A capitalised type is another entity, so the field is a relation.
    let mut line = if ty.chars().next().is_some_and(|c| c.is_ascii_uppercase()) {
        format!("{} -> {ty}", name.trim())
    } else {
        format!("{} {ty}", name.trim())
    };
    for rule in parts {
        line.push(' ');
        line.push_str(rule);
    }
    if let Some(default) = default {
        line.push_str(" = ");
        line.push_str(default);
    }
    Ok(line)
}

/// `name:type` from the command line into a `name: type` parameter.
fn param(arg: &str) -> Result<String, Failure> {
    match arg.split_once(':') {
        Some((name, ty)) if !name.trim().is_empty() && !ty.trim().is_empty() => {
            Ok(format!("{}: {}", name.trim(), ty.trim()))
        }
        _ => usage(format!("`{arg}` is not a parameter. Write it as name:type, for example `order:Order`.")),
    }
}

fn params(args: &[String]) -> Result<String, Failure> {
    let list: Result<Vec<String>, Failure> = args.iter().map(|a| param(a)).collect();
    Ok(list?.join(", "))
}

pub fn add_entity(ctx: &Ctx, name: &str, domain: Option<&str>, fields: &[String]) -> Result<Edit, Failure> {
    if ctx.spec.entity(name).is_some() {
        return usage(format!("entity `{name}` already exists. Use `highlevel add field {name} …` to extend it."));
    }
    let (path, header) = placed(domain, "entities", name)?;
    if ctx.sources.contains_key(&path) {
        return usage(format!("{path} already exists."));
    }
    let mut content = format!("{header}entity {name}\n");
    for f in fields {
        content.push_str(&format!("  {}\n", field_line(f).map_err(Failure::Usage)?));
    }
    Ok(Edit { path, content, summary: format!("entity {name} ({} fields)", fields.len()) })
}

pub fn add_field(ctx: &Ctx, entity: &str, field: &str) -> Result<Edit, Failure> {
    let Some(e) = ctx.spec.entity(entity) else {
        return usage(format!("there is no entity `{entity}`. Create it with `highlevel add entity {entity}`."));
    };
    let line = field_line(field).map_err(Failure::Usage)?;
    let path = e.span.file.clone();
    let text = &ctx.sources[&path];
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    // Match the indentation the entity already uses.
    let indent = match e.fields.first() {
        Some(f) => f.span.col.saturating_sub(1),
        None => 2,
    };
    let at = e.last_field_line.min(lines.len());
    lines.insert(at, format!("{}{line}", " ".repeat(indent)));
    Ok(Edit { path, content: lines.join("\n") + "\n", summary: format!("field {entity}.{line}") })
}

/// Add policy rules to an entity, each written as in the spec:
/// `list, show: authenticated` or `delete: role(admin)`.
pub fn add_policy(ctx: &Ctx, entity: &str, rules: &[String]) -> Result<Edit, Failure> {
    let Some(e) = ctx.spec.entity(entity) else {
        return usage(format!("there is no entity `{entity}`. Create it with `highlevel add entity {entity}`."));
    };
    if rules.is_empty() || rules.iter().any(|r| !r.contains(':')) {
        return usage(
            "give each rule as \"operations: who\", for example \"list, show: authenticated\" or \"delete: role(admin)\".",
        );
    }
    let path = e.span.file.clone();
    let mut lines: Vec<String> = ctx.sources[&path].lines().map(str::to_string).collect();
    let last_rule = e.policy.iter().flat_map(|p| p.ops.iter()).map(|(_, span)| span).max_by_key(|s| s.line);
    let (at, mut new) = match last_rule {
        // Continue the entity's policy block, at its indentation.
        Some(span) => {
            let first = e.policy[0].ops[0].1.col.saturating_sub(1);
            let pad = " ".repeat(first);
            (span.line, rules.iter().map(|r| format!("{pad}{}", r.trim())).collect::<Vec<_>>())
        }
        None => {
            let mut block = vec![String::new(), "  policy".to_string()];
            block.extend(rules.iter().map(|r| format!("    {}", r.trim())));
            (e.end_line, block)
        }
    };
    let at = at.min(lines.len());
    let tail = lines.split_off(at);
    lines.append(&mut new);
    lines.extend(tail);
    Ok(Edit {
        path,
        content: lines.join("\n") + "\n",
        summary: format!("{} to {entity}", if rules.len() == 1 { "a policy rule" } else { "policy rules" }),
    })
}

pub struct NativeArgs<'a> {
    pub name: &'a str,
    pub params: &'a [String],
    pub returns: Option<&'a str>,
    pub uses: &'a [String],
}

pub fn add_native(ctx: &Ctx, args: &NativeArgs) -> Result<Edit, Failure> {
    if ctx.spec.native(args.name).is_some() {
        return usage(format!("native function `{}` is already declared.", args.name));
    }
    let mut block = format!("native fn {}({})", args.name, params(args.params)?);
    if let Some(ret) = args.returns {
        block.push_str(&format!(" -> {ret}"));
    }
    block.push('\n');
    if !args.uses.is_empty() {
        block.push_str(&format!("  uses {}\n", args.uses.join(", ")));
    }
    let path = format!("{DIR}/native.hl");
    Ok(Edit {
        content: appended(ctx.sources.get(&path), &block),
        path,
        summary: format!("native fn {}", args.name),
    })
}

pub struct JobArgs<'a> {
    pub name: &'a str,
    pub domain: Option<&'a str>,
    pub params: &'a [String],
    pub sync: bool,
    pub timeout: Option<u32>,
    pub queue: Option<&'a str>,
    pub retries: Option<u32>,
    pub steps: &'a [String],
}

pub fn add_job(ctx: &Ctx, args: &JobArgs) -> Result<Edit, Failure> {
    if ctx.spec.job(args.name).is_some() {
        return usage(format!("job `{}` already exists.", args.name));
    }
    let (path, header) = placed(args.domain, "jobs", args.name)?;
    if ctx.sources.contains_key(&path) {
        return usage(format!("{path} already exists."));
    }
    let mut content = format!("{header}job {}", args.name);
    if !args.params.is_empty() {
        content.push_str(&format!("({})", params(args.params)?));
    }
    content.push('\n');
    if args.sync {
        content.push_str("  run sync\n");
    }
    if let Some(q) = args.queue {
        content.push_str(&format!("  queue {q}\n"));
    }
    if let Some(r) = args.retries {
        content.push_str(&format!("  retries {r}\n"));
    }
    if let Some(t) = args.timeout {
        content.push_str(&format!("  timeout {t}\n"));
    }
    for step in args.steps {
        content.push_str(&format!("  do {step}\n"));
    }
    Ok(Edit { path, content, summary: format!("job {}", args.name) })
}

pub struct ScheduleArgs<'a> {
    pub cadence: &'a str,
    pub job: &'a str,
    pub sync: bool,
    pub timezone: Option<&'a str>,
}

pub fn add_schedule(ctx: &Ctx, args: &ScheduleArgs) -> Result<Edit, Failure> {
    if ctx.spec.job(args.job).is_none() {
        return usage(format!(
            "there is no job `{0}`. A schedule always runs a job; create it with `highlevel add job {0}`.",
            args.job
        ));
    }
    let path = format!("{DIR}/schedule.hl");
    let mut entry = format!("  {} -> job {}\n", args.cadence.trim(), args.job);
    if args.sync {
        entry.push_str("    run sync\n");
    }
    if let Some(tz) = args.timezone {
        entry.push_str(&format!("    timezone {tz}\n"));
    }
    let content = match ctx.sources.get(&path) {
        // Add to the block when the file ends inside one; otherwise open a new block.
        Some(text) if ends_in_block(text, "schedule") => format!("{}\n{entry}", text.trim_end()),
        existing => appended(existing, &format!("schedule\n{entry}")),
    };
    Ok(Edit { path, content, summary: format!("schedule {} -> job {}", args.cadence.trim(), args.job) })
}

/// True when the last top-level declaration in the text starts with `word`.
fn ends_in_block(text: &str, word: &str) -> bool {
    text.lines().rfind(|l| !l.trim().is_empty() && !l.starts_with(' ') && !l.starts_with('#'))
        .is_some_and(|l| l.split_whitespace().next() == Some(word))
}

pub struct ResourceArgs<'a> {
    pub entity: &'a str,
    pub api: &'a str,
    pub fields: &'a [String],
    pub only: &'a [String],
    pub filter: &'a [String],
    pub sort: &'a [String],
}

pub fn add_resource(ctx: &Ctx, args: &ResourceArgs) -> Result<Edit, Failure> {
    let Some(e) = ctx.spec.entity(args.entity) else {
        return usage(format!(
            "there is no entity `{0}`. Create it first with `highlevel add entity {0} …`.",
            args.entity
        ));
    };
    let api = ctx.spec.apis.iter().find(|a| a.version == args.api);
    if api.is_some_and(|a| a.resources.iter().any(|r| r.entity == args.entity)) {
        return usage(format!("api {} already has a resource for `{}`.", args.api, args.entity));
    }
    // With no list given, expose the id and every stored field. Relations stay
    // out until someone asks for them: what an API exposes is a decision.
    let fields: Vec<String> = if args.fields.is_empty() {
        std::iter::once("id".to_string())
            .chain(
                e.fields
                    .iter()
                    .filter(|f| matches!(f.ty, FieldType::Scalar(_) | FieldType::Enum(_)))
                    .map(|f| f.name.clone()),
            )
            .collect()
    } else {
        args.fields.to_vec()
    };
    let mut block = format!("  resource {}\n", args.entity);
    if !args.only.is_empty() {
        block.push_str(&format!("    only {}\n", args.only.join(", ")));
    }
    block.push_str(&format!("    fields {}\n", fields.join(", ")));
    if !args.filter.is_empty() {
        block.push_str(&format!("    filter {}\n", args.filter.join(", ")));
    }
    if !args.sort.is_empty() {
        block.push_str(&format!("    sort {}\n", args.sort.join(", ")));
    }
    let summary = format!("resource {} in api {}", args.entity, args.api);
    match api {
        Some(api) => {
            let path = api.span.file.clone();
            let text = &ctx.sources[&path];
            if !ends_in_block(text, "api") {
                return usage(format!(
                    "{path} declares something after `api {}`, so the resource cannot be appended. Add it by hand.",
                    args.api
                ));
            }
            Ok(Edit { content: format!("{}\n\n{block}", text.trim_end()), path, summary })
        }
        None => Ok(Edit {
            path: format!("{DIR}/api/{}.hl", args.api),
            content: format!("api {}\n  auth token\n\n{block}", args.api),
            summary,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn field_lines() {
        assert_eq!(field_line("total:money").unwrap(), "total money");
        assert_eq!(field_line("sku:text:unique").unwrap(), "sku text unique");
        assert_eq!(field_line("qty:integer:min(1)").unwrap(), "qty integer min(1)");
        assert_eq!(field_line("note:text?").unwrap(), "note text?");
        assert_eq!(
            field_line("status:enum(draft,paid)=draft").unwrap(),
            "status enum(draft, paid) = draft"
        );
        assert_eq!(field_line("customer:Customer").unwrap(), "customer -> Customer");
        assert_eq!(field_line("items:OrderItem[]").unwrap(), "items -> OrderItem[]");
        assert!(field_line("total").is_err());
    }

    #[test]
    fn schedule_block_detection() {
        assert!(ends_in_block("schedule\n  hourly -> job A\n", "schedule"));
        assert!(!ends_in_block("schedule\n  hourly -> job A\n\njob A\n", "schedule"));
    }
}
