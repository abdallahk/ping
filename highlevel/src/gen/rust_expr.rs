//! Rust expressions and statements, kept as a tree so that they print as
//! rustfmt prints them (style 2024, the kit's `max_width = 120`): a call's
//! arguments on one line while they are narrow, else its last one
//! overflowing, else one a line; a chain on one line while it is narrow,
//! else a call a line; a sum broken before its operators; the right of a
//! `let` on the next line where that is better. It follows rustfmt's own
//! steps for the shapes the steps' code takes, under rustfmt's names for
//! them (`overflow`, `chain`, `pairs`, `choose_rhs`), so that a check of the
//! app's format passes.

use std::cell::Cell;
use std::cmp::min;

/// The widest line rustfmt keeps (the kit's rustfmt.toml).
const MAX: usize = 120;
const TAB: usize = 4;
/// The widest a call's arguments, a chain or an array stay on one line,
/// rustfmt's 60% at the kit's width.
const SMALL: usize = 72;
/// The widest a struct literal's fields, joined by `, `, stay on one line:
/// 22 at the kit's width, as rustfmt keeps them (18%, rounded up).
const STRUCT_LIT: usize = 22;
/// An item of a list this narrow may share a line with others.
const SHORT_ITEM: usize = 10;

/// A Rust expression.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum R {
    /// Printed as it is: a name, a path, a literal.
    Atom(String),
    /// `f(a, b)`: the function is a path.
    Call(String, Vec<R>),
    /// `format!(a, b)`, named without its `!`.
    Macro(String, Vec<R>),
    /// `x.name(a)`, the name with its `::<T>` where it has one.
    Method(Box<R>, String, Vec<R>),
    /// `x.name`.
    Field(Box<R>, String),
    /// `x.await`.
    Await(Box<R>),
    /// `x?`.
    Try(Box<R>),
    /// `&x`, `&mut x`, `!x`, `-x`, `*x`.
    Prefix(&'static str, Box<R>),
    Bin(&'static str, Box<R>, Box<R>),
    /// `x as T`.
    Cast(Box<R>, String),
    Paren(Box<R>),
    /// `T { a: x }`.
    Struct(String, Vec<(String, R)>),
    /// `|m| body`, its head written out.
    Closure(String, Box<R>),
    /// `[a, b]`.
    Array(Vec<R>),
}

fn precedence(op: &str) -> usize {
    match op {
        "||" => 1,
        "&&" => 2,
        "==" | "!=" | "<" | "<=" | ">" | ">=" => 3,
        "|" => 4,
        "^" => 5,
        "&" => 6,
        "<<" | ">>" => 7,
        "+" | "-" => 8,
        _ => 9,
    }
}

impl R {
    pub fn atom(text: impl Into<String>) -> R {
        R::Atom(text.into())
    }

    /// A text as a literal.
    pub fn text(text: &str) -> R {
        R::Atom(format!("{text:?}"))
    }

    pub fn call(function: impl Into<String>, args: Vec<R>) -> R {
        R::Call(function.into(), args)
    }

    pub fn method(self, name: impl Into<String>, args: Vec<R>) -> R {
        R::Method(Box::new(self), name.into(), args)
    }

    pub fn field(self, name: impl Into<String>) -> R {
        R::Field(Box::new(self), name.into())
    }

    /// `x.await?`.
    pub fn awaited(self) -> R {
        R::Try(Box::new(R::Await(Box::new(self))))
    }

    pub fn tried(self) -> R {
        R::Try(Box::new(self))
    }

    /// `&x`, `!x`: with brackets around what needs them.
    pub fn prefix(op: &'static str, x: R) -> R {
        match x {
            R::Bin(..) | R::Cast(..) => R::Prefix(op, Box::new(R::Paren(Box::new(x)))),
            other => R::Prefix(op, Box::new(other)),
        }
    }

    pub fn borrow(x: R) -> R {
        R::prefix("&", x)
    }

    pub fn not(x: R) -> R {
        R::prefix("!", x)
    }

    /// `a op b`, with the brackets Rust needs around either side.
    pub fn bin(op: &'static str, a: R, b: R) -> R {
        let p = precedence(op);
        let a = match a {
            R::Bin(o, ..) if precedence(o) < p || (p == 3 && precedence(o) == 3) => R::Paren(Box::new(a)),
            other => other,
        };
        let b = match b {
            R::Bin(o, ..) if precedence(o) <= p => R::Paren(Box::new(b)),
            other => other,
        };
        R::Bin(op, Box::new(a), Box::new(b))
    }

    pub fn cast(self, ty: &str) -> R {
        match self {
            R::Bin(..) | R::Prefix(..) => R::Cast(Box::new(R::Paren(Box::new(self))), ty.to_string()),
            other => R::Cast(Box::new(other), ty.to_string()),
        }
    }

    /// Whether it is a name, or a field of one: read in place.
    pub fn is_name(&self) -> bool {
        match self {
            R::Atom(text) => text.chars().all(|c| c.is_alphanumeric() || c == '_'),
            R::Field(base, _) => base.is_name(),
            _ => false,
        }
    }

    /// Whether a name is read anywhere in it.
    pub fn mentions(&self, name: &str) -> bool {
        match self {
            R::Atom(text) => text == name,
            R::Call(_, args) | R::Macro(_, args) | R::Array(args) => args.iter().any(|a| a.mentions(name)),
            R::Method(x, _, args) => x.mentions(name) || args.iter().any(|a| a.mentions(name)),
            R::Field(x, _) | R::Await(x) | R::Try(x) | R::Prefix(_, x) | R::Cast(x, _) | R::Paren(x) | R::Closure(_, x) => {
                x.mentions(name)
            }
            R::Bin(_, a, b) => a.mentions(name) || b.mentions(name),
            R::Struct(_, fields) => fields.iter().any(|(_, v)| v.mentions(name)),
        }
    }

    /// The expression on one line, as nothing narrows it.
    pub fn flat(&self) -> String {
        match self {
            R::Atom(text) => text.clone(),
            R::Call(f, args) => format!("{f}({})", flat_list(args)),
            R::Macro(m, args) if m == "vec" => format!("vec![{}]", flat_list(args)),
            R::Macro(m, args) => format!("{m}!({})", flat_list(args)),
            R::Method(x, name, args) => format!("{}.{name}({})", x.flat(), flat_list(args)),
            R::Field(x, name) => format!("{}.{name}", x.flat()),
            R::Await(x) => format!("{}.await", x.flat()),
            R::Try(x) => format!("{}?", x.flat()),
            R::Prefix(op, x) => format!("{op}{}", x.flat()),
            R::Bin(op, a, b) => format!("{} {op} {}", a.flat(), b.flat()),
            R::Cast(x, ty) => format!("{} as {ty}", x.flat()),
            R::Paren(x) => format!("({})", x.flat()),
            R::Struct(path, fields) if fields.is_empty() => format!("{path} {{}}"),
            R::Struct(path, fields) => {
                let fields: Vec<String> = fields.iter().map(|(k, v)| format!("{k}: {}", v.flat())).collect();
                format!("{path} {{ {} }}", fields.join(", "))
            }
            R::Closure(head, body) => format!("{head} {}", body.flat()),
            R::Array(items) => format!("[{}]", flat_list(items)),
        }
    }
}

fn flat_list(items: &[R]) -> String {
    items.iter().map(R::flat).collect::<Vec<_>>().join(", ")
}

// ---------------------------------------------------------------- shapes

/// Where an expression goes: the width it may take on its first line, the
/// block indent of the lines after it, and how far into its line it starts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Shape {
    pub width: usize,
    pub indent: usize,
    pub offset: usize,
}

impl Shape {
    /// A statement's shape at an indent.
    pub fn indented(indent: usize) -> Shape {
        Shape { width: MAX.saturating_sub(indent), indent, offset: 0 }
    }

    fn offset_left(self, n: usize) -> Option<Shape> {
        Some(Shape { width: self.width.checked_sub(n)?, indent: self.indent, offset: self.offset + n })
    }

    fn sub_width(self, n: usize) -> Option<Shape> {
        Some(Shape { width: self.width.checked_sub(n)?, ..self })
    }

    fn block_indent(self, n: usize) -> Shape {
        Shape { width: self.width, indent: self.indent + n, offset: 0 }
    }

    fn with_max_width(self) -> Shape {
        Shape { width: MAX.saturating_sub(self.indent), ..self }
    }

    fn used_width(self) -> usize {
        self.indent + self.offset
    }

    fn rhs_overhead(self) -> usize {
        MAX.saturating_sub(self.used_width() + self.width)
    }
}

fn width(text: &str) -> usize {
    text.chars().count()
}

fn first_line(text: &str) -> &str {
    text.split('\n').next().unwrap_or("")
}

fn last_line(text: &str) -> &str {
    text.rsplit('\n').next().unwrap_or("")
}

fn first_line_width(text: &str) -> usize {
    width(first_line(text))
}

fn last_line_width(text: &str) -> usize {
    width(last_line(text))
}

fn one_line(text: &str) -> bool {
    !text.contains('\n')
}

/// Whether text fits where it goes: its first line in the shape's width,
/// the others in the line's.
/// A string literal written on one line: `"…"`, with nothing after its close.
fn is_one_line_string(text: &str) -> bool {
    text.len() >= 2 && text.starts_with('"') && text.ends_with('"') && !text.contains('\n')
}

fn fits(text: String, shape: Shape) -> Option<String> {
    if first_line_width(&text) > shape.width {
        return None;
    }
    if one_line(&text) {
        return Some(text);
    }
    if text.split('\n').skip(1).any(|line| width(line) > MAX) {
        return None;
    }
    if last_line_width(&text) > shape.used_width() + shape.width {
        return None;
    }
    Some(text)
}

/// Whether the last line is only closing brackets, which what follows may
/// go on.
fn last_line_extendable(text: &str) -> bool {
    last_line(text).chars().all(|c| matches!(c, '(' | ')' | ']' | '}' | '?' | '>') || c.is_whitespace())
}

fn pad(indent: usize) -> String {
    " ".repeat(indent)
}

// ---------------------------------------------------------------- expressions

/// The printer's state: whether a chain must stay on one line.
#[derive(Default)]
struct Cx {
    one_line_chain: Cell<bool>,
}

/// An expression as rustfmt writes it in a shape, or nothing where it does
/// not fit.
pub(super) fn rewrite(r: &R, shape: Shape) -> Option<String> {
    Cx::default().rewrite(r, shape)
}

impl Cx {
    fn rewrite(&self, r: &R, shape: Shape) -> Option<String> {
        match r {
            // A string on one line is kept as it is, however wide, as rustfmt keeps it.
            R::Atom(text) if is_one_line_string(text) => Some(text.clone()),
            R::Atom(text) => fits(text.clone(), shape),
            R::Call(callee, args) => {
                fits(callee.clone(), shape)?;
                self.overflow(callee, args, shape, "(", ")", List::Call)
            }
            // `vec![…]` is laid out as an array, as rustfmt lays it out.
            R::Macro(name, args) if name == "vec" => self.overflow("vec!", args, shape, "[", "]", List::Call),
            R::Macro(name, args) => self.overflow(&format!("{name}!"), args, shape, "(", ")", List::Macro),
            R::Array(items) => self.overflow("", items, shape, "[", "]", List::Call),
            R::Method(..) | R::Field(..) | R::Await(..) | R::Try(..) => self.chain(r, shape),
            R::Prefix(op, x) => Some(format!("{op}{}", self.rewrite(x, shape.offset_left(op.len())?)?)),
            R::Paren(x) => Some(format!("({})", self.rewrite(x, shape.offset_left(1)?.sub_width(1)?)?)),
            R::Bin(..) => self.pairs(r, shape),
            R::Cast(x, ty) => {
                let lhs = self.rewrite(x, Shape { width: MAX.saturating_sub(shape.used_width()), ..shape })?;
                let text = format!("{lhs} as {ty}");
                // Over lines, the cast follows the last one where it fits there.
                if one_line(&lhs) { (width(&text) <= shape.width).then_some(text) } else { fits(text, shape) }
            }
            R::Struct(path, fields) => self.struct_lit(path, fields, shape),
            R::Closure(head, body) => {
                let body = self.rewrite(body, shape.offset_left(head.len() + 1)?)?;
                Some(format!("{head} {body}"))
            }
        }
    }

    // ------------------------------------------------------------ calls

    /// A call's arguments, as rustfmt's `overflow` writes them after `ident`.
    fn overflow(&self, ident: &str, items: &[R], shape: Shape, open: &str, close: &str, kind: List) -> Option<String> {
        if items.is_empty() {
            return Some(format!("{ident}{open}{close}"));
        }
        let used = width(ident);
        let one_line_width = shape.width.saturating_sub(used + 2);
        let one_line_shape =
            shape.offset_left(used + 1).and_then(|s| s.sub_width(1)).unwrap_or(Shape { width: 0, ..shape });
        let nested = Shape { width: MAX.saturating_sub(shape.indent + TAB + 1), indent: shape.indent + TAB, offset: 0 };
        let n = items.len();
        let mut list: Vec<Option<String>> = items.iter().map(|item| self.rewrite(item, nested)).collect();
        let last = &items[n - 1];

        // The last argument may overflow onto the lines after the call's own.
        let combine = n == 1 && ident.len() < TAB;
        let overflow_last = combine || can_be_overflowed(last, n);
        let placeholder = if overflow_last {
            let old = self.one_line_chain.get();
            if !combine && is_method_call(last) {
                self.one_line_chain.set(true);
            }
            let shape = if n == 1 && !is_nested_call(last) {
                Some(one_line_shape)
            } else {
                let before: usize = list[..n - 1].iter().map(|i| 2 + width(i.as_deref().unwrap_or(""))).sum();
                Shape { width: min(SMALL, one_line_shape.width), ..one_line_shape }.offset_left(before)
            };
            let result = shape.and_then(|s| self.rewrite(last, s));
            self.one_line_chain.set(old);
            if let Some(rw) = &result {
                list[n - 1] = Some(first_line(rw).to_string());
            }
            result
        } else {
            None
        };
        let mut tactic = definitive(&list, Some(SMALL), one_line_width);
        match (overflow_last, tactic, &placeholder) {
            (true, Tactic::Horizontal, Some(overflowed)) if n == 1 => {
                list[0] = if overflowed.matches('\n').count() == 1 {
                    match self.rewrite(last, nested) {
                        Some(rw) if one_line(&rw) => Some(rw),
                        _ => Some(overflowed.clone()),
                    }
                } else {
                    Some(overflowed.clone())
                };
            }
            (true, Tactic::Horizontal, Some(overflowed)) => list[n - 1] = Some(overflowed.clone()),
            _ => {
                list[n - 1] = self.rewrite(last, nested);
                let single = list[0].as_deref().filter(|item| one_line(item));
                if n == 1 && one_line_width != 0 && single.is_some_and(|item| width(item) <= one_line_width) {
                    tactic = Tactic::Horizontal;
                } else {
                    tactic = definitive(&list, Some(SMALL), one_line_width);
                    if tactic == Tactic::Vertical {
                        if kind == List::Macro && ident == "format!" {
                            // What follows the format shares a line only where every argument is simple.
                            if items.iter().all(is_simple) && definitive(&list[1..], None, nested.width) == Tactic::Horizontal {
                                tactic = Tactic::Format;
                            }
                        } else if items.iter().all(is_simple)
                            && list.iter().all(|i| i.as_deref().is_some_and(|i| width(i) <= SHORT_ITEM))
                        {
                            tactic = Tactic::Mixed;
                        }
                    }
                }
            }
        }
        let items: Vec<String> = list.into_iter().collect::<Option<_>>()?;
        let trailing = kind == List::Call;
        let inner = pad(nested.indent);
        let body = match tactic {
            Tactic::Horizontal => items.join(", "),
            Tactic::Vertical => {
                let mut body = items.join(&format!(",\n{inner}"));
                if trailing {
                    body.push(',');
                }
                body
            }
            Tactic::Format => format!("{},\n{inner}{}", items[0], items[1..].join(", ")),
            Tactic::Mixed => {
                let mut body = String::new();
                let mut line = 0;
                for (i, item) in items.iter().enumerate() {
                    let last = i + 1 == items.len();
                    let total = width(item) + usize::from(!last || trailing);
                    if line > 0 && line + 1 + total > nested.width {
                        body.push_str(&format!("\n{inner}"));
                        line = 0;
                    } else if line > 0 {
                        body.push(' ');
                        line += 1;
                    }
                    body.push_str(item);
                    if !last || trailing {
                        body.push(',');
                    }
                    line += total;
                }
                body
            }
        };
        let room = shape.width.saturating_sub(used);
        if tactic == Tactic::Horizontal && first_line_width(&body) + 1 <= room {
            return Some(format!("{ident}{open}{body}{close}"));
        }
        Some(format!("{ident}{open}\n{inner}{body}\n{}{close}", pad(shape.indent)))
    }

    // ------------------------------------------------------------ chains

    /// A chain of calls, fields, awaits and `?`, as rustfmt's `chain`
    /// writes it: on one line while it is narrow, else a link a line.
    fn chain(&self, r: &R, shape: Shape) -> Option<String> {
        let (root, root_tries, links) = links(r);
        let tries = |n: usize| "?".repeat(n);
        if links.is_empty() {
            return Some(format!("{}{}", self.rewrite(root, shape.sub_width(root_tries)?)?, tries(root_tries)));
        }
        let child_count = links.len();
        let mut first = format!("{}{}", self.rewrite(root, shape.sub_width(root_tries)?)?, tries(root_tries));
        let mut block_like = is_block_like(root, &first);
        let tab_width = TAB.saturating_sub(shape.offset);
        let mut rest: &[(Link, usize)] = &links;
        // A short root takes its first link on its line.
        while first.len() <= tab_width && one_line(&first) {
            let s = shape.offset_left(first.len())?;
            match self.link(&rest[0], s) {
                Some(rw) => first.push_str(&rw),
                None => break,
            }
            block_like = last_line_extendable(&first);
            rest = &rest[1..];
            if rest.is_empty() {
                break;
            }
        }
        if rest.is_empty() {
            return fits(first, shape);
        }
        let child_shape = if block_like { shape.block_indent(0) } else { shape.block_indent(TAB) }.with_max_width();
        let mut rewrites = vec![first];
        for link in &rest[..rest.len() - 1] {
            rewrites.push(self.link(link, child_shape)?);
        }
        let last = &rest[rest.len() - 1];
        let almost_total = rewrites.iter().map(|rw| width(rw)).sum::<usize>() + last.1;
        let budget = if child_count == 1 { shape.width } else { min(shape.width, SMALL) };
        let budget = budget.saturating_sub(almost_total);
        let all_in_one_line = rewrites.iter().all(|rw| one_line(rw)) && budget > 0;
        let own_line = child_shape.sub_width(shape.rhs_overhead() + last.1);
        let last_shape = if all_in_one_line { shape.sub_width(last.1) } else { own_line };
        let mut fits_single_line = false;
        let mut last_rw = None;
        if all_in_one_line {
            if let Some(rw) = last_shape.and_then(|s| s.offset_left(almost_total)).and_then(|s| self.link(last, s)) {
                let lines = rw.split('\n').count();
                let could_fit = first_line_width(&rw) <= budget;
                if could_fit && lines >= 5 {
                    fits_single_line = true;
                    last_rw = Some(rw);
                } else {
                    match own_line.and_then(|s| self.link(last, s)) {
                        Some(new) if !could_fit => last_rw = Some(new),
                        Some(new) if new.split('\n').count() >= lines => {
                            fits_single_line = could_fit;
                            last_rw = Some(rw);
                        }
                        Some(new) => last_rw = Some(new),
                        None => {
                            fits_single_line = could_fit;
                            last_rw = Some(rw);
                        }
                    }
                }
            }
        }
        let last_rw = match last_rw {
            Some(rw) => rw,
            None => self.link(last, last_shape?)?,
        };
        rewrites.push(last_rw);
        if !fits_single_line && self.one_line_chain.get() {
            return None;
        }
        let joint = if fits_single_line { String::new() } else { format!("\n{}", pad(child_shape.indent)) };
        fits(rewrites.join(&joint), shape)
    }

    /// A link of a chain with its `?`s.
    fn link(&self, link: &(Link, usize), shape: Shape) -> Option<String> {
        Some(format!("{}{}", self.link_bare(link, shape.sub_width(link.1)?)?, "?".repeat(link.1)))
    }

    fn link_bare(&self, link: &(Link, usize), shape: Shape) -> Option<String> {
        match &link.0 {
            Link::Method(name, args) => self.overflow(&format!(".{name}"), args, shape, "(", ")", List::Call),
            Link::Field(name) => Some(format!(".{name}")),
            Link::Await => Some(".await".to_string()),
        }
    }

    // ------------------------------------------------------------ operators

    /// `a + b + c`, as rustfmt's `pairs` writes it: on one line, else broken
    /// before each operator.
    fn pairs(&self, r: &R, shape: Shape) -> Option<String> {
        let R::Bin(top, ..) = r else { return None };
        // The operands of the same operator down the left, in order.
        let mut operands: Vec<&R> = Vec::new();
        let mut ops: Vec<&str> = Vec::new();
        let mut node = r;
        let mut right: Vec<&R> = Vec::new();
        while let R::Bin(op, a, b) = node {
            if op != top {
                break;
            }
            right.push(b);
            ops.push(op);
            node = a;
        }
        operands.push(node);
        operands.extend(right.iter().rev());
        ops.reverse();
        let nested = shape.block_indent(TAB).with_max_width().sub_width(shape.rhs_overhead())?;
        let rewrites: Vec<Option<String>> = operands
            .iter()
            .enumerate()
            .map(|(i, operand)| {
                if i == 0 {
                    return self.rewrite(operand, shape);
                }
                self.rewrite(operand, nested.offset_left(ops[i - 1].len() + 1)?)
            })
            .collect();
        // On one line.
        let one = || -> Option<String> {
            let mut result = String::new();
            for (rw, op) in rewrites.iter().zip(&ops) {
                let rw = rw.as_deref()?;
                if !one_line(rw) || result.len() > shape.width {
                    return None;
                }
                result.push_str(&format!("{rw} {op} "));
            }
            let prefix_len = result.len();
            let last = self.rewrite(operands.last()?, shape.offset_left(last_line_width(&result))?)?;
            result.push_str(&last);
            if first_line_width(&result) > shape.width {
                return None;
            }
            if !(one_line(&result) || last.starts_with('{')) && (last.starts_with('(') || prefix_len > TAB) {
                return None;
            }
            fits(result, shape)
        };
        if let Some(result) = one() {
            return Some(result);
        }
        let mut result = rewrites[0].clone()?;
        let inner = pad(nested.indent);
        for (i, (rw, op)) in rewrites[1..].iter().zip(&ops).enumerate() {
            // A short start keeps what follows it on its line, not left alone.
            let offset = if result.contains('\n') { 0 } else { shape.used_width() };
            if last_line_width(&result) + offset <= nested.used_width() {
                let trimmed = width(last_line(&result).trim());
                if let Some(rw) = shape.offset_left(op.len() + 2 + trimmed).and_then(|s| self.rewrite(operands[i + 1], s)) {
                    result.push_str(&format!(" {op} {rw}"));
                    continue;
                }
            }
            result.push_str(&format!("\n{inner}{op} {}", rw.as_deref()?));
        }
        Some(result)
    }

    // ------------------------------------------------------------ structs

    fn struct_lit(&self, path: &str, fields: &[(String, R)], shape: Shape) -> Option<String> {
        if fields.is_empty() {
            return Some(format!("{path} {{}}"));
        }
        let v_shape = Shape { width: MAX.saturating_sub(shape.indent + TAB), indent: shape.indent + TAB, offset: 0 };
        let one_line_width = shape.width.checked_sub(path.len() + 3 + 2).map(|w| min(w, STRUCT_LIT));
        let field_shape = v_shape.sub_width(1)?;
        let items: Vec<String> = fields
            .iter()
            .map(|(name, value)| Some(format!("{name}: {}", self.rewrite(value, field_shape.offset_left(name.len() + 2)?)?)))
            .collect::<Option<_>>()?;
        let total = items.iter().map(|i| width(i)).sum::<usize>() + 2 * (items.len() - 1);
        let horizontal = one_line_width.is_some_and(|w| total <= w) && items.iter().all(|i| one_line(i));
        if horizontal {
            return Some(format!("{path} {{ {} }}", items.join(", ")));
        }
        let inner = pad(v_shape.indent);
        let body: String = items.iter().map(|i| format!("{inner}{i},\n")).collect();
        Some(format!("{path} {{\n{body}{}}}", pad(shape.indent)))
    }
}

/// How a list of arguments is laid out.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Tactic {
    Horizontal,
    Vertical,
    /// As many short ones a line as fit.
    Mixed,
    /// A `format!`: its text on a line, the values on the next.
    Format,
}

/// What a list belongs to: a call or an array ends a list a line with a
/// comma, a macro as it was written, without one.
#[derive(Clone, Copy, Debug, PartialEq)]
enum List {
    Call,
    Macro,
}

/// One line while the items are narrow and all on one line.
fn definitive(list: &[Option<String>], limit: Option<usize>, width_left: usize) -> Tactic {
    let limit = limit.map_or(width_left, |l| min(l, width_left));
    let total = list.iter().map(|i| width(i.as_deref().unwrap_or(""))).sum::<usize>() + 2 * list.len().saturating_sub(1);
    if total <= limit && list.iter().all(|i| one_line(i.as_deref().unwrap_or(""))) {
        Tactic::Horizontal
    } else {
        Tactic::Vertical
    }
}

/// Whether an argument may run on past the call's line, its first line
/// beside the others.
fn can_be_overflowed(r: &R, args: usize) -> bool {
    match r {
        R::Closure(..) => true,
        R::Struct(..) | R::Array(..) | R::Macro(..) | R::Call(..) | R::Method(..) => args == 1,
        R::Prefix(_, x) | R::Try(x) | R::Cast(x, _) => can_be_overflowed(x, args),
        _ => false,
    }
}

fn is_method_call(r: &R) -> bool {
    match r {
        R::Method(..) => true,
        R::Prefix(_, x) | R::Try(x) | R::Cast(x, _) => is_method_call(x),
        _ => false,
    }
}

fn is_nested_call(r: &R) -> bool {
    match r {
        R::Call(..) | R::Macro(..) => true,
        R::Prefix(_, x) | R::Try(x) | R::Cast(x, _) => is_nested_call(x),
        _ => false,
    }
}

/// A literal, a name, or a field, a reference, a cast of one.
fn is_simple(r: &R) -> bool {
    match r {
        R::Atom(text) => !text.contains("::"),
        R::Prefix(_, x) | R::Cast(x, _) | R::Field(x, _) | R::Try(x) => is_simple(x),
        _ => false,
    }
}

/// Whether what a chain starts with ends in a block of its own lines.
fn is_block_like(r: &R, text: &str) -> bool {
    match r {
        R::Call(..) | R::Macro(..) | R::Method(..) | R::Array(..) | R::Struct(..) => text.contains('\n'),
        R::Paren(x) | R::Prefix(_, x) | R::Try(x) => is_block_like(x, text),
        R::Bin(_, _, b) => is_block_like(b, text),
        R::Atom(_) => text.contains('\n') && last_line_width(text) <= TAB,
        _ => false,
    }
}

/// A link of a chain.
#[derive(Debug)]
enum Link<'a> {
    Method(&'a str, &'a [R]),
    Field(&'a str),
    Await,
}

/// A chain's root, the `?`s after it, and its links in order, each with the
/// `?`s after it.
fn links(r: &R) -> (&R, usize, Vec<(Link<'_>, usize)>) {
    let mut out = Vec::new();
    let mut node = r;
    let mut tries = 0;
    loop {
        match node {
            R::Try(x) => {
                tries += 1;
                node = x;
            }
            R::Method(x, name, args) => {
                out.push((Link::Method(name, args), tries));
                tries = 0;
                node = x;
            }
            R::Field(x, name) => {
                out.push((Link::Field(name), tries));
                tries = 0;
                node = x;
            }
            R::Await(x) => {
                out.push((Link::Await, tries));
                tries = 0;
                node = x;
            }
            _ => break,
        }
    }
    out.reverse();
    (node, tries, out)
}

// ---------------------------------------------------------------- statements

/// The right of a `let` or an assignment after `head` (`let x =`), ending
/// with `end` (`;`): beside it, or on the next line where that is better,
/// as rustfmt's `choose_rhs` decides.
pub(super) fn assigned(head: &str, value: &R, end: &str, indent: usize) -> String {
    let shape = Shape::indented(indent).sub_width(end.len()).unwrap_or(Shape::indented(indent));
    let lhs = format!("{}{head}", pad(indent));
    let orig_shape =
        shape.offset_left(width(head) + 1).unwrap_or(Shape { width: 0, offset: width(head) + 1, ..shape });
    let orig = rewrite(value, orig_shape);
    if let Some(text) = &orig {
        if one_line(text) && width(text) <= orig_shape.width {
            return format!("{lhs} {text}{end}\n");
        }
    }
    let new_shape = Shape::indented(indent + TAB).sub_width(orig_shape.rhs_overhead());
    let next = new_shape.and_then(|s| rewrite(value, s));
    let next_line = |text: &str| format!("{lhs}\n{}{text}{end}\n", pad(indent + TAB));
    match (orig, next) {
        (Some(orig), Some(next)) if fits(next.clone(), new_shape.unwrap_or(orig_shape)).is_none() => {
            format!("{lhs} {orig}{end}\n")
        }
        (Some(orig), Some(next)) if prefer_next_line(&orig, &next) => next_line(&next),
        (None, Some(next)) => next_line(&next),
        (Some(orig), _) => format!("{lhs} {orig}{end}\n"),
        (None, None) => format!("{lhs} {}{end}\n", value.flat()),
    }
}

fn prefer_next_line(orig: &str, next: &str) -> bool {
    let ends = |text: &str, c: char| first_line(text).ends_with(c);
    one_line(next)
        || orig.matches('\n').count() > next.matches('\n').count() + 1
        || (ends(orig, '(') && !ends(next, '('))
        || (ends(orig, '{') && !ends(next, '{'))
        || (ends(orig, '[') && !ends(next, '['))
}

/// An expression as a statement at an indent, ending with `end` (`;`, or
/// nothing for the value a block gives).
pub(super) fn statement(value: &R, end: &str, indent: usize) -> String {
    let shape = Shape::indented(indent).sub_width(end.len()).unwrap_or(Shape::indented(indent));
    let text = rewrite(value, shape).unwrap_or_else(|| value.flat());
    format!("{}{text}{end}\n", pad(indent))
}

/// `keyword value {` at an indent: an `if`, `return`; the brace on a line of
/// its own after a condition that is not.
pub(super) fn opening(keyword: &str, value: &R, indent: usize) -> String {
    let offset = keyword.len() + 1;
    let shape = Shape::indented(indent).offset_left(offset).unwrap_or(Shape::indented(indent));
    let text = rewrite(value, shape).unwrap_or_else(|| value.flat());
    let budget = MAX.saturating_sub(indent + offset + 2);
    // A last line led by more than the keyword's indent leaves the brace a line of its own.
    let led = last_line(&text).len() - last_line(&text).trim_start().len();
    let newline_brace = (!one_line(&text) || width(&text) > budget) && (!last_line_extendable(&text) || led > indent);
    if newline_brace {
        return format!("{p}{keyword} {text}\n{p}{{\n", p = pad(indent));
    }
    format!("{}{keyword} {text} {{\n", pad(indent))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(text: &str) -> R {
        R::atom(text)
    }

    #[test]
    fn calls_stay_on_a_line_while_they_are_narrow() {
        let fail = R::call("fail", vec![a("409"), R::Macro("format".into(), vec![R::text("Order {} is not a draft."), a("order.number")])]);
        let ret = R::call("Err", vec![fail]);
        assert_eq!(statement(&R::Prefix("return ", Box::new(ret)), ";", 12), "            return Err(fail(409, format!(\"Order {} is not a draft.\", order.number)));\n");
        let long = R::call(
            "fail",
            vec![a("422"), R::text("An order with nothing on it cannot be paid, and this text runs on past the width.")],
        );
        assert_eq!(
            statement(&R::Prefix("return ", Box::new(R::call("Err", vec![long]))), ";", 8),
            "        return Err(fail(\n            422,\n            \"An order with nothing on it cannot be paid, and this text runs on past the width.\",\n        ));\n"
        );
    }

    #[test]
    fn chains_break_a_link_a_line_once_they_are_wide() {
        let query = R::call("Order::query", vec![])
            .method("filter", vec![R::call("col", vec![R::text("status")]).method("eq", vec![R::text("paid")])])
            .method("order_by", vec![R::call("col", vec![R::text("created_at")]).method("asc", vec![])])
            .method("limit", vec![a("100")])
            .method("get", vec![])
            .awaited();
        assert_eq!(
            assigned("let mut orders: Vec<Order> =", &query, ";", 8),
            "        let mut orders: Vec<Order> = Order::query()\n            .filter(col(\"status\").eq(\"paid\"))\n            .order_by(col(\"created_at\").asc())\n            .limit(100)\n            .get()\n            .await?;\n"
        );
        let update = a("order").method("update", vec![]).method("status", vec![R::text("paid")]).awaited();
        assert_eq!(statement(&update, ";", 8), "        order.update().status(\"paid\").await?;\n");
    }

    #[test]
    fn a_long_argument_overflows_or_goes_on_a_line_of_its_own() {
        let chain = R::call("OrderItem::query", vec![])
            .method("filter", vec![R::call("col", vec![R::text("order_id")]).method("eq", vec![a("order.id")])])
            .method("filter", vec![R::call("col", vec![R::text("status")]).method("eq", vec![R::text("x")])]);
        let count = R::call("count_of", vec![chain]).awaited();
        assert_eq!(
            assigned("let lines =", &count, ";", 4),
            "    let lines = count_of(\n        OrderItem::query()\n            .filter(col(\"order_id\").eq(order.id))\n            .filter(col(\"status\").eq(\"x\")),\n    )\n    .await?;\n"
        );
    }

    #[test]
    fn sums_break_before_their_operators() {
        let sum = R::bin(
            "+",
            R::bin("+", R::call("text_of", vec![a("&aaaaaaaaaaaaaaaaaaaaaaa")]), R::borrow(R::call("text_of", vec![a("&bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb")]))),
            R::borrow(R::call("text_of", vec![a("&cccccccccccccccccccccccccccccc")])),
        );
        assert_eq!(
            assigned("let a =", &sum, ";", 4),
            "    let a = text_of(&aaaaaaaaaaaaaaaaaaaaaaa)\n        + &text_of(&bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb)\n        + &text_of(&cccccccccccccccccccccccccccccc);\n"
        );
    }

    #[test]
    fn a_struct_of_fields_22_wide_stays_on_a_line() {
        let at = R::Struct("NewFollowerNotification".into(), vec![("follow".into(), a("follow").method("clone", vec![]))]);
        assert_eq!(statement(&at.method("send", vec![a("person")]).awaited(), ";", 8), "        NewFollowerNotification { follow: follow.clone() }.send(person).await?;\n");
        let over = R::Struct("NewFollowerNotification".into(), vec![("follows".into(), a("follow").method("clone", vec![]))]);
        assert!(statement(&over, ";", 8).starts_with("        NewFollowerNotification {\n"));
    }

    #[test]
    fn a_struct_stays_on_a_line_while_its_fields_are_few() {
        let one = R::Struct("SendReceiptJob".into(), vec![("order".into(), a("order").method("clone", vec![]))]);
        assert_eq!(statement(&one.clone().method("dispatch", vec![]).awaited(), ";", 8), "        SendReceiptJob { order: order.clone() }.dispatch().await?;\n");
        let two = R::Struct("SendReceiptJob".into(), vec![("order".into(), a("order").method("clone", vec![])), ("note".into(), a("x"))]);
        assert_eq!(
            statement(&two.method("dispatch", vec![]).awaited(), ";", 4),
            "    SendReceiptJob {\n        order: order.clone(),\n        note: x,\n    }\n    .dispatch()\n    .await?;\n"
        );
    }
}
