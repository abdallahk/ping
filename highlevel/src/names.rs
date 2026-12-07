//! Naming conventions shared by the checker and the emitters.

/// `OrderItem` -> `order_item`
pub fn snake(s: &str) -> String {
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if c.is_ascii_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// `order_item` -> `OrderItem`
pub fn studly(s: &str) -> String {
    s.split('_')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let mut c = p.chars();
            match c.next() {
                Some(f) => f.to_ascii_uppercase().to_string() + c.as_str(),
                None => String::new(),
            }
        })
        .collect()
}

pub fn plural(s: &str) -> String {
    let lower = s.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    if lower.ends_with('y') && bytes.len() > 1 && !b"aeiou".contains(&bytes[bytes.len() - 2]) {
        return format!("{}ies", &s[..s.len() - 1]);
    }
    if ["s", "x", "z", "ch", "sh"].iter().any(|e| lower.ends_with(e)) {
        return format!("{s}es");
    }
    format!("{s}s")
}

/// `OrderItem` -> `Order item`, `unit_price` -> `Unit price`.
pub fn words(name: &str) -> String {
    let text = snake(name).replace('_', " ");
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// `OrderItem` -> `order_items`
pub fn table_name(entity: &str) -> String {
    plural(&snake(entity))
}

/// `OrderItem` -> `order-items`
pub fn url_segment(entity: &str) -> String {
    table_name(entity).replace('_', "-")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(snake("OrderItem"), "order_item");
        assert_eq!(studly("tax_for"), "TaxFor");
        assert_eq!(table_name("Category"), "categories");
        assert_eq!(table_name("Address"), "addresses");
        assert_eq!(table_name("Day"), "days");
        assert_eq!(url_segment("OrderItem"), "order-items");
    }
}
