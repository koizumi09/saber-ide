//! Parse and rewrite top-level script function signatures for Python and
//! Rust node scripts.
//!
//! The catalog owns the wiring shape (pin names/order/arity, exec pins, and
//! metadata); the script signature owns parameter names and optional type
//! annotations. For Python, annotations are optional assertions and an
//! unannotated/missing annotation maps to the `dynamic` pin type. For Rust,
//! annotations are mandatory and map to canonical concrete types.
//!
//! Rewriting replaces only the parameter list and return annotation in place,
//! preserving the function body, docstrings, comments elsewhere, and any other
//! functions in a shared script file.

use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScriptContractError {
    FunctionNotFound { name: String },
    Unsupported(String),
}

impl fmt::Display for ScriptContractError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FunctionNotFound { name } => {
                write!(f, "script has no top-level function '{name}'")
            }
            Self::Unsupported(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for ScriptContractError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptParam {
    pub name: String,
    /// Canonical concrete type string; `None` means dynamic/unannotated.
    pub type_annotation: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScriptOutput {
    /// Function declares/returns no values (`-> None` / `-> ()` / no return).
    None,
    /// Single value with an optional concrete canonical type.
    Single(Option<String>),
    /// Tuple return with per-element optional concrete canonical types.
    Tuple(Vec<Option<String>>),
    /// No/unsupported return annotation: types are runtime-owned.
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptSignature {
    pub name: String,
    pub params: Vec<ScriptParam>,
    pub output: ScriptOutput,
    /// Leading `inbox` parameter (persistent invocation).
    pub persistent: bool,
}

impl ScriptSignature {
    pub fn input_types(&self) -> Vec<Option<String>> {
        self.params
            .iter()
            .map(|param| param.type_annotation.clone())
            .collect()
    }
}

// ---------------------------------------------------------------------------
// Type annotation mapping
// ---------------------------------------------------------------------------

fn split_top_level(text: &str, separator: char) -> Result<Vec<String>, String> {
    let chars: Vec<char> = text.chars().collect();
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut depth = 0i32;
    let mut in_string: Option<char> = None;
    let mut escaped = false;
    for (index, ch) in chars.iter().copied().enumerate() {
        if let Some(quote) = in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == quote {
                in_string = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => in_string = Some(ch),
            '(' | '[' | '{' | '<' => depth += 1,
            ')' | ']' | '}' | '>' => depth -= 1,
            _ if ch == separator && depth == 0 => {
                parts.push(chars[start..index].iter().collect());
                start = index + 1;
            }
            _ => {}
        }
    }
    if in_string.is_some() || depth != 0 {
        return Err("unbalanced brackets or strings".into());
    }
    parts.push(chars[start..].iter().collect());
    Ok(parts)
}

fn strip_outer_generic<'a>(text: &'a str, names: &[&str]) -> Option<&'a str> {
    let trimmed = text.trim();
    for name in names {
        if let Some(rest) = trimmed.strip_prefix(name)
            && rest.starts_with('[')
            && rest.ends_with(']')
        {
            return Some(&rest[1..rest.len() - 1]);
        }
    }
    None
}

fn strip_rust_generic<'a>(text: &'a str, names: &[&str]) -> Option<&'a str> {
    let trimmed = text.trim();
    for name in names {
        if let Some(rest) = trimmed.strip_prefix(name)
            && rest.starts_with('<')
            && rest.ends_with('>')
        {
            return Some(&rest[1..rest.len() - 1]);
        }
    }
    None
}

fn is_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first == '_' || first.is_ascii_alphabetic())
        && chars.all(|ch| ch == '_' || ch.is_ascii_alphanumeric())
}

fn is_nominal_name(name: &str) -> bool {
    name.chars()
        .next()
        .is_some_and(|ch| ch.is_ascii_uppercase())
}

/// Map a Python type annotation to a canonical Saber type string.
///
/// Returns `None` for unrecognized/ambiguous annotations (`object`, `Any`,
/// bare `list`/`dict`, unknown lowercase names) which become `dynamic` pins.
pub fn python_annotation_to_canonical(text: &str) -> Option<String> {
    let mut trimmed = text.trim();
    if let Some(rest) = trimmed.strip_prefix("typing.") {
        trimmed = rest.trim();
    }
    // Stringified forward annotations: `"Point"`.
    if trimmed.len() >= 2
        && ((trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
    {
        trimmed = trimmed[1..trimmed.len() - 1].trim();
    }
    if trimmed.is_empty() {
        return None;
    }
    if let Some(inner) = strip_outer_generic(trimmed, &["list", "List", "Sequence", "sequence"]) {
        let canonical = python_annotation_to_canonical(inner)?;
        return Some(format!("list<{canonical}>"));
    }
    if let Some(inner) = strip_outer_generic(trimmed, &["dict", "Dict", "Mapping", "mapping"]) {
        let parts = split_top_level(inner, ',').ok()?;
        if parts.len() != 2 {
            return None;
        }
        let key = python_annotation_to_canonical(&parts[0])?;
        if key != "string" {
            return None;
        }
        let value = python_annotation_to_canonical(&parts[1])?;
        return Some(format!("map<string, {value}>"));
    }
    match trimmed {
        "bool" => Some("bool".into()),
        "int" => Some("int".into()),
        "float" => Some("float".into()),
        "str" | "string" => Some("string".into()),
        "bytes" => Some("bytes".into()),
        "Value" => Some("Value".into()),
        "Error" => Some("Error".into()),
        other => {
            if other.starts_with("Result[") && other.ends_with(']') {
                let inner =
                    python_annotation_to_canonical(&other["Result[".len()..other.len() - 1])?;
                return Some(format!("Result<{inner}>"));
            }
            if other.starts_with("Optional[") {
                return None;
            }
            if is_identifier(other) && is_nominal_name(other) {
                Some(other.to_string())
            } else {
                None
            }
        }
    }
}

/// Map a canonical Saber type string to a Python annotation.
///
/// Returns `None` for dynamic pins (no annotation) and for types that cannot
/// be represented losslessly as a Python annotation (callers should omit the
/// annotation, keeping the pin dynamic or preserving it on the catalog side).
pub fn python_type_annotation(canonical: &str) -> Option<String> {
    let trimmed = canonical.trim();
    if trimmed == "dynamic" || trimmed.is_empty() {
        return None;
    }
    let inner_of = |prefix: &str| -> Option<&str> {
        trimmed
            .strip_prefix(prefix)
            .and_then(|rest| rest.strip_suffix('>'))
    };
    if let Some(inner) = inner_of("list<") {
        let inner = python_type_annotation(inner)?;
        return Some(format!("list[{inner}]"));
    }
    if let Some(inner) = inner_of("map<") {
        let parts = split_top_level(inner, ',').ok()?;
        if parts.len() != 2 || parts[0].trim() != "string" {
            return None;
        }
        let value = python_type_annotation(parts[1].trim())?;
        return Some(format!("dict[str, {value}]"));
    }
    if let Some(inner) = inner_of("Result<") {
        let inner = python_type_annotation(inner)?;
        return Some(format!("Result[{inner}]"));
    }
    match trimmed {
        "bool" => Some("bool".into()),
        "int" => Some("int".into()),
        "float" => Some("float".into()),
        "string" => Some("str".into()),
        "bytes" => Some("bytes".into()),
        "Value" => Some("Value".into()),
        "Error" => Some("Error".into()),
        other if is_identifier(other) && is_nominal_name(other) => Some(other.to_string()),
        _ => None,
    }
}

/// Map a canonical Saber type string to a Rust annotation.
pub fn rust_type_annotation(canonical: &str) -> Result<String, ScriptContractError> {
    let trimmed = canonical.trim();
    let inner_of = |prefix: &str| -> Option<&str> {
        trimmed
            .strip_prefix(prefix)
            .and_then(|rest| rest.strip_suffix('>'))
    };
    if trimmed == "dynamic" {
        return Err(ScriptContractError::Unsupported(
            "dynamic pins are only supported for Python scripts".into(),
        ));
    }
    if let Some(inner) = inner_of("list<") {
        return Ok(format!("Vec<{}>", rust_type_annotation(inner)?));
    }
    if let Some(inner) = inner_of("map<") {
        let parts = split_top_level(inner, ',').map_err(ScriptContractError::Unsupported)?;
        if parts.len() != 2 || parts[0].trim() != "string" {
            return Err(ScriptContractError::Unsupported(format!(
                "unsupported map type '{trimmed}'"
            )));
        }
        return Ok(format!(
            "HashMap<String, {}>",
            rust_type_annotation(parts[1].trim())?
        ));
    }
    if let Some(inner) = inner_of("Result<") {
        return Ok(format!("Result<{}>", rust_type_annotation(inner)?));
    }
    match trimmed {
        "bool" => Ok("bool".into()),
        "int" => Ok("i64".into()),
        "float" => Ok("f64".into()),
        "string" => Ok("String".into()),
        "bytes" => Ok("Vec<u8>".into()),
        "Value" => Ok("SaberValue".into()),
        "Error" => Ok("Error".into()),
        other if is_identifier(other) => Ok(other.to_string()),
        _ => Err(ScriptContractError::Unsupported(format!(
            "unsupported canonical type '{trimmed}'"
        ))),
    }
}

/// Map a Rust type annotation to a canonical Saber type string.
pub fn rust_annotation_to_canonical(text: &str) -> Result<String, ScriptContractError> {
    let mut trimmed = text.trim();
    if let Some(rest) = trimmed.strip_prefix("&mut ") {
        trimmed = rest.trim();
    } else if let Some(rest) = trimmed.strip_prefix('&') {
        trimmed = rest.trim();
        if let Some(rest) = trimmed.strip_prefix("'static ") {
            trimmed = rest.trim();
        }
    }
    if trimmed.is_empty() {
        return Err(ScriptContractError::Unsupported(
            "empty Rust type annotation".into(),
        ));
    }
    if let Some(inner) = strip_rust_generic(trimmed, &["Vec"]) {
        if inner.trim() == "u8" {
            return Ok("bytes".into());
        }
        return Ok(format!("list<{}>", rust_annotation_to_canonical(inner)?));
    }
    if let Some(inner) = strip_rust_generic(trimmed, &["HashMap", "BTreeMap", "IndexMap"]) {
        let parts = split_top_level(inner, ',').map_err(ScriptContractError::Unsupported)?;
        if parts.len() != 2 {
            return Err(ScriptContractError::Unsupported(format!(
                "unsupported map type '{trimmed}'"
            )));
        }
        let key = rust_annotation_to_canonical(parts[0].trim())?;
        if key != "string" {
            return Err(ScriptContractError::Unsupported(format!(
                "map key type must be string, got '{key}'"
            )));
        }
        return Ok(format!(
            "map<string, {}>",
            rust_annotation_to_canonical(parts[1].trim())?
        ));
    }
    if let Some(inner) = strip_rust_generic(trimmed, &["Result"]) {
        return Ok(format!("Result<{}>", rust_annotation_to_canonical(inner)?));
    }
    match trimmed {
        "bool" => Ok("bool".into()),
        "i8" | "i16" | "i32" | "i64" | "i128" | "isize" | "u8" | "u16" | "u32" | "u64" | "u128"
        | "usize" => Ok("int".into()),
        "f32" | "f64" => Ok("float".into()),
        "String" | "str" => Ok("string".into()),
        "SaberValue" | "Value" => Ok("Value".into()),
        "Error" => Ok("Error".into()),
        other if is_identifier(other) && is_nominal_name(other) => Ok(other.to_string()),
        other => Err(ScriptContractError::Unsupported(format!(
            "unsupported Rust type annotation '{other}'"
        ))),
    }
}

// ---------------------------------------------------------------------------
// Python parsing
// ---------------------------------------------------------------------------

struct PythonHeader {
    open_paren: usize,
    close_paren: usize,
    colon: usize,
}

fn python_function_header(source: &str, function_name: &str) -> Option<PythonHeader> {
    let mut offset = 0usize;
    let mut triple: Option<&str> = None;
    while offset <= source.len() {
        let line_end = source[offset..]
            .find('\n')
            .map(|index| offset + index)
            .unwrap_or(source.len());
        let line = &source[offset..line_end];
        if let Some(delim) = triple {
            if line.contains(delim) {
                triple = None;
            }
            offset = line_end + 1;
            continue;
        }
        let trimmed = line.trim_start_matches([' ', '\t']);
        if trimmed.starts_with("\"\"\"") || trimmed.starts_with("'''") {
            let delim = &trimmed[..3];
            if trimmed.matches(delim).count() % 2 == 1 {
                triple = Some(delim);
            }
            offset = line_end + 1;
            continue;
        }
        let leading = line.len() - trimmed.len();
        if leading == 0 && !line.starts_with([' ', '\t']) {
            let (keyword_offset, rest) = if let Some(rest) = trimmed.strip_prefix("async def ") {
                (8usize, rest)
            } else if let Some(rest) = trimmed.strip_prefix("def ") {
                (4usize, rest)
            } else {
                (0, "")
            };
            if keyword_offset > 0 {
                let rest_start = offset + keyword_offset;
                let name_end = rest
                    .find(|ch: char| !(ch == '_' || ch.is_ascii_alphanumeric()))
                    .unwrap_or(rest.len());
                let name = &rest[..name_end];
                if name == function_name {
                    let after_name = rest_start + name_end;
                    let open_rel = source[after_name..].find('(')?;
                    let open_paren = after_name + open_rel;
                    let close_paren = matching_paren(source, open_paren)?;
                    let colon = python_header_colon(source, close_paren + 1)?;
                    return Some(PythonHeader {
                        open_paren,
                        close_paren,
                        colon,
                    });
                }
            }
        }
        offset = line_end + 1;
    }
    None
}

fn matching_paren(source: &str, open: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut depth = 0i32;
    let mut index = open;
    let mut in_string: Option<u8> = None;
    let mut triple: Option<&[u8]> = None;
    while index < bytes.len() {
        if let Some(delim) = triple {
            if source[index..].starts_with(std::str::from_utf8(delim).ok()?) {
                index += 3;
                triple = None;
            } else {
                index += 1;
            }
            continue;
        }
        if let Some(quote) = in_string {
            if bytes[index] == b'\\' {
                index += 2;
                continue;
            }
            if bytes[index] == quote {
                in_string = None;
            }
            index += 1;
            continue;
        }
        if source[index..].starts_with("\"\"\"") {
            triple = Some(b"\"\"\"");
            index += 3;
            continue;
        }
        if source[index..].starts_with("'''") {
            triple = Some(b"'''");
            index += 3;
            continue;
        }
        match bytes[index] {
            b'#' => {
                index = source[index..]
                    .find('\n')
                    .map(|relative| index + relative)
                    .unwrap_or(bytes.len());
                continue;
            }
            b'"' | b'\'' => in_string = Some(bytes[index]),
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => {
                depth -= 1;
                if depth == 0 && bytes[index] == b')' {
                    return Some(index);
                }
            }
            _ => {}
        }
        index += 1;
    }
    None
}

fn python_header_colon(source: &str, start: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut index = start;
    let mut depth = 0i32;
    let mut in_string: Option<u8> = None;
    while index < bytes.len() {
        if let Some(quote) = in_string {
            if bytes[index] == b'\\' {
                index += 2;
                continue;
            }
            if bytes[index] == quote {
                in_string = None;
            }
            index += 1;
            continue;
        }
        match bytes[index] {
            b'#' => {
                index = source[index..]
                    .find('\n')
                    .map(|relative| index + relative)
                    .unwrap_or(bytes.len());
                continue;
            }
            b'"' | b'\'' => in_string = Some(bytes[index]),
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b':' if depth == 0 => return Some(index),
            b'\n' if depth == 0 => return None,
            _ => {}
        }
        index += 1;
    }
    None
}

fn parse_python_params(params_text: &str) -> Result<Vec<ScriptParam>, ScriptContractError> {
    let mut params = Vec::new();
    let trimmed = params_text.trim();
    if trimmed.is_empty() {
        return Ok(params);
    }
    // Strip inline comments line-by-line before splitting.
    let cleaned: String = params_text
        .lines()
        .map(|line| {
            let mut in_string: Option<char> = None;
            let mut escaped = false;
            for (index, ch) in line.char_indices() {
                if let Some(quote) = in_string {
                    if escaped {
                        escaped = false;
                    } else if ch == '\\' {
                        escaped = true;
                    } else if ch == quote {
                        in_string = None;
                    }
                } else if ch == '"' || ch == '\'' {
                    in_string = Some(ch);
                } else if ch == '#' {
                    return &line[..index];
                }
            }
            line
        })
        .collect::<Vec<_>>()
        .join(" ");
    for part in split_top_level(&cleaned, ',').map_err(ScriptContractError::Unsupported)? {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        if part.starts_with('*') || part == "/" {
            return Err(ScriptContractError::Unsupported(format!(
                "unsupported Python parameter form '{part}' (varargs, keyword-only, and positional-only parameters are not supported)"
            )));
        }
        let without_default = split_top_level(part, '=')
            .map_err(ScriptContractError::Unsupported)?
            .into_iter()
            .next()
            .unwrap_or_default();
        let without_default = without_default.trim();
        let (name, annotation) = match split_top_level(without_default, ':')
            .map_err(ScriptContractError::Unsupported)?
            .as_slice()
        {
            [name] => (name.trim().to_string(), None),
            [name, annotation] => (name.trim().to_string(), Some(annotation.trim().to_string())),
            _ => {
                return Err(ScriptContractError::Unsupported(format!(
                    "invalid Python parameter '{part}'"
                )));
            }
        };
        if !is_identifier(&name) {
            return Err(ScriptContractError::Unsupported(format!(
                "invalid Python parameter name '{name}'"
            )));
        }
        let type_annotation = annotation.and_then(|raw| python_annotation_to_canonical(&raw));
        params.push(ScriptParam {
            name,
            type_annotation,
        });
    }
    Ok(params)
}

fn parse_python_output(annotation: Option<&str>) -> ScriptOutput {
    let Some(annotation) = annotation else {
        return ScriptOutput::Unknown;
    };
    let trimmed = annotation.trim();
    if trimmed.is_empty() {
        return ScriptOutput::Unknown;
    }
    if trimmed == "None" || trimmed == "NoneType" || trimmed == "none" {
        return ScriptOutput::None;
    }
    if let Some(inner) = strip_outer_generic(trimmed, &["tuple", "Tuple"]) {
        let Ok(parts) = split_top_level(inner, ',') else {
            return ScriptOutput::Unknown;
        };
        let items = parts
            .iter()
            .map(|part| python_annotation_to_canonical(part.trim()))
            .collect::<Vec<_>>();
        if items.len() == 1 {
            return ScriptOutput::Single(items[0].clone());
        }
        return ScriptOutput::Tuple(items);
    }
    if trimmed == "tuple" || trimmed == "Tuple" {
        return ScriptOutput::Unknown;
    }
    ScriptOutput::Single(python_annotation_to_canonical(trimmed))
}

// ---------------------------------------------------------------------------
// Rust parsing
// ---------------------------------------------------------------------------

struct RustHeader {
    open_paren: usize,
    close_paren: usize,
    body_open: usize,
    has_return_arrow: bool,
}

fn rust_function_header(source: &str, function_name: &str) -> Option<RustHeader> {
    let bytes = source.as_bytes();
    let mut index = 0usize;
    let mut depth = 0i32;
    let mut in_string = false;
    let mut in_char = false;
    let mut line_comment = false;
    let mut block_comment = 0i32;
    while index < bytes.len() {
        if line_comment {
            if bytes[index] == b'\n' {
                line_comment = false;
            }
            index += 1;
            continue;
        }
        if block_comment > 0 {
            if source[index..].starts_with("/*") {
                block_comment += 1;
                index += 2;
            } else if source[index..].starts_with("*/") {
                block_comment -= 1;
                index += 2;
            } else {
                index += 1;
            }
            continue;
        }
        if in_string {
            if bytes[index] == b'\\' {
                index += 2;
                continue;
            }
            if bytes[index] == b'"' {
                in_string = false;
            }
            index += 1;
            continue;
        }
        if in_char {
            if bytes[index] == b'\\' {
                index += 2;
                continue;
            }
            if bytes[index] == b'\'' {
                in_char = false;
            }
            index += 1;
            continue;
        }
        if source[index..].starts_with("//") {
            line_comment = true;
            index += 2;
            continue;
        }
        if source[index..].starts_with("/*") {
            block_comment = 1;
            index += 2;
            continue;
        }
        match bytes[index] {
            b'"' => in_string = true,
            b'\'' => in_char = true,
            b'{' => depth += 1,
            b'}' => depth -= 1,
            _ => {}
        }
        if depth == 0
            && source[index..].starts_with("fn")
            && (index == 0 || !(bytes[index - 1] as char).is_ascii_alphanumeric())
            && bytes
                .get(index + 2)
                .is_some_and(|byte| byte.is_ascii_whitespace())
        {
            let mut cursor = index + 2;
            while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                cursor += 1;
            }
            let name_start = cursor;
            while cursor < bytes.len()
                && ((bytes[cursor] as char).is_ascii_alphanumeric() || bytes[cursor] == b'_')
            {
                cursor += 1;
            }
            let name = &source[name_start..cursor];
            if name == function_name {
                let mut open_cursor = cursor;
                while open_cursor < bytes.len() && bytes[open_cursor] != b'(' {
                    open_cursor += 1;
                }
                if open_cursor >= bytes.len() {
                    return None;
                }
                let close_paren = matching_rust_paren(source, open_cursor)?;
                let (body_open, has_return_arrow) = rust_body_open(source, close_paren + 1)?;
                return Some(RustHeader {
                    open_paren: open_cursor,
                    close_paren,
                    body_open,
                    has_return_arrow,
                });
            }
        }
        index += 1;
    }
    None
}

fn matching_rust_paren(source: &str, open: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut depth = 0i32;
    let mut index = open;
    let mut in_string = false;
    let mut in_char = false;
    while index < bytes.len() {
        if in_string {
            if bytes[index] == b'\\' {
                index += 2;
                continue;
            }
            if bytes[index] == b'"' {
                in_string = false;
            }
            index += 1;
            continue;
        }
        if in_char {
            if bytes[index] == b'\\' {
                index += 2;
                continue;
            }
            if bytes[index] == b'\'' {
                in_char = false;
            }
            index += 1;
            continue;
        }
        match bytes[index] {
            b'"' => in_string = true,
            b'\'' => in_char = true,
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => {
                depth -= 1;
                if depth == 0 && bytes[index] == b')' {
                    return Some(index);
                }
            }
            _ => {}
        }
        index += 1;
    }
    None
}

/// Find the opening brace of a Rust function body after its parameter list,
/// also reporting whether a `->` return arrow occurred before it.
fn rust_body_open(source: &str, start: usize) -> Option<(usize, bool)> {
    let bytes = source.as_bytes();
    let mut index = start;
    let mut depth = 0i32;
    let mut in_string = false;
    let mut in_char = false;
    let mut has_arrow = false;
    while index < bytes.len() {
        if in_string {
            if bytes[index] == b'\\' {
                index += 2;
                continue;
            }
            if bytes[index] == b'"' {
                in_string = false;
            }
            index += 1;
            continue;
        }
        if in_char {
            if bytes[index] == b'\\' {
                index += 2;
                continue;
            }
            if bytes[index] == b'\'' {
                in_char = false;
            }
            index += 1;
            continue;
        }
        if source[index..].starts_with("//") {
            index = source[index..]
                .find('\n')
                .map(|relative| index + relative)
                .unwrap_or(bytes.len());
            continue;
        }
        if source[index..].starts_with("->") && depth == 0 {
            has_arrow = true;
            index += 2;
            continue;
        }
        match bytes[index] {
            b'"' => in_string = true,
            b'\'' => in_char = true,
            b'(' | b'[' => depth += 1,
            b')' | b']' => depth -= 1,
            b'<' if depth == 0 => {
                // Generic return type brackets; track them loosely only when
                // they look like type generics (identifier immediately before).
                let prev = index.checked_sub(1).and_then(|i| bytes.get(i)).copied();
                if prev.is_some_and(|b| (b as char).is_ascii_alphanumeric() || b == b'>') {
                    depth += 1;
                }
            }
            b'>' if depth > 0 => {
                // Do not treat the `>` of `->` as a closing angle bracket.
                if index > 0 && bytes[index - 1] == b'-' {
                    // arrow already consumed
                } else {
                    depth -= 1;
                }
            }
            b'{' if depth == 0 => return Some((index, has_arrow)),
            b';' if depth == 0 => return None,
            _ => {}
        }
        index += 1;
    }
    None
}

fn parse_rust_params(params_text: &str) -> Result<Vec<ScriptParam>, ScriptContractError> {
    let mut params = Vec::new();
    let cleaned: String = params_text
        .lines()
        .map(|line| line.split("//").next().unwrap_or(line))
        .collect::<Vec<_>>()
        .join(" ");
    for part in split_top_level(&cleaned, ',').map_err(ScriptContractError::Unsupported)? {
        let mut part = part.trim();
        if part.is_empty() {
            continue;
        }
        if let Some(rest) = part.strip_prefix("mut ") {
            part = rest.trim();
        }
        let (name, ty) = match split_top_level(part, ':')
            .map_err(ScriptContractError::Unsupported)?
            .as_slice()
        {
            [name, ty] => (name.trim().to_string(), ty.trim().to_string()),
            _ => {
                return Err(ScriptContractError::Unsupported(format!(
                    "unsupported Rust parameter form '{part}' (parameters must be `name: Type`)"
                )));
            }
        };
        if !is_identifier(&name) {
            return Err(ScriptContractError::Unsupported(format!(
                "unsupported Rust parameter name '{name}'"
            )));
        }
        if ty == "&mut Inbox" {
            return Err(ScriptContractError::Unsupported(
                "inbox parameter must be the leading persistent parameter".into(),
            ));
        }
        let canonical = rust_annotation_to_canonical(&ty)?;
        params.push(ScriptParam {
            name,
            type_annotation: Some(canonical),
        });
    }
    Ok(params)
}

fn parse_rust_output(return_text: Option<&str>) -> Result<ScriptOutput, ScriptContractError> {
    let Some(text) = return_text else {
        return Ok(ScriptOutput::None);
    };
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed == "()" {
        return Ok(ScriptOutput::None);
    }
    if trimmed.starts_with('(') && trimmed.ends_with(')') {
        let inner = &trimmed[1..trimmed.len() - 1];
        let parts = split_top_level(inner, ',').map_err(ScriptContractError::Unsupported)?;
        if parts.len() == 1 {
            return Ok(ScriptOutput::Single(Some(rust_annotation_to_canonical(
                parts[0].trim(),
            )?)));
        }
        if parts.last().is_some_and(|last| last.trim().is_empty()) {
            let parts = &parts[..parts.len() - 1];
            if parts.is_empty() {
                return Ok(ScriptOutput::None);
            }
            if parts.len() == 1 {
                return Ok(ScriptOutput::Single(Some(rust_annotation_to_canonical(
                    parts[0].trim(),
                )?)));
            }
            let mut items = Vec::new();
            for part in parts {
                items.push(Some(rust_annotation_to_canonical(part.trim())?));
            }
            return Ok(ScriptOutput::Tuple(items));
        }
        let mut items = Vec::new();
        for part in parts {
            items.push(Some(rust_annotation_to_canonical(part.trim())?));
        }
        return Ok(ScriptOutput::Tuple(items));
    }
    Ok(ScriptOutput::Single(Some(rust_annotation_to_canonical(
        trimmed,
    )?)))
}

// ---------------------------------------------------------------------------
// Public parse / rewrite
// ---------------------------------------------------------------------------

pub fn parse_signature(
    language: &str,
    source: &str,
    function_name: &str,
) -> Result<ScriptSignature, ScriptContractError> {
    match language {
        "python" => {
            let header = python_function_header(source, function_name).ok_or_else(|| {
                ScriptContractError::FunctionNotFound {
                    name: function_name.to_string(),
                }
            })?;
            let params_text = &source[header.open_paren + 1..header.close_paren];
            let mut params = parse_python_params(params_text)?;
            let return_segment = &source[header.close_paren + 1..header.colon];
            let return_annotation = return_segment.trim().strip_prefix("->").map(str::trim);
            let persistent = params
                .first()
                .is_some_and(|param| param.name == "inbox" && param.type_annotation.is_none());
            if persistent {
                params.remove(0);
            }
            let output = parse_python_output(return_annotation);
            Ok(ScriptSignature {
                name: function_name.to_string(),
                params,
                output,
                persistent,
            })
        }
        "rust" => {
            let header = rust_function_header(source, function_name).ok_or_else(|| {
                ScriptContractError::FunctionNotFound {
                    name: function_name.to_string(),
                }
            })?;
            let raw_params = &source[header.open_paren + 1..header.close_paren];
            let cleaned_params: String = raw_params
                .lines()
                .map(|line| line.split("//").next().unwrap_or(line))
                .collect::<Vec<_>>()
                .join(" ");
            let mut persistent = false;
            let mut param_parts =
                split_top_level(&cleaned_params, ',').map_err(ScriptContractError::Unsupported)?;
            if let Some(first) = param_parts.first() {
                let normalized = first.split(':').map(str::trim).collect::<Vec<_>>();
                if normalized.len() == 2
                    && normalized[0] == "inbox"
                    && normalized[1] == "&mut Inbox"
                {
                    persistent = true;
                    param_parts.remove(0);
                }
            }
            let params = parse_rust_params(&param_parts.join(", "))?;
            let after_params = &source[header.close_paren + 1..header.body_open];
            let return_text = if header.has_return_arrow {
                after_params
                    .find("->")
                    .map(|index| &after_params[index + 2..])
            } else {
                None
            };
            let return_text = return_text.map(|text| {
                let where_index = find_top_level_keyword(text, "where");
                where_index.map(|index| &text[..index]).unwrap_or(text)
            });
            let output = parse_rust_output(return_text)?;
            Ok(ScriptSignature {
                name: function_name.to_string(),
                params,
                output,
                persistent,
            })
        }
        other => Err(ScriptContractError::Unsupported(format!(
            "unsupported script language '{other}'"
        ))),
    }
}

fn find_top_level_keyword(text: &str, keyword: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut depth = 0i32;
    let mut index = 0usize;
    while index < bytes.len() {
        match bytes[index] {
            b'(' | b'[' | b'{' | b'<' => depth += 1,
            b')' | b']' | b'}' | b'>' => depth -= 1,
            _ => {}
        }
        if depth == 0
            && text[index..].starts_with(keyword)
            && (index == 0 || !(bytes[index - 1] as char).is_ascii_alphanumeric())
            && bytes
                .get(index + keyword.len())
                .is_none_or(|byte| !(*byte as char).is_ascii_alphanumeric())
        {
            return Some(index);
        }
        index += 1;
    }
    None
}

fn render_python_params(target: &ScriptSignature) -> String {
    let mut rendered: Vec<String> = Vec::new();
    if target.persistent {
        rendered.push("inbox".to_string());
    }
    for param in &target.params {
        match param
            .type_annotation
            .as_deref()
            .and_then(python_type_annotation)
        {
            Some(annotation) => rendered.push(format!("{}: {annotation}", param.name)),
            None => rendered.push(param.name.clone()),
        }
    }
    rendered.join(", ")
}

fn render_python_return(target: &ScriptSignature) -> String {
    let annotation = match &target.output {
        ScriptOutput::None => Some("None".to_string()),
        ScriptOutput::Unknown => None,
        ScriptOutput::Single(ty) => ty.as_deref().and_then(python_type_annotation),
        ScriptOutput::Tuple(items) => {
            let rendered = items
                .iter()
                .map(|ty| {
                    ty.as_deref()
                        .and_then(python_type_annotation)
                        .unwrap_or_else(|| "object".to_string())
                })
                .collect::<Vec<_>>();
            Some(format!("tuple[{}]", rendered.join(", ")))
        }
    };
    match annotation {
        Some(annotation) => format!(" -> {annotation}"),
        None => String::new(),
    }
}

fn render_rust_params(target: &ScriptSignature) -> Result<String, ScriptContractError> {
    let mut rendered: Vec<String> = Vec::new();
    if target.persistent {
        rendered.push("inbox: &mut Inbox".to_string());
    }
    for param in &target.params {
        let canonical = param.type_annotation.as_deref().ok_or_else(|| {
            ScriptContractError::Unsupported(format!(
                "Rust parameter '{}' requires a concrete type annotation",
                param.name
            ))
        })?;
        rendered.push(format!(
            "{}: {}",
            param.name,
            rust_type_annotation(canonical)?
        ));
    }
    Ok(rendered.join(", "))
}

fn render_rust_return(target: &ScriptSignature) -> Result<String, ScriptContractError> {
    match &target.output {
        ScriptOutput::None => Ok("()".into()),
        ScriptOutput::Unknown => Err(ScriptContractError::Unsupported(
            "Rust return type is required".into(),
        )),
        ScriptOutput::Single(ty) => {
            let canonical = ty.as_deref().ok_or_else(|| {
                ScriptContractError::Unsupported(
                    "Rust output requires a concrete type annotation".into(),
                )
            })?;
            rust_type_annotation(canonical)
        }
        ScriptOutput::Tuple(items) => {
            if items.len() == 1 {
                return render_rust_return(&ScriptSignature {
                    output: ScriptOutput::Single(items[0].clone()),
                    ..target.clone()
                });
            }
            let mut rendered = Vec::new();
            for item in items {
                let canonical = item.as_deref().ok_or_else(|| {
                    ScriptContractError::Unsupported(
                        "Rust output requires a concrete type annotation".into(),
                    )
                })?;
                rendered.push(rust_type_annotation(canonical)?);
            }
            Ok(format!("({})", rendered.join(", ")))
        }
    }
}

pub fn apply_signature(
    language: &str,
    source: &str,
    function_name: &str,
    target: &ScriptSignature,
) -> Result<String, ScriptContractError> {
    match language {
        "python" => {
            let header = python_function_header(source, function_name).ok_or_else(|| {
                ScriptContractError::FunctionNotFound {
                    name: function_name.to_string(),
                }
            })?;
            let params = render_python_params(target);
            let return_segment = render_python_return(target);
            let mut updated = String::with_capacity(source.len() + 32);
            updated.push_str(&source[..header.open_paren + 1]);
            updated.push_str(&params);
            updated.push_str(&source[header.close_paren..header.close_paren + 1]);
            updated.push_str(&return_segment);
            updated.push_str(&source[header.colon..]);
            Ok(updated)
        }
        "rust" => {
            let header = rust_function_header(source, function_name).ok_or_else(|| {
                ScriptContractError::FunctionNotFound {
                    name: function_name.to_string(),
                }
            })?;
            let params = render_rust_params(target)?;
            let return_type = render_rust_return(target)?;
            let mut updated = String::with_capacity(source.len() + 32);
            updated.push_str(&source[..header.open_paren + 1]);
            updated.push_str(&params);
            updated.push_str(&source[header.close_paren..header.close_paren + 1]);
            updated.push_str(" -> ");
            updated.push_str(&return_type);
            updated.push(' ');
            updated.push_str(&source[header.body_open..]);
            Ok(updated)
        }
        other => Err(ScriptContractError::Unsupported(format!(
            "unsupported script language '{other}'"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PY: &str = "def source() -> int:\n    return 41\n\n\ndef increment(x: int) -> int:\n    \"\"\"add one\"\"\"\n    return x + 1\n";

    #[test]
    fn parses_python_functions_and_annotations() {
        let sig = parse_signature("python", PY, "increment").unwrap();
        assert_eq!(sig.name, "increment");
        assert!(!sig.persistent);
        assert_eq!(
            sig.params,
            vec![ScriptParam {
                name: "x".into(),
                type_annotation: Some("int".into())
            }]
        );
        assert_eq!(sig.output, ScriptOutput::Single(Some("int".into())));

        let src = "def f(a, b: str, c: list[int], d: dict[str, float], e: Point) -> tuple[int, str]:\n    pass\n";
        let sig = parse_signature("python", src, "f").unwrap();
        assert_eq!(
            sig.input_types(),
            vec![
                None,
                Some("string".into()),
                Some("list<int>".into()),
                Some("map<string, float>".into()),
                Some("Point".into()),
            ]
        );
        assert_eq!(
            sig.output,
            ScriptOutput::Tuple(vec![Some("int".into()), Some("string".into())])
        );
    }

    #[test]
    fn python_untyped_and_unknown_annotations_are_dynamic() {
        let src = "def f(x: object, y: list, z: any, w: Foo) -> object:\n    pass\n";
        let sig = parse_signature("python", src, "f").unwrap();
        assert_eq!(
            sig.input_types(),
            vec![None, None, None, Some("Foo".into())]
        );
        assert_eq!(sig.output, ScriptOutput::Single(None));
        assert_eq!(python_annotation_to_canonical("object"), None);
        assert_eq!(python_annotation_to_canonical("list"), None);
        assert_eq!(python_annotation_to_canonical("dict"), None);
    }

    #[test]
    fn python_persistent_detection_and_rewrite_preserves_body() {
        let src = "def wait(inbox, x: int) -> int:\n    msg = inbox.recv()\n    return x\n";
        let sig = parse_signature("python", src, "wait").unwrap();
        assert!(sig.persistent);
        assert_eq!(sig.params.len(), 1);
        let target = ScriptSignature {
            name: "wait".into(),
            params: vec![
                ScriptParam {
                    name: "value".into(),
                    type_annotation: Some("float".into()),
                },
                ScriptParam {
                    name: "extra".into(),
                    type_annotation: None,
                },
            ],
            output: ScriptOutput::Single(Some("string".into())),
            persistent: true,
        };
        let updated = apply_signature("python", src, "wait", &target).unwrap();
        assert!(updated.starts_with(
            "def wait(inbox, value: float, extra) -> str:\n    msg = inbox.recv()\n    return x\n"
        ));
        let reparsed = parse_signature("python", &updated, "wait").unwrap();
        assert_eq!(reparsed.params, target.params);
        assert_eq!(reparsed.output, ScriptOutput::Single(Some("string".into())));
    }

    #[test]
    fn mixed_tuple_annotation_round_trips() {
        let src = "def f(x):\n    return x, x\n";
        let target = ScriptSignature {
            name: "f".into(),
            params: vec![ScriptParam {
                name: "x".into(),
                type_annotation: None,
            }],
            output: ScriptOutput::Tuple(vec![Some("int".into()), None]),
            persistent: false,
        };
        let updated = apply_signature("python", src, "f", &target).unwrap();
        assert!(updated.starts_with("def f(x) -> tuple[int, object]:\n"));
        let reparsed = parse_signature("python", &updated, "f").unwrap();
        assert_eq!(
            reparsed.output,
            ScriptOutput::Tuple(vec![Some("int".into()), None])
        );
    }

    #[test]
    fn rewrites_one_python_function_in_shared_file() {
        let target = ScriptSignature {
            name: "increment".into(),
            params: vec![ScriptParam {
                name: "value".into(),
                type_annotation: Some("float".into()),
            }],
            output: ScriptOutput::Single(Some("float".into())),
            persistent: false,
        };
        let updated = apply_signature("python", PY, "increment", &target).unwrap();
        let sig = parse_signature("python", &updated, "increment").unwrap();
        assert_eq!(sig.params[0].name, "value");
        assert_eq!(sig.params[0].type_annotation.as_deref(), Some("float"));
        assert!(updated.contains("\"\"\"add one\"\"\"\n    return x + 1\n"));
        // Other functions remain untouched.
        let source = parse_signature("python", &updated, "source").unwrap();
        assert_eq!(source.output, ScriptOutput::Single(Some("int".into())));
    }

    #[test]
    fn rust_parse_and_rewrite() {
        let src = "use std::collections::HashMap;\n\n/// doc\npub fn convert(x: i64, items: Vec<String>) -> (i64, String) {\n    (x, items.join(\",\"))\n}\n";
        let sig = parse_signature("rust", src, "convert").unwrap();
        assert_eq!(
            sig.input_types(),
            vec![Some("int".into()), Some("list<string>".into())]
        );
        assert_eq!(
            sig.output,
            ScriptOutput::Tuple(vec![Some("int".into()), Some("string".into())])
        );
        let target = ScriptSignature {
            name: "convert".into(),
            params: vec![
                ScriptParam {
                    name: "count".into(),
                    type_annotation: Some("int".into()),
                },
                ScriptParam {
                    name: "ratio".into(),
                    type_annotation: Some("float".into()),
                },
            ],
            output: ScriptOutput::Single(Some("string".into())),
            persistent: false,
        };
        let updated = apply_signature("rust", src, "convert", &target).unwrap();
        assert!(updated.starts_with(
            "use std::collections::HashMap;\n\n/// doc\npub fn convert(count: i64, ratio: f64) -> String {\n"
        ));
        assert!(updated.contains("    (x, items.join(\",\"))\n}\n"));
        let reparsed = parse_signature("rust", &updated, "convert").unwrap();
        assert_eq!(reparsed.params, target.params);
        assert_eq!(reparsed.output, ScriptOutput::Single(Some("string".into())));
    }

    #[test]
    fn rust_persistent_and_unit_returns() {
        let src = "pub fn server(inbox: &mut Inbox, value: i64) {\n    let _ = value;\n}\n";
        let sig = parse_signature("rust", src, "server").unwrap();
        assert!(sig.persistent);
        assert_eq!(sig.params.len(), 1);
        assert_eq!(sig.output, ScriptOutput::None);
    }

    #[test]
    fn rust_unknown_types_error() {
        let src = "pub fn f(x: weird) -> i64 { x }\n";
        let sig = parse_signature("rust", src, "f");
        assert!(sig.is_err());
    }

    #[test]
    fn rejects_varargs_and_keyword_only_python() {
        assert!(parse_signature("python", "def f(*args):\n    pass\n", "f").is_err());
        assert!(parse_signature("python", "def f(*, x):\n    pass\n", "f").is_err());
        assert!(parse_signature("python", "def f(x, /):\n    pass\n", "f").is_err());
    }

    #[test]
    fn multiline_signatures_and_comments() {
        let src = "def f(\n    x: int,  # count\n    y: str = 'a,b',\n) -> int:\n    return x\n";
        let sig = parse_signature("python", src, "f").unwrap();
        assert_eq!(sig.params.len(), 2);
        assert_eq!(sig.params[0].name, "x");
        assert_eq!(sig.params[1].name, "y");
        assert_eq!(sig.params[1].type_annotation.as_deref(), Some("string"));
        let updated = apply_signature(
            "python",
            src,
            "f",
            &ScriptSignature {
                name: "f".into(),
                params: vec![ScriptParam {
                    name: "z".into(),
                    type_annotation: None,
                }],
                output: ScriptOutput::Unknown,
                persistent: false,
            },
        )
        .unwrap();
        assert!(updated.starts_with("def f(z):\n    return x\n"));
    }

    #[test]
    fn nested_dynamic_not_produced() {
        assert_eq!(python_annotation_to_canonical("list[object]"), None);
        assert_eq!(python_annotation_to_canonical("dict[str, object]"), None);
    }
}
