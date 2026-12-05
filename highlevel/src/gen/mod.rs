//! Code generation. One emitter per target language; each turns a checked
//! spec into files. v0.1 ships the Laravel PHP emitter.

pub mod php;

#[derive(Debug, Clone)]
pub struct GenFile {
    /// Path relative to the project root.
    pub path: String,
    pub content: String,
    /// Written once and never regenerated (migrations).
    pub frozen: bool,
}

impl GenFile {
    pub fn new(path: impl Into<String>, content: impl Into<String>) -> Self {
        GenFile { path: path.into(), content: content.into(), frozen: false }
    }
}

/// Languages this build can emit code for.
pub fn has_emitter(lang: &str) -> bool {
    lang == "php"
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

use crate::ast::{NativeFn, Scalar, Spec, TypeName, TypeRef};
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

pub fn stub(lang: &str, spec: &Spec, n: &NativeFn) -> String {
    match lang {
        "go" => go_stub(n),
        "rust" => rust_stub(n),
        _ => php::stub(spec, n),
    }
}

fn go_type(ty: &TypeRef) -> String {
    let base = match &ty.name {
        TypeName::Scalar(Scalar::Integer) => "int64".to_string(),
        TypeName::Scalar(Scalar::Boolean) => "bool".to_string(),
        TypeName::Scalar(Scalar::Date | Scalar::DateTime) => "time.Time".to_string(),
        TypeName::Scalar(_) => "string".to_string(),
        TypeName::Entity(e) => return format!("*models.{e}"),
    };
    if ty.optional {
        format!("*{base}")
    } else {
        base
    }
}

fn go_stub(n: &NativeFn) -> String {
    let params: Vec<String> =
        n.params.iter().map(|p| format!("{} {}", p.name, go_type(&p.ty))).collect();
    let (ret, body) = match &n.ret {
        Some(ty) => (
            format!("({}, error)", go_type(ty)),
            format!("\tvar zero {}\n\treturn zero, highlevel.NotWritten(\"{}\")", go_type(ty), n.name),
        ),
        None => ("error".to_string(), format!("\treturn highlevel.NotWritten(\"{}\")", n.name)),
    };
    format!(
        "package native\n\n// Native function `{name}`, Go body. Declared in the spec as:\n//   {sig}\n// Replace the stub line below with the real implementation.\n// The Go emitter is not part of v0.1, so this signature may still change.\n\nfunc {func}({params}) {ret} {{\n{body}\n}}\n",
        name = n.name,
        sig = php::signature(n),
        func = studly(&n.name),
        params = params.join(", "),
    )
}

fn rust_type(ty: &TypeRef, param: bool) -> String {
    let base = match &ty.name {
        TypeName::Scalar(Scalar::Integer) => "i64".to_string(),
        TypeName::Scalar(Scalar::Boolean) => "bool".to_string(),
        TypeName::Scalar(Scalar::Date) => "chrono::NaiveDate".to_string(),
        TypeName::Scalar(Scalar::DateTime) => "chrono::DateTime<chrono::Utc>".to_string(),
        TypeName::Scalar(_) => "String".to_string(),
        TypeName::Entity(e) if param => format!("&models::{e}"),
        TypeName::Entity(e) => format!("models::{e}"),
    };
    if ty.optional {
        format!("Option<{base}>")
    } else {
        base
    }
}

fn rust_stub(n: &NativeFn) -> String {
    let params: Vec<String> =
        n.params.iter().map(|p| format!("{}: {}", p.name, rust_type(&p.ty, true))).collect();
    let ret = match &n.ret {
        Some(ty) => rust_type(ty, false),
        None => "()".to_string(),
    };
    format!(
        "// Native function `{name}`, Rust body. Declared in the spec as:\n//   {sig}\n// Replace the stub line below with the real implementation.\n// The Rust emitter is not part of v0.1, so this signature may still change.\n\npub fn {name}({params}) -> highlevel::Result<{ret}> {{\n    highlevel::not_written(\"{name}\")\n}}\n",
        name = n.name,
        sig = php::signature(n),
        params = params.join(", "),
    )
}
