//! The parsed spec. Everything keeps a span so later checks can point at source.

use crate::diag::Span;

#[derive(Debug, Default)]
pub struct Spec {
    pub app: Option<App>,
    pub primitives: Vec<Primitive>,
    pub entities: Vec<Entity>,
    pub apis: Vec<Api>,
    pub natives: Vec<NativeFn>,
    pub jobs: Vec<Job>,
    pub schedules: Vec<Schedule>,
}

impl Spec {
    pub fn entity(&self, name: &str) -> Option<&Entity> {
        self.entities.iter().find(|e| e.name == name)
    }

    pub fn job(&self, name: &str) -> Option<&Job> {
        self.jobs.iter().find(|j| j.name == name)
    }

    pub fn native(&self, name: &str) -> Option<&NativeFn> {
        self.natives.iter().find(|n| n.name == name)
    }

    pub fn has_primitive(&self, name: &str) -> bool {
        self.primitives.iter().any(|p| p.name == name)
    }

    /// Named database connections, as (name, driver). The unnamed `db` line is
    /// the app's default connection and is not listed here.
    pub fn connections(&self) -> Vec<(&str, &str)> {
        self.primitives
            .iter()
            .filter(|p| p.name == "db")
            .filter_map(|p| p.connection.as_deref().map(|c| (c, p.provider.as_str())))
            .collect()
    }

    /// The named connection an entity lives on; `None` is the default connection.
    pub fn connection_of(&self, entity: &str) -> Option<&str> {
        self.entity(entity)?.connection.as_ref().map(|(c, _)| c.as_str())
    }

    /// The domains the spec sorts its entities and jobs into, in name order.
    pub fn domains(&self) -> Vec<&str> {
        let mut out: Vec<&str> = self
            .entities
            .iter()
            .filter_map(|e| e.domain.as_deref())
            .chain(self.jobs.iter().filter_map(|j| j.domain.as_deref()))
            .collect();
        out.sort();
        out.dedup();
        out
    }

    pub fn targets(&self) -> Vec<String> {
        match &self.app {
            Some(app) if !app.targets.is_empty() => {
                app.targets.iter().map(|(t, _)| t.clone()).collect()
            }
            _ => vec!["php".to_string()],
        }
    }

    /// True when any policy rule refers to a role, which needs a `role` column on users.
    pub fn uses_roles(&self) -> bool {
        self.entities.iter().any(|e| e.policy.iter().any(|p| p.rule.uses_role()))
    }
}

#[derive(Debug)]
pub struct App {
    pub name: String,
    #[allow(dead_code)] // kept for diagnostics that point at the app line
    pub span: Span,
    pub targets: Vec<(String, Span)>,
    pub timezone: Option<String>,
}

#[derive(Debug)]
pub struct Primitive {
    pub name: String,
    /// `db analytics pgsql` names a second database connection.
    pub connection: Option<String>,
    pub provider: String,
    pub span: Span,
}

#[derive(Debug)]
pub struct Entity {
    pub name: String,
    pub span: Span,
    /// The domain the entity is filed under, from a `domain Sales` line above it.
    pub domain: Option<String>,
    /// `connection analytics`: the database connection the entity lives on.
    pub connection: Option<(String, Span)>,
    pub fields: Vec<Field>,
    pub policy: Vec<PolicyRule>,
    pub hooks: Vec<Hook>,
    /// Line after which `highlevel add field` inserts a new field.
    pub last_field_line: usize,
    /// The last line of the entity's block.
    pub end_line: usize,
}

impl Entity {
    pub fn field(&self, name: &str) -> Option<&Field> {
        self.fields.iter().find(|f| f.name == name)
    }

    pub fn rule_for(&self, op: &str) -> Option<&Rule> {
        self.policy
            .iter()
            .find(|p| p.ops.iter().any(|(o, _)| o == op))
            .map(|p| &p.rule)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Scalar {
    Integer,
    Decimal,
    Money,
    Text,
    LongText,
    Boolean,
    Date,
    DateTime,
    Email,
}

impl Scalar {
    pub fn from_name(name: &str) -> Option<Scalar> {
        Some(match name {
            "integer" => Scalar::Integer,
            "decimal" => Scalar::Decimal,
            "money" => Scalar::Money,
            "text" => Scalar::Text,
            "longtext" => Scalar::LongText,
            "boolean" => Scalar::Boolean,
            "date" => Scalar::Date,
            "datetime" => Scalar::DateTime,
            "email" => Scalar::Email,
            _ => return None,
        })
    }

    pub fn name(&self) -> &'static str {
        match self {
            Scalar::Integer => "integer",
            Scalar::Decimal => "decimal",
            Scalar::Money => "money",
            Scalar::Text => "text",
            Scalar::LongText => "longtext",
            Scalar::Boolean => "boolean",
            Scalar::Date => "date",
            Scalar::DateTime => "datetime",
            Scalar::Email => "email",
        }
    }

    pub const ALL: &'static str =
        "integer, decimal, money, text, longtext, boolean, date, datetime, email";
}

#[derive(Debug, Clone, PartialEq)]
pub enum FieldType {
    Scalar(Scalar),
    Enum(Vec<String>),
    /// `-> Customer`
    BelongsTo(String),
    /// `-> OrderItem[]`
    HasMany(String),
    /// A type name that is neither a scalar nor a relation; reported by the checker.
    Unknown(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Literal {
    Num(String),
    Str(String),
    Bool(bool),
    Ident(String),
}

#[derive(Debug)]
pub struct Field {
    pub name: String,
    pub span: Span,
    pub ty: FieldType,
    pub ty_span: Span,
    pub optional: bool,
    pub unique: bool,
    /// `min(n)`: smallest value for numbers, shortest length for text.
    pub min: Option<(String, Span)>,
    /// `max(n)`: largest value for numbers, longest length for text.
    pub max: Option<(String, Span)>,
    pub default: Option<(Literal, Span)>,
}

impl Field {
    /// The database column for this field, if it has one.
    pub fn column(&self) -> Option<String> {
        match &self.ty {
            FieldType::BelongsTo(_) => Some(format!("{}_id", self.name)),
            FieldType::HasMany(_) => None,
            _ => Some(self.name.clone()),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Rule {
    Public,
    Authenticated,
    Role(String),
    Owner(String, Span),
    Or(Vec<Rule>),
}

impl Rule {
    /// The rule as the spec writes it.
    pub fn text(&self) -> String {
        match self {
            Rule::Public => "public".into(),
            Rule::Authenticated => "authenticated".into(),
            Rule::Role(r) => format!("role({r})"),
            Rule::Owner(f, _) => format!("owner({f})"),
            Rule::Or(rules) => rules.iter().map(|r| r.text()).collect::<Vec<_>>().join(" or "),
        }
    }

    /// True when the rule lets in someone who is not signed in.
    pub fn allows_guests(&self) -> bool {
        match self {
            Rule::Public => true,
            Rule::Or(rules) => rules.iter().any(|r| r.allows_guests()),
            _ => false,
        }
    }

    pub fn uses_role(&self) -> bool {
        match self {
            Rule::Role(_) => true,
            Rule::Or(rules) => rules.iter().any(|r| r.uses_role()),
            _ => false,
        }
    }

    pub fn owners(&self) -> Vec<(&str, &Span)> {
        match self {
            Rule::Owner(field, span) => vec![(field.as_str(), span)],
            Rule::Or(rules) => rules.iter().flat_map(|r| r.owners()).collect(),
            _ => vec![],
        }
    }
}

#[derive(Debug)]
pub struct PolicyRule {
    pub ops: Vec<(String, Span)>,
    pub rule: Rule,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RunMode {
    Sync,
    Async,
}

impl RunMode {
    pub fn name(&self) -> &'static str {
        match self {
            RunMode::Sync => "sync",
            RunMode::Async => "async",
        }
    }
}

#[derive(Debug)]
pub struct Hook {
    pub event: String,
    pub event_span: Span,
    pub job: String,
    pub job_span: Span,
    pub mode: Option<RunMode>,
}

#[derive(Debug, PartialEq)]
pub enum Auth {
    Token,
    None,
}

#[derive(Debug)]
pub struct Api {
    pub version: String,
    pub span: Span,
    pub auth: Auth,
    pub resources: Vec<Resource>,
}

#[derive(Debug)]
pub struct FieldPath {
    pub parts: Vec<String>,
    pub span: Span,
}

#[derive(Debug)]
pub struct Resource {
    pub entity: String,
    pub span: Span,
    /// Operations exposed; empty means all five.
    pub only: Vec<(String, Span)>,
    pub fields: Vec<FieldPath>,
    pub filters: Vec<(String, Span)>,
    pub sorts: Vec<(String, Span)>,
}

pub const OPS: [&str; 5] = ["list", "show", "create", "update", "delete"];

impl Resource {
    pub fn ops(&self) -> Vec<String> {
        if self.only.is_empty() {
            OPS.iter().map(|s| s.to_string()).collect()
        } else {
            self.only.iter().map(|(o, _)| o.clone()).collect()
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum TypeName {
    Scalar(Scalar),
    Entity(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypeRef {
    pub name: TypeName,
    pub optional: bool,
    pub span: Span,
}

impl TypeRef {
    pub fn describe(&self) -> String {
        let base = match &self.name {
            TypeName::Scalar(s) => s.name().to_string(),
            TypeName::Entity(e) => e.clone(),
        };
        if self.optional {
            format!("{base}?")
        } else {
            base
        }
    }
}

#[derive(Debug, Clone)]
pub struct Param {
    pub name: String,
    pub ty: TypeRef,
    pub span: Span,
}

#[derive(Debug)]
pub struct NativeFn {
    pub name: String,
    pub span: Span,
    pub params: Vec<Param>,
    pub ret: Option<TypeRef>,
    pub uses: Vec<(String, Span)>,
    pub examples: Vec<String>,
}

#[derive(Debug)]
pub enum Arg {
    Ident(String, Span),
    Lit(Literal, Span),
}

#[derive(Debug)]
pub struct Step {
    pub func: String,
    pub func_span: Span,
    pub args: Vec<Arg>,
}

#[derive(Debug)]
pub struct Job {
    pub name: String,
    pub span: Span,
    /// The domain the job is filed under, from a `domain Sales` line above it.
    pub domain: Option<String>,
    pub params: Vec<Param>,
    pub mode: RunMode,
    pub queue: Option<String>,
    pub retries: u32,
    pub timeout: Option<(u32, Span)>,
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Overlap {
    Skip,
    Allow,
}

#[derive(Debug)]
pub struct Schedule {
    /// The cadence as written, for display.
    pub text: String,
    /// The cadence as a five-field cron expression.
    pub cron: String,
    pub span: Span,
    pub job: String,
    pub job_span: Span,
    pub mode: Option<RunMode>,
    pub timezone: Option<String>,
    pub overlap: Overlap,
    pub one_server: bool,
    pub paused: bool,
}
