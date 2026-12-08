//! Code generation. One emitter per target language; each turns the app
//! manifest into files. No emitter reads the source entries. v0.1 ships the Laravel PHP emitter.

pub mod brand;
pub mod go;
pub mod go_front;
mod go_pages;
mod go_steps;
pub mod openapi;
pub mod postman;
pub mod pages;
pub mod php;
mod php_steps;
mod php_fn_tests;
mod php_page_tests;
mod php_tests;
pub mod php_tidy;
pub mod rust;
mod rust_api;
mod rust_expr;
mod rust_steps;
mod rust_kit;
mod rust_pages;
pub mod rust_front;
pub mod screens;
pub mod user_command;

#[derive(Debug, Clone)]
pub struct GenFile {
    /// Path relative to the project root.
    pub path: String,
    pub content: String,
    /// Written once and never regenerated (migrations).
    pub frozen: bool,
    /// Written once, then yours: the half of a class you extend, or the
    /// stub of a component of your own. Highlevel writes it when it is
    /// missing and never again, and does not hold it to a hash.
    pub owned: bool,
    /// The registry entry the file was written from, as `registry/name`.
    pub from: Option<String>,
}

impl GenFile {
    pub fn new(path: impl Into<String>, content: impl Into<String>) -> Self {
        GenFile { path: path.into(), content: content.into(), frozen: false, owned: false, from: None }
    }

    /// Mark the file as yours once it is written.
    pub fn owned(mut self) -> Self {
        self.owned = true;
        self
    }

    /// Record the registry entry this file was written from.
    pub fn of(mut self, registry: &str, name: &str) -> Self {
        self.from = Some(format!("{registry}/{name}"));
        self
    }
}

/// Languages this build can emit code for.
pub fn has_emitter(lang: &str) -> bool {
    matches!(lang, "php" | "go" | "rust")
}

/// Fill `{{key}}` placeholders in a template.
pub fn fill(template: &str, values: &[(&str, &str)]) -> String {
    let mut out = template.to_string();
    for (key, value) in values {
        out = out.replace(&format!("{{{{{key}}}}}"), value);
    }
    out
}

// ---------------------------------------------------------------- stubs
//
// Declaring a native function reserves its name in all three languages by
// writing a stub in each. A stub's whole body is one call that reports
// "not written yet"; Highlevel recognises that call when it reads the file.

use crate::app::{AppManifest, ServiceInfo, TypeInfo};
use crate::names::studly;

pub fn stub_extension(lang: &str) -> &'static str {
    match lang {
        "go" => "go",
        "rust" => "rs",
        _ => "php",
    }
}

/// The text whose presence marks a body as still being a stub.
pub fn stub_marker(lang: &str) -> &'static str {
    match lang {
        "go" => "highlevel.NotWritten(",
        _ => "not_written(",
    }
}

pub fn stub(lang: &str, app: &AppManifest, n: &ServiceInfo) -> String {
    match lang {
        "go" => go::native_stub(n),
        "rust" => rust_steps::native_stub(n),
        _ => php_tidy::tidy(&php::stub(app, n)),
    }
}

/// The Go stub as Highlevel wrote it before the Go emitter: one still as it
/// was written is written again as Go's stubs are now.
pub fn legacy_go_stub(n: &ServiceInfo) -> String {
    fn go_type(ty: &TypeInfo) -> String {
        if ty.list {
            return format!("[]{}", go_type(&TypeInfo { list: false, optional: false, ..ty.clone() }));
        }
        let base = match ty.kind.as_str() {
            "integer" => "int64".to_string(),
            "boolean" => "bool".to_string(),
            "date" | "datetime" => "time.Time".to_string(),
            "decimal" | "money" | "text" | "longtext" | "email" => "string".to_string(),
            entity => return format!("*models.{entity}"),
        };
        if ty.optional {
            format!("*{base}")
        } else {
            base
        }
    }
    let params: Vec<String> =
        n.params.iter().map(|p| format!("{} {}", p.name, go_type(&p.ty()))).collect();
    let (ret, body) = match &n.returns {
        Some(ty) => (
            format!("({}, error)", go_type(ty)),
            format!("\tvar zero {}\n\treturn zero, highlevel.NotWritten(\"{}\")", go_type(ty), n.name),
        ),
        None => ("error".to_string(), format!("\treturn highlevel.NotWritten(\"{}\")", n.name)),
    };
    format!(
        "package native\n\n// Native function `{name}`, Go body. Declared in highlevel/ as:\n//   {sig}\n// Replace the stub line below with the real implementation.\n// The Go emitter is not part of v0.1, so this signature may still change.\n\nfunc {func}({params}) {ret} {{\n{body}\n}}\n",
        name = n.name,
        sig = php::signature(n),
        func = studly(&n.name),
        params = params.join(", "),
    )
}

fn rust_type(ty: &TypeInfo, param: bool) -> String {
    if ty.list {
        let item = rust_type(&TypeInfo { list: false, optional: false, ..ty.clone() }, false);
        return if param { format!("&[{item}]") } else { format!("Vec<{item}>") };
    }
    let base = match ty.kind.as_str() {
        "integer" => "i64".to_string(),
        "boolean" => "bool".to_string(),
        "date" => "chrono::NaiveDate".to_string(),
        "datetime" => "chrono::DateTime<chrono::Utc>".to_string(),
        "decimal" | "money" | "text" | "longtext" | "email" => "String".to_string(),
        entity if param => format!("&models::{entity}"),
        entity => format!("models::{entity}"),
    };
    if ty.optional {
        format!("Option<{base}>")
    } else {
        base
    }
}

/// The Rust stub as Highlevel wrote it before the Rust emitter: one still as
/// it was written is written again as Rust's stubs are now.
pub fn legacy_rust_stub(n: &ServiceInfo) -> String {
    let params: Vec<String> =
        n.params.iter().map(|p| format!("{}: {}", p.name, rust_type(&p.ty(), true))).collect();
    let ret = match &n.returns {
        Some(ty) => rust_type(ty, false),
        None => "()".to_string(),
    };
    format!(
        "// Native function `{name}`, Rust body. Declared in highlevel/ as:\n//   {sig}\n// Replace the stub line below with the real implementation.\n// The Rust emitter is not part of v0.1, so this signature may still change.\n\npub fn {name}({params}) -> highlevel::Result<{ret}> {{\n    highlevel::not_written(\"{name}\")\n}}\n",
        name = n.name,
        sig = php::signature(n),
        params = params.join(", "),
    )
}
