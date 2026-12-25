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
    Any,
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
            Self::Any => "any".into(),
            Self::List(inner) => format!("list<{}>", inner.format()),
            Self::Map(inner) => format!("map<string, {}>", inner.format()),
        }
    }
}

fn split_top_level<'a>(text: &'a str, separator: char) -> Option<(&'a str, &'a str)> {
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
    match text {
        "bool" => return Ok(CanonicalValueType::Bool),
        "int" => return Ok(CanonicalValueType::Int),
        "float" => return Ok(CanonicalValueType::Float),
        "string" => return Ok(CanonicalValueType::String),
        "bytes" => return Ok(CanonicalValueType::Bytes),
        "any" => return Ok(CanonicalValueType::Any),
        "queue" | "callable" | "job" => {
            return Err(format!(
                "type '{text}' is a resource type; use 'queue' only for queue variables"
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
        return Ok(CanonicalValueType::List(Box::new(CanonicalValueType::Any)));
    }
    if text == "map" {
        return Ok(CanonicalValueType::Map(Box::new(CanonicalValueType::Any)));
    }
    Err(format!("unsupported type '{text}'"))
}

pub fn parse_canonical_value_type(text: &str) -> Result<String, String> {
    parse_canonical_type_inner(text).map(|parsed| parsed.format())
}

pub fn infer_python_value_type(value: &Value) -> String {
    match value {
        Value::Null => "any".into(),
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
                return "list<any>".into();
            }
            let types: std::collections::HashSet<String> = items
                .iter()
                .map(|item| infer_python_value_type(item))
                .collect();
            if types.len() == 1 {
                let item_type = types.into_iter().next().unwrap();
                if item_type != "any" {
                    return format!("list<{item_type}>");
                }
            }
            "list<any>".into()
        }
        Value::Object(entries) => {
            if entries.is_empty() {
                return "map<string, any>".into();
            }
            let types: std::collections::HashSet<String> = entries
                .values()
                .map(|value| infer_python_value_type(value))
                .collect();
            if types.len() == 1 {
                let value_type = types.into_iter().next().unwrap();
                if value_type != "any" {
                    return format!("map<string, {value_type}>");
                }
            }
            "map<string, any>".into()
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
            "any" | "SaberValue" => "any".to_string(),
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
        "any" => Value::Null,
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
        CanonicalValueType::Any => Ok(value.clone()),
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
        if language.is_none() && raw_type.and_then(Value::as_str) == Some("queue") {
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
            let mut on_full = DEFAULT_QUEUE_ON_FULL.to_string();
            if let Some(raw_on_full) = initializer.get("onFull") {
                match raw_on_full.as_str() {
                    Some("error") | Some("wait") => {
                        on_full = raw_on_full.as_str().unwrap().to_string();
                    }
                    _ => push_issue(
                        &mut issues,
                        "vars-on-full",
                        format!("variable '{name}' onFull must be one of: error, wait"),
                    ),
                }
            }
            seen_ids.insert(id.to_string());
            seen_names.insert(name.to_string());
            result.push(GraphVariableDef {
                id: Some(id.into()),
                name: name.into(),
                data_type: "queue".into(),
                scope: Some("agnostic".into()),
                language: None,
                declared_type: None,
                kind: Some("queue".into()),
                capacity: Some(capacity),
                on_full: Some(on_full),
                initial_value: Some(Value::Null),
            });
            continue;
        }
        let raw_value = initializer.get("value").cloned();
        if language == Some("python") {
            if let Some(raw_type) = raw_type {
                if !raw_type.is_string() {
                    push_issue(
                        &mut issues,
                        "vars-type",
                        format!("variable '{name}' type must be a string"),
                    );
                    continue;
                }
            }
            let value = raw_value.clone().unwrap_or(Value::Null);
            let inferred = infer_python_value_type(&value);
            if let Some(raw_type) = raw_type.and_then(Value::as_str) {
                let trimmed = raw_type.trim();
                if !trimmed.is_empty() && trimmed != "any" && trimmed != inferred {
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

pub fn parse_graph_vars(raw: Option<&str>) -> Vec<GraphVariableDef> {
    parse_graph_vars_detailed(raw).variables
}

fn serialize_variable(variable: &GraphVariableDef) -> Value {
    let id = variable.id.clone().unwrap_or_default();
    if variable.kind.as_deref() == Some("queue") {
        return json!({
            "id": id,
            "name": variable.name,
            "type": "queue",
            "initializer": {
                "kind": "queue",
                "capacity": variable.capacity.unwrap_or(DEFAULT_QUEUE_CAPACITY),
                "onFull": variable.on_full.clone().unwrap_or_else(|| DEFAULT_QUEUE_ON_FULL.into()),
            },
        });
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
    if variable.language.as_deref() == Some("rust") {
        if let Some(declared) = variable.declared_type.as_deref() {
            return format!("{declared} ({})", variable.data_type);
        }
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
            r#"{"version":1,"variables":[{"id":"q","name":"q","type":"queue"}]}"#,
        ));
        assert!(parsed.issues.is_empty(), "{:?}", parsed.issues);
        assert_eq!(parsed.variables[0].kind.as_deref(), Some("queue"));
        assert_eq!(parsed.variables[0].capacity, Some(64));
        assert_eq!(parsed.variables[0].on_full.as_deref(), Some("error"));
        assert!(validate_graph_variable_name(&parsed.variables, "q", None).is_some());
        assert!(validate_graph_variable_capacity(0).is_some());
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
}
