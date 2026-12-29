//! Graph variable sidecar parsing and serialization mirrored from
//! `src/lib/graphVars.ts`.

use crate::model::{GraphVariableDef, IssueSeverity, NodeIssue};
use serde_json::{Map, Value, json};

pub const DEFAULT_QUEUE_CAPACITY: u32 = 64;
pub const DEFAULT_QUEUE_ON_FULL: &str = "error";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct GraphVarsParseResult {
    pub variables: Vec<GraphVariableDef>,
    pub issues: Vec<NodeIssue>,
    pub loaded: bool,
}

fn push_issue(issues: &mut Vec<NodeIssue>, code: &str, message: String) {
    issues.push(NodeIssue {
        code: code.into(),
        severity: IssueSeverity::Error,
        message: format!("flow.vars: {message}"),
    });
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CanonicalValueType {
    Bool,
    Int,
    Float,
    String,
    Bytes,
    Value,
    List(Box<CanonicalValueType>),
    Map(Box<CanonicalValueType>),
}

impl CanonicalValueType {
    pub fn format(&self) -> String {
        match self {
            Self::Bool => "bool".into(),
            Self::Int => "int".into(),
            Self::Float => "float".into(),
            Self::String => "string".into(),
            Self::Bytes => "bytes".into(),
            Self::Value => "Value".into(),
            Self::List(inner) => format!("list<{}>", inner.format()),
            Self::Map(inner) => format!("map<string, {}>", inner.format()),
        }
    }
}

fn split_top_level(text: &str, separator: char) -> Option<(&str, &str)> {
    let mut depth = 0i32;
    for (index, ch) in text.char_indices() {
        match ch {
            '<' => depth += 1,
            '>' => depth -= 1,
            _ if ch == separator && depth == 0 => {
                return Some((&text[..index], &text[index + ch.len_utf8()..]));
            }
            _ => {}
        }
    }
    None
}

fn parse_canonical_type_inner(text: &str) -> Result<CanonicalValueType, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("type cannot be empty".into());
    }
    if crate::schema::type_system().is_dynamic_pin_type(text) {
        return Err(format!(
            "type '{text}' is a dynamic pin type; dynamic is not allowed for variables, values, defaults, or mocks"
        ));
    }
    match text {
        "bool" => return Ok(CanonicalValueType::Bool),
        "int" => return Ok(CanonicalValueType::Int),
        "float" => return Ok(CanonicalValueType::Float),
        "string" => return Ok(CanonicalValueType::String),
        "bytes" => return Ok(CanonicalValueType::Bytes),
        "Value" => return Ok(CanonicalValueType::Value),
        "queue" | "callable" | "job" => {
            return Err(format!(
                "type '{text}' is not a value type; old bare 'queue' and removed callable/job resources are no longer accepted (declare queue variables as queue<T>)"
            ));
        }
        _ => {}
    }
    if let Some(inner) = text.strip_prefix("list<").and_then(|t| t.strip_suffix('>')) {
        return Ok(CanonicalValueType::List(Box::new(
            parse_canonical_type_inner(inner)?,
        )));
    }
    if let Some(inner) = text.strip_prefix("map<").and_then(|t| t.strip_suffix('>')) {
        let Some((key, value)) = split_top_level(inner, ',') else {
            return Err(format!("map type '{text}' needs a value type"));
        };
        if key.trim() != "string" {
            return Err("map keys must be string".into());
        }
        return Ok(CanonicalValueType::Map(Box::new(
            parse_canonical_type_inner(value)?,
        )));
    }
    if text == "list" {
        return Ok(CanonicalValueType::List(Box::new(
            CanonicalValueType::Value,
        )));
    }
    if text == "map" {
        return Ok(CanonicalValueType::Map(Box::new(CanonicalValueType::Value)));
    }
    Err(format!("unsupported type '{text}'"))
}

pub fn parse_canonical_value_type(text: &str) -> Result<String, String> {
    parse_canonical_type_inner(text).map(|parsed| parsed.format())
}

fn is_identifier_text(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

fn parse_canonical_queue_element(text: &str) -> Result<String, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("queue element type cannot be empty".into());
    }
    if crate::schema::type_system().is_dynamic_pin_type(text) {
        return Err("dynamic is not allowed as a queue element type".into());
    }
    match text {
        "bool" | "int" | "float" | "string" | "bytes" | "Value" => return Ok(text.to_string()),
        "queue" | "callable" | "job" => {
            return Err(format!(
                "resource type '{text}' cannot be a queue element type; queue<T> elements use canonical data types"
            ));
        }
        _ => {}
    }
    if let Some(inner) = text.strip_prefix("list<").and_then(|t| t.strip_suffix('>')) {
        let element = parse_canonical_queue_element(inner)?;
        return Ok(format!("list<{element}>"));
    }
    if let Some(inner) = text.strip_prefix("map<").and_then(|t| t.strip_suffix('>')) {
        let Some((key, value)) = split_top_level(inner, ',') else {
            return Err(format!("map type '{text}' needs a value type"));
        };
        if key.trim() != "string" {
            return Err("map keys must be string".into());
        }
        let value = parse_canonical_queue_element(value.trim())?;
        return Ok(format!("map<string, {value}>"));
    }
    if text == "list" {
        return Ok("list<Value>".into());
    }
    if text == "map" {
        return Ok("map<string, Value>".into());
    }
    if text.starts_with("Result<") || text == "Error" || text.starts_with("Result[") {
        return Err(format!(
            "prelude type '{text}' is not supported as a queue element type"
        ));
    }
    if text
        .chars()
        .next()
        .is_some_and(|ch| ch.is_ascii_uppercase())
        && is_identifier_text(text)
    {
        return Ok(text.to_string());
    }
    Err(format!("unsupported canonical queue element type '{text}'"))
}

fn queue_inner_text(raw_type: &str) -> Result<&str, String> {
    let trimmed = raw_type.trim();
    if trimmed == "queue" {
        return Err(
            "old bare 'queue' type is no longer accepted; declare queue variables as queue<T> (e.g. queue<Value> or queue<JobRequest>)"
                .into(),
        );
    }
    if let Some(rest) = trimmed.strip_prefix("queue") {
        let rest = rest.trim_start();
        if let Some(inner) = rest.strip_prefix('<') {
            let inner_trimmed = inner.trim_end();
            if let Some(inner) = inner_trimmed.strip_suffix('>') {
                if inner.contains('>') && !inner.contains('<') {
                    return Err(format!("malformed queue type '{raw_type}'"));
                }
                return Ok(inner.trim());
            }
            return Err(format!(
                "malformed queue type '{raw_type}'; expected queue<T>"
            ));
        }
    }
    Err(format!(
        "malformed queue type '{raw_type}'; expected queue<T>"
    ))
}

/// Parse a `.vars` queue `type` value (`queue<T>`) under an optional language.
/// Returns `(canonical element type, canonical queue<T> type)`.
pub fn parse_queue_variable_type(
    raw_type: &str,
    language: Option<&str>,
) -> Result<(String, String), String> {
    let inner = queue_inner_text(raw_type)?;
    let canonical_element = match language {
        Some("python") => {
            if inner.trim() != "Value" {
                return Err(format!(
                    "Python queues must use queue<Value>, got '{raw_type}'"
                ));
            }
            "Value".to_string()
        }
        Some("rust") => parse_rust_variable_type(inner)
            .map_err(|error| format!("invalid Rust queue element type '{inner}': {error}"))?,
        Some(other) => return Err(format!("unsupported queue language '{other}'")),
        None => parse_canonical_queue_element(inner)?,
    };
    Ok((
        canonical_element.clone(),
        format!("queue<{canonical_element}>"),
    ))
}

pub fn is_queue_type_name(type_name: &str) -> bool {
    let trimmed = type_name.trim();
    trimmed == "queue" || trimmed.starts_with("queue<") || trimmed.starts_with("queue ")
}

pub fn infer_python_value_type(value: &Value) -> String {
    match value {
        Value::Null => "Value".into(),
        Value::Bool(_) => "bool".into(),
        Value::Number(number) => {
            if number.is_i64() || number.is_u64() {
                "int".into()
            } else {
                "float".into()
            }
        }
        Value::String(_) => "string".into(),
        Value::Array(items) => {
            if items.is_empty() {
                return "list<Value>".into();
            }
            let types: std::collections::HashSet<String> =
                items.iter().map(infer_python_value_type).collect();
            if types.len() == 1 {
                let item_type = types.into_iter().next().unwrap();
                if item_type != "Value" {
                    return format!("list<{item_type}>");
                }
            }
            "list<Value>".into()
        }
        Value::Object(entries) => {
            if entries.is_empty() {
                return "map<string, Value>".into();
            }
            let types: std::collections::HashSet<String> =
                entries.values().map(infer_python_value_type).collect();
            if types.len() == 1 {
                let value_type = types.into_iter().next().unwrap();
                if value_type != "Value" {
                    return format!("map<string, {value_type}>");
                }
            }
            "map<string, Value>".into()
        }
    }
}

struct RustTypeParser<'a> {
    text: &'a str,
    pos: usize,
}

impl<'a> RustTypeParser<'a> {
    fn new(text: &'a str) -> Self {
        Self { text, pos: 0 }
    }

    fn skip_ws(&mut self) {
        while let Some(ch) = self.text[self.pos..].chars().next() {
            if ch.is_whitespace() {
                self.pos += ch.len_utf8();
            } else {
                break;
            }
        }
    }

    fn peek(&mut self) -> Option<char> {
        self.skip_ws();
        self.text[self.pos..].chars().next()
    }

    fn expect(&mut self, expected: char) -> Result<(), String> {
        self.skip_ws();
        match self.text[self.pos..].chars().next() {
            Some(ch) if ch == expected => {
                self.pos += ch.len_utf8();
                Ok(())
            }
            _ => Err(format!(
                "expected '{expected}' at position {}",
                self.pos + 1
            )),
        }
    }

    fn peek_identifier(&mut self) -> String {
        self.skip_ws();
        let mut end = self.pos;
        for ch in self.text[self.pos..].chars() {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                end += ch.len_utf8();
            } else {
                break;
            }
        }
        self.text[self.pos..end].to_string()
    }

    fn identifier(&mut self) -> Result<String, String> {
        let name = self.peek_identifier();
        if name.is_empty() {
            return Err(format!("expected a type name at position {}", self.pos + 1));
        }
        self.pos += name.len();
        Ok(name)
    }

    fn parse_type(&mut self) -> Result<String, String> {
        self.skip_ws();
        if self.peek() == Some('&') {
            self.pos += 1;
            self.skip_ws();
            if self.peek() == Some('\'') {
                self.pos += 1;
                while let Some(ch) = self.text[self.pos..].chars().next() {
                    if ch.is_ascii_alphanumeric() || ch == '_' {
                        self.pos += ch.len_utf8();
                    } else {
                        break;
                    }
                }
            }
            return self.parse_type();
        }
        let name = self.identifier()?;
        let result = match name.as_str() {
            "bool" => "bool".to_string(),
            "i8" | "i16" | "i32" | "i64" | "i128" | "isize" | "u8" | "u16" | "u32" | "u64"
            | "u128" | "usize" | "int" => "int".to_string(),
            "f32" | "f64" | "float" => "float".to_string(),
            "String" | "str" | "string" => "string".to_string(),
            "bytes" | "Bytes" => "bytes".to_string(),
            "Value" | "SaberValue" => "Value".to_string(),
            "Vec" | "list" => {
                self.expect('<')?;
                let inner_name = self.peek_identifier();
                let inner = self.parse_type()?;
                self.expect('>')?;
                if name == "Vec" && inner_name == "u8" {
                    "bytes".to_string()
                } else {
                    format!("list<{inner}>")
                }
            }
            "HashMap" | "BTreeMap" | "map" => {
                self.expect('<')?;
                let key = self.parse_type()?;
                if key != "string" {
                    return Err("map keys must be String".into());
                }
                self.expect(',')?;
                let value = self.parse_type()?;
                self.expect('>')?;
                format!("map<string, {value}>")
            }
            _ => {
                return Err(format!(
                    "unsupported Rust type '{name}'; supported types include bool, integer types, float types, String/&str, Vec<T>, HashMap<String, T>, and BTreeMap<String, T>"
                ));
            }
        };
        Ok(result)
    }
}

pub fn parse_rust_variable_type(text: &str) -> Result<String, String> {
    if text.trim().is_empty() {
        return Err("Rust variables require an explicit type".into());
    }
    let trimmed = text.trim();
    let mut parser = RustTypeParser::new(trimmed);
    let parsed = parser.parse_type()?;
    parser.skip_ws();
    if parser.pos != trimmed.len() {
        return Err(format!(
            "unexpected trailing input at position {}",
            parser.pos + 1
        ));
    }
    Ok(parsed)
}

pub fn default_value_for_type(type_name: &str) -> Result<Value, String> {
    let canonical = parse_canonical_value_type(type_name)?;
    if canonical.starts_with("list<") {
        return Ok(json!([]));
    }
    if canonical.starts_with("map<") {
        return Ok(json!({}));
    }
    Ok(match canonical.as_str() {
        "bool" => json!(false),
        "int" => json!(0),
        "float" => json!(0),
        "string" | "bytes" => json!(""),
        "Value" => Value::Null,
        _ => return Err(format!("unsupported variable type '{type_name}'")),
    })
}

fn coerce_inner(value: &Value, parsed: &CanonicalValueType) -> Result<Value, String> {
    match parsed {
        CanonicalValueType::Bool => value
            .as_bool()
            .map(Value::Bool)
            .ok_or_else(|| "expected a bool".to_string()),
        CanonicalValueType::Int => {
            if let Some(number) = value.as_i64() {
                Ok(json!(number))
            } else if let Some(number) = value.as_u64() {
                Ok(json!(number))
            } else {
                Err("expected an integer".into())
            }
        }
        CanonicalValueType::Float => value
            .as_f64()
            .map(|number| json!(number))
            .ok_or_else(|| "expected a number".to_string()),
        CanonicalValueType::String | CanonicalValueType::Bytes => value
            .as_str()
            .map(|text| json!(text))
            .ok_or_else(|| "expected a string".to_string()),
        CanonicalValueType::Value => Ok(value.clone()),
        CanonicalValueType::List(inner) => {
            let Some(items) = value.as_array() else {
                return Err("expected an array".into());
            };
            items
                .iter()
                .map(|item| coerce_inner(item, inner))
                .collect::<Result<Vec<_>, _>>()
                .map(Value::Array)
        }
        CanonicalValueType::Map(inner) => {
            let Some(entries) = value.as_object() else {
                return Err("expected an object".into());
            };
            let mut result = Map::new();
            for (key, item) in entries {
                result.insert(key.clone(), coerce_inner(item, inner)?);
            }
            Ok(Value::Object(result))
        }
    }
}

pub fn coerce_value_for_type(value: &Value, type_name: &str) -> Result<Value, String> {
    let parsed = parse_canonical_type_inner(type_name)?;
    coerce_inner(value, &parsed)
}

pub fn parse_graph_vars_detailed(raw: Option<&str>) -> GraphVarsParseResult {
    let Some(raw) = raw else {
        return GraphVarsParseResult::default();
    };
    let mut issues = Vec::new();
    let parsed: Value = match serde_json::from_str(raw) {
        Ok(value) => value,
        Err(error) => {
            push_issue(
                &mut issues,
                "vars-invalid",
                format!("invalid graph variables JSON: {error}"),
            );
            return GraphVarsParseResult {
                variables: Vec::new(),
                issues,
                loaded: true,
            };
        }
    };
    let Some(root) = parsed.as_object() else {
        push_issue(
            &mut issues,
            "vars-invalid",
            "root must be a JSON object".into(),
        );
        return GraphVarsParseResult {
            variables: Vec::new(),
            issues,
            loaded: true,
        };
    };
    if root.get("version").and_then(Value::as_i64).unwrap_or(1) != 1 {
        push_issue(
            &mut issues,
            "vars-version",
            format!(
                "unsupported vars version {}",
                root.get("version").cloned().unwrap_or(Value::Null)
            ),
        );
    }
    let empty_vars = Value::Array(Vec::new());
    let vars = match root.get("variables") {
        None => &empty_vars,
        Some(value) if value.is_array() => value,
        Some(_) => {
            push_issue(
                &mut issues,
                "vars-invalid",
                "'variables' must be an array".into(),
            );
            return GraphVarsParseResult {
                variables: Vec::new(),
                issues,
                loaded: true,
            };
        }
    };
    let mut result = Vec::new();
    let mut seen_ids = std::collections::HashSet::new();
    let mut seen_names = std::collections::HashSet::new();
    for (index, item) in vars.as_array().unwrap().iter().enumerate() {
        let Some(obj) = item.as_object() else {
            push_issue(
                &mut issues,
                "vars-invalid",
                format!("variables[{index}] must be an object"),
            );
            continue;
        };
        let id = obj
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        let name = obj
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        if id.is_empty() {
            push_issue(
                &mut issues,
                "vars-invalid",
                format!("variables[{index}].id must be a non-empty string"),
            );
            continue;
        }
        if name.is_empty() {
            push_issue(
                &mut issues,
                "vars-invalid",
                format!("variable '{id}' needs a non-empty name"),
            );
            continue;
        }
        if seen_ids.contains(id) || seen_names.contains(name) {
            push_issue(
                &mut issues,
                "vars-duplicate",
                format!("duplicate variable id '{id}' or name '{name}'"),
            );
            continue;
        }
        let raw_language = obj.get("language");
        let language: Option<&str> = match raw_language {
            None | Some(Value::Null) => None,
            Some(Value::String(lang)) if lang == "python" || lang == "rust" => Some(lang.as_str()),
            Some(other) => {
                push_issue(
                    &mut issues,
                    "vars-language",
                    format!(
                        "variable '{name}' has unsupported language {other}; supported languages are: python, rust"
                    ),
                );
                continue;
            }
        };
        let initializer = match obj.get("initializer") {
            None => None,
            Some(Value::Object(map)) => Some(map),
            Some(_) => {
                push_issue(
                    &mut issues,
                    "vars-initializer",
                    format!("variable '{name}' initializer must be an object"),
                );
                continue;
            }
        };
        let initializer = initializer.cloned().unwrap_or_default();
        let raw_type = obj.get("type");
        let raw_type_text = raw_type.and_then(Value::as_str).map(str::trim);
        if let Some(type_text) = raw_type_text
            && matches!(type_text, "callable" | "job")
        {
            push_issue(
                &mut issues,
                "vars-type",
                format!(
                    "variable '{name}' uses removed resource type '{type_text}'; callable/job resources were retired (use queue<T> for data queues)"
                ),
            );
            continue;
        }
        if raw_type.is_some() && raw_type_text.is_none() && !matches!(language, Some("python")) {
            push_issue(
                &mut issues,
                "vars-type",
                format!("variable '{name}' type must be a string"),
            );
            continue;
        }
        if raw_type_text.is_some_and(is_queue_type_name) {
            let mut capacity = DEFAULT_QUEUE_CAPACITY;
            if let Some(raw_capacity) = initializer.get("capacity") {
                if let Some(value) = raw_capacity
                    .as_u64()
                    .and_then(|v| u32::try_from(v).ok())
                    .filter(|v| *v > 0)
                {
                    capacity = value;
                } else {
                    push_issue(
                        &mut issues,
                        "vars-capacity",
                        format!("variable '{name}' capacity must be a positive integer"),
                    );
                }
            }
            if let Some(raw_on_full) = initializer.get("onFull") {
                match raw_on_full.as_str() {
                    Some("error") => {}
                    Some("wait") => push_issue(
                        &mut issues,
                        "vars-on-full",
                        format!(
                            "variable '{name}' onFull 'wait' was removed; queue full behavior is error-only in v1 (use \"error\")"
                        ),
                    ),
                    _ => push_issue(
                        &mut issues,
                        "vars-on-full",
                        format!("variable '{name}' onFull must be 'error'"),
                    ),
                }
            }
            let raw_type = raw_type_text.expect("checked");
            let (canonical_element, data_type) = match parse_queue_variable_type(raw_type, language)
            {
                Ok(parsed) => parsed,
                Err(error) => {
                    push_issue(
                        &mut issues,
                        "vars-type",
                        format!("variable '{name}' has invalid queue type '{raw_type}': {error}"),
                    );
                    continue;
                }
            };
            seen_ids.insert(id.to_string());
            seen_names.insert(name.to_string());
            let declared_type = if language == Some("rust") {
                queue_inner_text(raw_type).ok().map(str::to_string)
            } else {
                None
            };
            result.push(GraphVariableDef {
                id: Some(id.into()),
                name: name.into(),
                data_type,
                scope: Some(if language.is_some() {
                    "language".into()
                } else {
                    "agnostic".into()
                }),
                language: language.map(str::to_string),
                declared_type,
                kind: Some("queue".into()),
                capacity: Some(capacity),
                on_full: Some(DEFAULT_QUEUE_ON_FULL.to_string()),
                initial_value: Some(Value::Null),
            });
            let _ = canonical_element;
            continue;
        }
        let raw_value = initializer.get("value").cloned();
        if language == Some("python") {
            if let Some(raw_type) = raw_type
                && !raw_type.is_string()
            {
                push_issue(
                    &mut issues,
                    "vars-type",
                    format!("variable '{name}' type must be a string"),
                );
                continue;
            }
            let value = raw_value.clone().unwrap_or(Value::Null);
            let inferred = infer_python_value_type(&value);
            if let Some(raw_type) = raw_type.and_then(Value::as_str) {
                let trimmed = raw_type.trim();
                if !trimmed.is_empty() && trimmed != "Value" && trimmed != inferred {
                    push_issue(
                        &mut issues,
                        "vars-type",
                        format!(
                            "Python variable '{name}' type is inferred from its initializer value as '{inferred}', not '{trimmed}'"
                        ),
                    );
                    continue;
                }
            }
            let initial_value = match coerce_value_for_type(&value, &inferred) {
                Ok(value) => value,
                Err(error) => {
                    push_issue(
                        &mut issues,
                        "vars-value",
                        format!("variable '{name}' initializer value is invalid: {error}"),
                    );
                    continue;
                }
            };
            seen_ids.insert(id.to_string());
            seen_names.insert(name.to_string());
            result.push(GraphVariableDef {
                id: Some(id.into()),
                name: name.into(),
                data_type: inferred,
                scope: Some("language".into()),
                language: Some("python".into()),
                declared_type: None,
                kind: Some("value".into()),
                capacity: Some(DEFAULT_QUEUE_CAPACITY),
                on_full: Some(DEFAULT_QUEUE_ON_FULL.into()),
                initial_value: Some(initial_value),
            });
            continue;
        }
        if language == Some("rust") {
            let Some(raw_type) = raw_type
                .and_then(Value::as_str)
                .filter(|t| !t.trim().is_empty())
            else {
                push_issue(
                    &mut issues,
                    "vars-type",
                    format!("Rust variable '{name}' needs an explicit type"),
                );
                continue;
            };
            let canonical = match parse_rust_variable_type(raw_type) {
                Ok(canonical) => canonical,
                Err(error) => {
                    push_issue(
                        &mut issues,
                        "vars-type",
                        format!("Rust variable '{name}' has invalid type '{raw_type}': {error}"),
                    );
                    continue;
                }
            };
            let value = raw_value
                .unwrap_or_else(|| default_value_for_type(&canonical).unwrap_or(Value::Null));
            let initial_value = match coerce_value_for_type(&value, &canonical) {
                Ok(value) => value,
                Err(error) => {
                    push_issue(
                        &mut issues,
                        "vars-value",
                        format!("Rust variable '{name}' initializer value is invalid: {error}"),
                    );
                    continue;
                }
            };
            seen_ids.insert(id.to_string());
            seen_names.insert(name.to_string());
            result.push(GraphVariableDef {
                id: Some(id.into()),
                name: name.into(),
                data_type: canonical,
                scope: Some("language".into()),
                language: Some("rust".into()),
                declared_type: Some(raw_type.trim().into()),
                kind: Some("value".into()),
                capacity: Some(DEFAULT_QUEUE_CAPACITY),
                on_full: Some(DEFAULT_QUEUE_ON_FULL.into()),
                initial_value: Some(initial_value),
            });
            continue;
        }
        let Some(raw_type) = raw_type
            .and_then(Value::as_str)
            .filter(|t| !t.trim().is_empty())
        else {
            push_issue(
                &mut issues,
                "vars-type",
                format!("variable '{name}' needs a type"),
            );
            continue;
        };
        let canonical = match parse_canonical_value_type(raw_type) {
            Ok(canonical) => canonical,
            Err(error) => {
                push_issue(
                    &mut issues,
                    "vars-type",
                    format!("variable '{name}' has unsupported type '{raw_type}': {error}"),
                );
                continue;
            }
        };
        let value =
            raw_value.unwrap_or_else(|| default_value_for_type(&canonical).unwrap_or(Value::Null));
        let initial_value = match coerce_value_for_type(&value, &canonical) {
            Ok(value) => value,
            Err(error) => {
                push_issue(
                    &mut issues,
                    "vars-value",
                    format!("variable '{name}' initializer value is invalid: {error}"),
                );
                continue;
            }
        };
        seen_ids.insert(id.to_string());
        seen_names.insert(name.to_string());
        result.push(GraphVariableDef {
            id: Some(id.into()),
            name: name.into(),
            data_type: canonical,
            scope: Some("agnostic".into()),
            language: None,
            declared_type: None,
            kind: Some("value".into()),
            capacity: Some(DEFAULT_QUEUE_CAPACITY),
            on_full: Some(DEFAULT_QUEUE_ON_FULL.into()),
            initial_value: Some(initial_value),
        });
    }
    GraphVarsParseResult {
        variables: result,
        issues,
        loaded: true,
    }
}

struct PythonLiteralParser {
    chars: Vec<char>,
    pos: usize,
}

impl PythonLiteralParser {
    fn new(text: &str) -> Self {
        Self {
            chars: text.chars().collect(),
            pos: 0,
        }
    }

    fn parse(mut self) -> Result<Value, String> {
        self.skip_ws();
        if self.pos >= self.chars.len() {
            return Err("value is empty".into());
        }
        let value = self.parse_value()?;
        self.skip_ws();
        if self.pos != self.chars.len() {
            return Err(format!(
                "unexpected character '{}' at position {}",
                self.chars[self.pos],
                self.pos + 1
            ));
        }
        Ok(value)
    }

    fn skip_ws(&mut self) {
        while self.pos < self.chars.len() && self.chars[self.pos].is_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn match_word(&mut self, word: &str) -> bool {
        let word_chars: Vec<char> = word.chars().collect();
        if self.pos + word_chars.len() > self.chars.len() {
            return false;
        }
        if self.chars[self.pos..self.pos + word_chars.len()] != word_chars[..] {
            return false;
        }
        if let Some(next) = self.chars.get(self.pos + word_chars.len())
            && (next.is_ascii_alphanumeric() || *next == '_')
        {
            return false;
        }
        self.pos += word_chars.len();
        true
    }

    fn parse_value(&mut self) -> Result<Value, String> {
        self.skip_ws();
        let Some(ch) = self.peek() else {
            return Err("unexpected end of value".into());
        };
        if self.match_word("None") {
            return Ok(Value::Null);
        }
        if self.match_word("True") {
            return Ok(Value::Bool(true));
        }
        if self.match_word("False") {
            return Ok(Value::Bool(false));
        }
        if ch == '\'' || ch == '"' {
            return self.parse_string(false).map(Value::String);
        }
        if (ch == 'r' || ch == 'R')
            && matches!(self.chars.get(self.pos + 1), Some('\'') | Some('"'))
        {
            self.pos += 1;
            return self.parse_string(true).map(Value::String);
        }
        match ch {
            '[' => self.parse_sequence('[', ']'),
            '(' => self.parse_tuple(),
            '{' => self.parse_dict(),
            '+' | '-' | '.' => self.parse_number().map(Value::Number),
            _ if ch.is_ascii_digit() => self.parse_number().map(Value::Number),
            _ => Err(format!(
                "unexpected character '{ch}' at position {}",
                self.pos + 1
            )),
        }
    }

    fn parse_number(&mut self) -> Result<serde_json::Number, String> {
        let start = self.pos;
        let mut pos = self.pos;
        if matches!(self.chars.get(pos), Some('+') | Some('-')) {
            pos += 1;
        }
        let unsigned_start = pos;
        let radix = if self.chars.get(pos) == Some(&'0') {
            match self.chars.get(pos + 1) {
                Some('x') | Some('X') => Some(16),
                Some('o') | Some('O') => Some(8),
                Some('b') | Some('B') => Some(2),
                _ => None,
            }
        } else {
            None
        };
        let (number_text, mut is_float);
        if let Some(radix) = radix {
            pos += 2;
            let digits_start = pos;
            while let Some(ch) = self.chars.get(pos) {
                if ch.is_digit(radix) || *ch == '_' {
                    pos += 1;
                } else {
                    break;
                }
            }
            if pos == digits_start {
                return Err(format!("invalid number at position {}", start + 1));
            }
            let digits: String = self.chars[unsigned_start + 2..pos]
                .iter()
                .filter(|ch| **ch != '_')
                .collect();
            let sign = if self.chars[start] == '-' {
                -1i128
            } else {
                1i128
            };
            let Some(value) = i128::from_str_radix(&digits, radix).ok() else {
                return Err(format!("invalid number at position {}", start + 1));
            };
            let value = value.saturating_mul(sign);
            let number = if value >= 0
                && let Ok(value) = i64::try_from(value)
            {
                serde_json::Number::from(value)
            } else {
                serde_json::Number::from_f64(value as f64)
                    .ok_or_else(|| format!("invalid number at position {}", start + 1))?
            };
            self.pos = pos;
            self.check_number_tail(start)?;
            return Ok(number);
        }
        let mut saw_digits = false;
        while let Some(ch) = self.chars.get(pos) {
            if ch.is_ascii_digit() || *ch == '_' {
                saw_digits = true;
                pos += 1;
            } else {
                break;
            }
        }
        is_float = false;
        let decimal_start = pos;
        if self.chars.get(pos) == Some(&'.') {
            is_float = true;
            pos += 1;
            while let Some(ch) = self.chars.get(pos) {
                if ch.is_ascii_digit() || *ch == '_' {
                    saw_digits = true;
                    pos += 1;
                } else {
                    break;
                }
            }
        }
        if !saw_digits {
            return Err(format!("invalid number at position {}", start + 1));
        }
        if matches!(self.chars.get(pos), Some('e') | Some('E')) {
            is_float = true;
            pos += 1;
            if matches!(self.chars.get(pos), Some('+') | Some('-')) {
                pos += 1;
            }
            let exp_start = pos;
            while let Some(ch) = self.chars.get(pos) {
                if ch.is_ascii_digit() || *ch == '_' {
                    pos += 1;
                } else {
                    break;
                }
            }
            if pos == exp_start {
                return Err(format!("invalid number at position {}", start + 1));
            }
        }
        let _ = decimal_start;
        number_text = self.chars[start..pos]
            .iter()
            .filter(|ch| **ch != '_')
            .collect::<String>();
        self.pos = pos;
        self.check_number_tail(start)?;
        if is_float
            || number_text.contains('.')
            || number_text.contains('e')
            || number_text.contains('E')
        {
            let value: f64 = number_text
                .parse()
                .map_err(|_| format!("invalid number '{}'", number_text))?;
            return serde_json::Number::from_f64(value)
                .ok_or_else(|| format!("invalid number '{}'", number_text));
        }
        if let Ok(value) = number_text.parse::<i64>() {
            return Ok(serde_json::Number::from(value));
        }
        if let Ok(value) = number_text.parse::<u64>() {
            return Ok(serde_json::Number::from(value));
        }
        let value: f64 = number_text
            .parse()
            .map_err(|_| format!("invalid number '{}'", number_text))?;
        serde_json::Number::from_f64(value)
            .ok_or_else(|| format!("invalid number '{}'", number_text))
    }

    fn check_number_tail(&self, start: usize) -> Result<(), String> {
        if let Some(next) = self.peek()
            && (next.is_ascii_alphabetic() || next == '_')
        {
            return Err(format!(
                "invalid number near '{}{next}' at position {}",
                self.chars[start..self.pos].iter().collect::<String>(),
                start + 1
            ));
        }
        Ok(())
    }

    fn parse_string(&mut self, raw: bool) -> Result<String, String> {
        let quote = self.peek().ok_or_else(|| "expected string".to_string())?;
        let triple = self.chars.get(self.pos + 1) == Some(&quote)
            && self.chars.get(self.pos + 2) == Some(&quote);
        let delimiter_len = if triple { 3 } else { 1 };
        self.pos += delimiter_len;
        let mut result = String::new();
        loop {
            if self.pos >= self.chars.len() {
                return Err("unterminated string".into());
            }
            if delimiter_len == 3
                && self.pos + 3 <= self.chars.len()
                && self.chars[self.pos..self.pos + 3]
                    .iter()
                    .all(|ch| *ch == quote)
            {
                self.pos += 3;
                return Ok(result);
            }
            if delimiter_len == 1 && self.chars[self.pos] == quote {
                self.pos += 1;
                return Ok(result);
            }
            let ch = self.chars[self.pos];
            if ch == '\n' && delimiter_len == 1 {
                return Err(format!("unterminated string at position {}", self.pos + 1));
            }
            if !raw && ch == '\\' {
                self.pos += 1;
                let Some(escape) = self.peek() else {
                    return Err("unterminated escape sequence".into());
                };
                self.pos += 1;
                match escape {
                    'n' => result.push('\n'),
                    'r' => result.push('\r'),
                    't' => result.push('\t'),
                    'b' => result.push('\u{0008}'),
                    'f' => result.push('\u{000c}'),
                    'v' => result.push('\u{000b}'),
                    'a' => result.push('\u{0007}'),
                    '\\' => result.push('\\'),
                    '\'' => result.push('\''),
                    '"' => result.push('"'),
                    '0' => result.push('\0'),
                    'x' => result.push(self.parse_hex_escape(2)?),
                    'u' => result.push(self.parse_hex_escape(4)?),
                    'U' => result.push(self.parse_hex_escape(8)?),
                    '\n' => {}
                    other => {
                        result.push('\\');
                        result.push(other);
                    }
                }
            } else {
                result.push(ch);
                self.pos += 1;
            }
        }
    }

    fn parse_hex_escape(&mut self, length: usize) -> Result<char, String> {
        if self.pos + length > self.chars.len() {
            return Err(format!("invalid hex escape at position {}", self.pos + 1));
        }
        let hex: String = self.chars[self.pos..self.pos + length].iter().collect();
        let value = u32::from_str_radix(&hex, 16)
            .map_err(|_| format!("invalid hex escape at position {}", self.pos + 1))?;
        let ch = char::from_u32(value)
            .ok_or_else(|| format!("invalid hex escape at position {}", self.pos + 1))?;
        self.pos += length;
        Ok(ch)
    }

    fn parse_sequence(&mut self, open: char, close: char) -> Result<Value, String> {
        if self.peek() != Some(open) {
            return Err(format!("expected '{open}'"));
        }
        self.pos += 1;
        let mut values = Vec::new();
        loop {
            self.skip_ws();
            if self.peek() == Some(close) {
                self.pos += 1;
                return Ok(Value::Array(values));
            }
            values.push(self.parse_value()?);
            self.skip_ws();
            match self.peek() {
                Some(',') => {
                    self.pos += 1;
                }
                Some(ch) if ch == close => {
                    self.pos += 1;
                    return Ok(Value::Array(values));
                }
                _ => {
                    return Err(format!(
                        "expected ',' or '{close}' at position {}",
                        self.pos + 1
                    ));
                }
            }
        }
    }

    fn parse_tuple(&mut self) -> Result<Value, String> {
        if self.peek() != Some('(') {
            return Err("expected '('".into());
        }
        self.pos += 1;
        self.skip_ws();
        if self.peek() == Some(')') {
            self.pos += 1;
            return Ok(Value::Array(Vec::new()));
        }
        let mut values = Vec::new();
        let mut had_comma = false;
        loop {
            self.skip_ws();
            if self.peek() == Some(')') {
                self.pos += 1;
                break;
            }
            values.push(self.parse_value()?);
            self.skip_ws();
            match self.peek() {
                Some(',') => {
                    had_comma = true;
                    self.pos += 1;
                }
                Some(')') => {
                    self.pos += 1;
                    break;
                }
                _ => {
                    return Err(format!("expected ',' or ')' at position {}", self.pos + 1));
                }
            }
        }
        if !had_comma && values.len() == 1 {
            Ok(values.pop().unwrap())
        } else {
            Ok(Value::Array(values))
        }
    }

    fn parse_dict(&mut self) -> Result<Value, String> {
        if self.peek() != Some('{') {
            return Err("expected '{'".into());
        }
        self.pos += 1;
        let mut map = Map::new();
        loop {
            self.skip_ws();
            if self.peek() == Some('}') {
                self.pos += 1;
                return Ok(Value::Object(map));
            }
            let key = self.parse_value()?;
            let Value::String(key) = key else {
                return Err(format!(
                    "map keys must be strings (position {})",
                    self.pos + 1
                ));
            };
            self.skip_ws();
            if self.peek() != Some(':') {
                return Err(format!(
                    "expected ':' after key at position {}",
                    self.pos + 1
                ));
            }
            self.pos += 1;
            let value = self.parse_value()?;
            map.insert(key, value);
            self.skip_ws();
            match self.peek() {
                Some(',') => {
                    self.pos += 1;
                }
                Some('}') => {
                    self.pos += 1;
                    return Ok(Value::Object(map));
                }
                _ => {
                    return Err(format!("expected ',' or '}}' at position {}", self.pos + 1));
                }
            }
        }
    }
}

pub fn parse_python_literal(text: &str) -> Result<Value, String> {
    PythonLiteralParser::new(text).parse()
}

pub fn parse_python_variable_value(text: &str) -> Result<(String, Value), String> {
    if text.trim().is_empty() {
        return Err("Initial value is required.".into());
    }
    let value = parse_python_literal(text)?;
    let inferred = infer_python_value_type(&value);
    let coerced = coerce_value_for_type(&value, &inferred)?;
    Ok((inferred, coerced))
}

pub fn parse_json_variable_value(text: &str) -> Result<Value, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("Initial value is required.".into());
    }
    serde_json::from_str(trimmed)
        .map_err(|error| format!("Initial value must be valid JSON: {error}"))
}

pub fn variable_value_error(value: &Value, type_name: &str) -> Option<String> {
    coerce_value_for_type(value, type_name).err()
}

pub fn variable_default_text(type_name: &str) -> Result<String, String> {
    let canonical = parse_canonical_value_type(type_name)?;
    let value = default_value_for_type(&canonical)?;
    Ok(serde_json::to_string(&value).unwrap_or_else(|_| "null".into()))
}

pub fn parse_graph_vars(raw: Option<&str>) -> Vec<GraphVariableDef> {
    parse_graph_vars_detailed(raw).variables
}

fn serialize_variable(variable: &GraphVariableDef) -> Value {
    let id = variable.id.clone().unwrap_or_default();
    if variable.is_queue() {
        let queue_type = match variable.language.as_deref() {
            Some("rust") => match variable.declared_type.as_deref() {
                Some(inner) if inner.trim().starts_with("queue") => inner.trim().to_string(),
                Some(inner) if !inner.trim().is_empty() => format!("queue<{}>", inner.trim()),
                _ => variable.data_type.clone(),
            },
            _ => variable.data_type.clone(),
        };
        let mut object = Map::new();
        object.insert("id".into(), json!(id));
        object.insert("name".into(), json!(variable.name));
        object.insert("type".into(), json!(queue_type));
        if let Some(language) = variable.language.as_deref() {
            object.insert("language".into(), json!(language));
        }
        object.insert(
            "initializer".into(),
            json!({
                "kind": "queue",
                "capacity": variable.capacity.unwrap_or(DEFAULT_QUEUE_CAPACITY),
                "onFull": variable.on_full.clone().unwrap_or_else(|| DEFAULT_QUEUE_ON_FULL.into()),
            }),
        );
        return Value::Object(object);
    }
    let value = variable.initial_value.clone().unwrap_or(Value::Null);
    match variable.language.as_deref() {
        Some("python") => json!({
            "id": id,
            "name": variable.name,
            "language": "python",
            "initializer": { "kind": "value", "value": value },
        }),
        Some("rust") => json!({
            "id": id,
            "name": variable.name,
            "language": "rust",
            "type": variable.declared_type.clone().unwrap_or_else(|| variable.data_type.clone()),
            "initializer": { "kind": "value", "value": value },
        }),
        _ => json!({
            "id": id,
            "name": variable.name,
            "type": variable.data_type,
            "initializer": { "kind": "value", "value": value },
        }),
    }
}

pub fn serialize_graph_vars(variables: &[GraphVariableDef]) -> String {
    let document = json!({
        "version": 1,
        "variables": variables.iter().map(serialize_variable).collect::<Vec<_>>(),
    });
    format!(
        "{}\n",
        serde_json::to_string_pretty(&document).unwrap_or_default()
    )
}

pub fn validate_graph_variable_name(
    variables: &[GraphVariableDef],
    name: &str,
    exclude_id: Option<&str>,
) -> Option<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Some("Variable name is required.".into());
    }
    if variables
        .iter()
        .any(|variable| variable.id.as_deref() != exclude_id && variable.name == trimmed)
    {
        return Some(format!(
            "A graph variable named '{trimmed}' already exists."
        ));
    }
    None
}

pub fn validate_graph_variable_capacity(capacity: i64) -> Option<String> {
    if capacity < 1 {
        return Some("Queue capacity must be a positive integer.".into());
    }
    None
}

pub fn variable_category_label(variable: &GraphVariableDef) -> &'static str {
    match variable.language.as_deref() {
        Some("python") => "Python",
        Some("rust") => "Rust",
        _ => "Language agnostic",
    }
}

pub fn variable_type_label(variable: &GraphVariableDef) -> String {
    if variable.language.as_deref() == Some("rust")
        && let Some(declared) = variable.declared_type.as_deref()
    {
        return format!("{declared} ({})", variable.data_type);
    }
    variable.data_type.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_variables_fixture_shape() {
        let raw = r#"{
          "version": 1,
          "variables": [
            {"id":"v-count","name":"count","type":"int","initializer":{"kind":"value","value":0}},
            {"id":"v-py","name":"py_state","language":"python","initializer":{"kind":"value","value":{"items":[1,2]}}},
            {"id":"v-rs","name":"rs_state","language":"rust","type":"i32","initializer":{"kind":"value","value":7}}
          ]
        }"#;
        let parsed = parse_graph_vars_detailed(Some(raw));
        assert!(parsed.issues.is_empty(), "{:?}", parsed.issues);
        assert_eq!(parsed.variables.len(), 3);
        assert_eq!(parsed.variables[0].data_type, "int");
        assert_eq!(parsed.variables[1].data_type, "map<string, list<int>>");
        assert_eq!(parsed.variables[2].data_type, "int");
        assert_eq!(parsed.variables[2].declared_type.as_deref(), Some("i32"));
        let serialized = serialize_graph_vars(&parsed.variables);
        let reparsed = parse_graph_vars_detailed(Some(&serialized));
        assert!(reparsed.issues.is_empty(), "{:?}", reparsed.issues);
        assert_eq!(reparsed.variables, parsed.variables);
    }

    #[test]
    fn queue_defaults_and_validation() {
        let parsed = parse_graph_vars_detailed(Some(
            r#"{"version":1,"variables":[{"id":"q","name":"q","type":"queue<Value>"}]}"#,
        ));
        assert!(parsed.issues.is_empty(), "{:?}", parsed.issues);
        assert_eq!(parsed.variables[0].kind.as_deref(), Some("queue"));
        assert_eq!(parsed.variables[0].data_type, "queue<Value>");
        assert_eq!(parsed.variables[0].language, None);
        assert_eq!(parsed.variables[0].capacity, Some(64));
        assert_eq!(parsed.variables[0].on_full.as_deref(), Some("error"));
        assert!(validate_graph_variable_name(&parsed.variables, "q", None).is_some());
        assert!(validate_graph_variable_capacity(0).is_some());

        // Old bare queue and wait policy are rejected with replacement hints.
        let bare = parse_graph_vars_detailed(Some(
            r#"{"version":1,"variables":[{"id":"q","name":"q","type":"queue"}]}"#,
        ));
        assert!(!bare.issues.is_empty());
        assert!(
            bare.issues[0].message.contains("queue<T>"),
            "{:?}",
            bare.issues
        );
        let wait = parse_graph_vars_detailed(Some(
            r#"{"version":1,"variables":[{"id":"q","name":"q","type":"queue<Value>","initializer":{"kind":"queue","capacity":8,"onFull":"wait"}}]}"#,
        ));
        assert!(
            wait.issues
                .iter()
                .any(|issue| issue.message.contains("wait")),
            "{:?}",
            wait.issues
        );
        for removed in ["callable", "job"] {
            let parsed = parse_graph_vars_detailed(Some(&format!(
                r#"{{"version":1,"variables":[{{"id":"v","name":"v","type":"{removed}"}}]}}"#
            )));
            assert!(!parsed.issues.is_empty(), "{removed} should be rejected");
        }
    }

    #[test]
    fn parses_typed_queue_variants_preserving_language_and_element() {
        let raw = r#"{
          "version": 1,
          "variables": [
            {"id":"a","name":"neutral","type":"queue<JobRequest>"},
            {"id":"b","name":"pyq","language":"python","type":"queue<Value>","initializer":{"kind":"queue","capacity":16,"onFull":"error"}},
            {"id":"c","name":"rsq","language":"rust","type":"queue<i32>","initializer":{"kind":"queue","capacity":4}},
            {"id":"d","name":"rsitems","language":"rust","type":"queue<Vec<String>>"}
          ]
        }"#;
        let parsed = parse_graph_vars_detailed(Some(raw));
        assert!(parsed.issues.is_empty(), "{:?}", parsed.issues);
        assert_eq!(parsed.variables.len(), 4);
        let neutral = &parsed.variables[0];
        assert_eq!(neutral.data_type, "queue<JobRequest>");
        assert_eq!(neutral.queue_element_type(), Some("JobRequest"));
        assert_eq!(neutral.language, None);
        assert_eq!(neutral.capacity, Some(64));
        let pyq = &parsed.variables[1];
        assert_eq!(pyq.data_type, "queue<Value>");
        assert_eq!(pyq.language.as_deref(), Some("python"));
        assert_eq!(pyq.capacity, Some(16));
        let rsq = &parsed.variables[2];
        assert_eq!(rsq.data_type, "queue<int>");
        assert_eq!(rsq.language.as_deref(), Some("rust"));
        assert_eq!(rsq.declared_type.as_deref(), Some("i32"));
        assert_eq!(rsq.capacity, Some(4));
        let rsitems = &parsed.variables[3];
        assert_eq!(rsitems.data_type, "queue<list<string>>");
        assert_eq!(rsitems.declared_type.as_deref(), Some("Vec<String>"));

        let serialized = serialize_graph_vars(&parsed.variables);
        let reparsed = parse_graph_vars_detailed(Some(&serialized));
        assert!(reparsed.issues.is_empty(), "{:?}", reparsed.issues);
        assert_eq!(reparsed.variables, parsed.variables);
        let serialized_json: Value = serde_json::from_str(&serialized).unwrap();
        assert_eq!(serialized_json["variables"][0]["type"], "queue<JobRequest>");
        assert_eq!(serialized_json["variables"][1]["type"], "queue<Value>");
        assert_eq!(serialized_json["variables"][1]["language"], "python");
        assert_eq!(serialized_json["variables"][2]["type"], "queue<i32>");
        assert_eq!(
            serialized_json["variables"][3]["type"],
            "queue<Vec<String>>"
        );

        // Python requires queue<Value>; malformed/unsupported queue types fail.
        for bad in [
            r#"{"version":1,"variables":[{"id":"q","name":"q","language":"python","type":"queue<int>"}]}"#,
            r#"{"version":1,"variables":[{"id":"q","name":"q","language":"rust","type":"queue<Nope>"}]}"#,
            r#"{"version":1,"variables":[{"id":"q","name":"q","type":"queue<callable>"}]}"#,
            r#"{"version":1,"variables":[{"id":"q","name":"q","type":"queue<>"}]}"#,
        ] {
            let parsed = parse_graph_vars_detailed(Some(bad));
            assert!(!parsed.issues.is_empty(), "{bad} should fail");
        }
    }

    #[test]
    fn rust_type_parser_maps_supported_types() {
        assert_eq!(parse_rust_variable_type("&str").unwrap(), "string");
        assert_eq!(parse_rust_variable_type("Vec<u8>").unwrap(), "bytes");
        assert_eq!(
            parse_rust_variable_type("HashMap<String, i32>").unwrap(),
            "map<string, int>"
        );
        assert!(parse_rust_variable_type("Widget").is_err());
    }

    #[test]
    fn parses_python_literals_and_variable_values() {
        assert_eq!(parse_python_literal("None").unwrap(), Value::Null);
        assert_eq!(parse_python_literal("True").unwrap(), json!(true));
        assert_eq!(parse_python_literal("-42").unwrap(), json!(-42));
        assert_eq!(parse_python_literal("1.5").unwrap(), json!(1.5));
        assert_eq!(parse_python_literal("0x10").unwrap(), json!(16));
        assert_eq!(
            parse_python_literal("'hi\\n'").unwrap(),
            Value::String("hi\n".into())
        );
        assert_eq!(
            parse_python_literal("[1, True, \"x\",]").unwrap(),
            json!([1, true, "x"])
        );
        assert_eq!(
            parse_python_literal("{'a': [1, 2], \"b\": None}").unwrap(),
            json!({"a": [1, 2], "b": null})
        );
        assert_eq!(parse_python_literal("(7)").unwrap(), json!(7));
        assert!(parse_python_literal("").is_err());
        assert!(parse_python_literal("'unterminated").is_err());
        assert!(parse_python_literal("{1: 2}").is_err());

        let (ty, value) = parse_python_variable_value("[1, 2]").unwrap();
        assert_eq!(ty, "list<int>");
        assert_eq!(value, json!([1, 2]));
        assert!(parse_python_variable_value("").is_err());
    }

    #[test]
    fn validates_json_initial_values_for_types() {
        assert_eq!(parse_json_variable_value("42").unwrap(), json!(42));
        assert!(parse_json_variable_value("not json").is_err());
        assert!(parse_json_variable_value("").is_err());
        assert!(variable_value_error(&json!(42), "int").is_none());
        assert!(variable_value_error(&json!("42"), "int").is_some());
        assert!(variable_value_error(&json!([1, 2]), "list<int>").is_none());
        assert!(variable_value_error(&json!([1, "x"]), "list<int>").is_some());
        assert_eq!(variable_default_text("int").unwrap(), "0");
        assert_eq!(variable_default_text("string").unwrap(), "\"\"");
        assert_eq!(variable_default_text("list<int>").unwrap(), "[]");
    }

    #[test]
    fn canonical_value_type_replaces_any() {
        assert_eq!(parse_canonical_value_type("Value").unwrap(), "Value");
        assert_eq!(
            parse_canonical_value_type("list<Value>").unwrap(),
            "list<Value>"
        );
        assert_eq!(
            parse_canonical_value_type("map<string, Value>").unwrap(),
            "map<string, Value>"
        );
        assert_eq!(parse_canonical_value_type("list").unwrap(), "list<Value>");
        assert_eq!(
            parse_canonical_value_type("map").unwrap(),
            "map<string, Value>"
        );
        assert_eq!(parse_rust_variable_type("SaberValue").unwrap(), "Value");
        assert_eq!(parse_rust_variable_type("Value").unwrap(), "Value");
        assert_eq!(default_value_for_type("Value").unwrap(), Value::Null);
        assert_eq!(
            coerce_value_for_type(&json!({"a": [1]}), "Value").unwrap(),
            json!({"a": [1]})
        );
        assert_eq!(infer_python_value_type(&Value::Null), "Value");
        assert_eq!(infer_python_value_type(&json!([1, "x"])), "list<Value>");
        assert_eq!(
            infer_python_value_type(&json!({"a": 1, "b": "x"})),
            "map<string, Value>"
        );
        assert!(parse_canonical_value_type("any").is_err());
    }
}
