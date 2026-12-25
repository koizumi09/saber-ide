//! Python-style literal type inference used by the `literal` node, mirrored
//! from `src/lib/canvas/literals.ts`.

fn digit_group_is_valid(text: &str, allow_leading_underscore: bool) -> bool {
    if text.is_empty() || text.ends_with('_') || text.contains("__") {
        return false;
    }
    if text.starts_with('_') && !allow_leading_underscore {
        return false;
    }
    text.chars().all(|c| c == '_' || c.is_ascii_alphanumeric())
}

fn prefixed_digits_valid(rest: &str, predicate: impl Fn(char) -> bool) -> bool {
    if !digit_group_is_valid(rest, true) {
        return false;
    }
    rest.chars().all(|c| c == '_' || predicate(c))
}

fn is_int(text: &str) -> bool {
    let unsigned = text.strip_prefix(['+', '-']).unwrap_or(text);
    if let Some(rest) = unsigned
        .strip_prefix("0x")
        .or_else(|| unsigned.strip_prefix("0X"))
    {
        return prefixed_digits_valid(rest, |c| c.is_ascii_hexdigit());
    }
    if let Some(rest) = unsigned
        .strip_prefix("0b")
        .or_else(|| unsigned.strip_prefix("0B"))
    {
        return prefixed_digits_valid(rest, |c| matches!(c, '0' | '1'));
    }
    if let Some(rest) = unsigned
        .strip_prefix("0o")
        .or_else(|| unsigned.strip_prefix("0O"))
    {
        return prefixed_digits_valid(rest, |c| matches!(c, '0'..='7'));
    }
    if let Some(rest) = unsigned.strip_prefix('0') {
        return rest.chars().all(|c| c == '_' || c == '0');
    }
    let Some(first) = unsigned.chars().next() else {
        return false;
    };
    if !matches!(first, '1'..='9') {
        return false;
    }
    digit_group_is_valid(unsigned, false)
        && unsigned.chars().all(|c| c.is_ascii_digit() || c == '_')
}

fn is_float(text: &str) -> bool {
    let unsigned = text.strip_prefix(['+', '-']).unwrap_or(text);
    if !unsigned.contains('.') && !unsigned.contains(['e', 'E']) {
        return false;
    }
    // Remove a valid exponent first, then validate the mantissa.
    let (mantissa, exponent) = match unsigned.find(['e', 'E']) {
        Some(index) => (&unsigned[..index], Some(&unsigned[index + 1..])),
        None => (unsigned, None),
    };
    if let Some(exponent) = exponent {
        let exponent = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
        if exponent.is_empty() || !exponent.chars().all(|c| c.is_ascii_digit() || c == '_') {
            return false;
        }
        if exponent.starts_with('_') || exponent.ends_with('_') || exponent.contains("__") {
            return false;
        }
    }
    if mantissa.matches('.').count() > 1 {
        return false;
    }
    let (whole, fraction) = match mantissa.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (mantissa, None),
    };
    let valid_digits = |digits: &str, allow_empty: bool| -> bool {
        if digits.is_empty() {
            return allow_empty;
        }
        !digits.starts_with('_')
            && !digits.ends_with('_')
            && !digits.contains("__")
            && digits.chars().all(|c| c.is_ascii_digit() || c == '_')
    };
    let fraction = fraction.unwrap_or("");
    if mantissa.contains('.') {
        if !valid_digits(whole, true) || !valid_digits(fraction, false) {
            return false;
        }
    } else if exponent.is_none() || !valid_digits(whole, false) {
        return false;
    }
    // A trailing/leading dot form (".5"/"5.") is valid in the TS regex.
    if mantissa == "." {
        return false;
    }
    true
}

fn is_string_literal(text: &str) -> Option<&'static str> {
    let prefix_len = text
        .chars()
        .take_while(|c| matches!(c, 'r' | 'R' | 'u' | 'U' | 'b' | 'B'))
        .count();
    if prefix_len > 2 {
        return None;
    }
    let prefix = &text[..prefix_len];
    let rest = &text[prefix_len..];
    let body = if let Some(body) = rest.strip_prefix("'''") {
        body.strip_suffix("'''")?
    } else if let Some(body) = rest.strip_prefix("\"\"\"") {
        body.strip_suffix("\"\"\"")?
    } else if let Some(body) = rest.strip_prefix('\'') {
        body.strip_suffix('\'')?
    } else if let Some(body) = rest.strip_prefix('"') {
        body.strip_suffix('"')?
    } else {
        return None;
    };
    // For non-triple strings reject unescaped quotes by ensuring the suffix
    // match consumed the final delimiter; the TS regex allows escapes inside.
    let prefix_lower = prefix.to_ascii_lowercase();
    if prefix_lower.contains('f') {
        Some("string")
    } else if prefix_lower.contains('b') {
        Some("bytes")
    } else {
        let _ = body;
        Some("string")
    }
}

fn has_top_level_char(text: &str, target: char) -> bool {
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for ch in text.chars() {
        if let Some(active) = quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == active {
                quote = None;
            }
            continue;
        }
        match ch {
            '\'' | '"' => quote = Some(ch),
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            _ if ch == target && depth == 0 => return true,
            _ => {}
        }
    }
    false
}

pub fn infer_literal_type(value: &str) -> String {
    let text = value.trim();
    if text.is_empty() {
        return "string".into();
    }
    if text == "True" || text == "False" {
        return "bool".into();
    }
    if text == "None" {
        return "NoneType".into();
    }
    if let Some(kind) = is_string_literal(text) {
        return kind.into();
    }
    if is_int(text) {
        return "int".into();
    }
    if is_float(text) {
        return "float".into();
    }
    if text.starts_with('[') && text.ends_with(']') {
        return "list".into();
    }
    if text.starts_with('{') && text.ends_with('}') {
        let inner = text[1..text.len() - 1].trim();
        return if inner.is_empty() || has_top_level_char(inner, ':') {
            "dict".into()
        } else {
            "set".into()
        };
    }
    if text.starts_with('(') && text.ends_with(')') {
        let inner = text[1..text.len() - 1].trim();
        if inner.is_empty() || has_top_level_char(inner, ',') {
            return "tuple".into();
        }
        return infer_literal_type(inner);
    }
    "string".into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn infers_common_literals() {
        assert_eq!(infer_literal_type("42"), "int");
        assert_eq!(infer_literal_type("-0x_ff"), "int");
        assert_eq!(infer_literal_type("1.5e3"), "float");
        assert_eq!(infer_literal_type("True"), "bool");
        assert_eq!(infer_literal_type("None"), "NoneType");
        assert_eq!(infer_literal_type("r'text'"), "string");
        assert_eq!(infer_literal_type("b'bytes'"), "bytes");
        assert_eq!(infer_literal_type("f'x{1}'"), "string");
        assert_eq!(infer_literal_type("\"hello\""), "string");
        assert_eq!(infer_literal_type("[1, 2]"), "list");
        assert_eq!(infer_literal_type("{\"a\": 1}"), "dict");
        assert_eq!(infer_literal_type("{1, 2}"), "set");
        assert_eq!(infer_literal_type("(1, 2)"), "tuple");
        assert_eq!(infer_literal_type("(1)"), "int");
        assert_eq!(infer_literal_type("hello"), "string");
        assert_eq!(infer_literal_type(""), "string");
    }
}
