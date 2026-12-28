//! New node scaffolding and validation, ported from `src/lib/scaffold.ts`.

use crate::catalog::nominal::{CType, CatalogTypeRegistry};
use crate::catalog::{
    escapes_root, normalize_error_pin_type, normalize_relative_path, parent_directory,
    resolve_relative, validate_invocation_for_node,
};
use crate::graph_vars::{
    coerce_value_for_type, default_value_for_type, parse_canonical_value_type,
};
use crate::model::{ExecSpec, FileKind, NodeInvocation, NodeKind, NominalTypeDecl, ProjectModel};
use crate::tests_file::{ensure_tests_node_entry, tests_path_for_catalog};
use serde_json::{Map, Value, json};

const RESERVED_NODE_NAMES: &[&str] = &["start", "branch", "return", "literal", "fork", "join"];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PinInput {
    pub name: String,
    pub data_type: String,
    pub mock: Option<Value>,
    /// Explicit value class metadata (`valueClass`). `None` omits the field.
    pub value_class: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreateBaseNodeInput {
    pub name: String,
    pub language: String,
    pub script_file: String,
    pub language_version: String,
    pub exec_in: u8,
    pub exec_out: u8,
    pub inputs: Vec<PinInput>,
    pub outputs: Vec<PinInput>,
    pub error_enabled: bool,
    pub error_name: String,
    pub error_type: String,
    pub is_abstract: bool,
    pub comment: String,
    pub invocation: NodeInvocation,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PreparedNodeScaffold {
    pub node_name: String,
    pub directory: String,
    pub language: String,
    pub script_file: String,
    pub script_path: String,
    pub catalog_path: String,
    pub tests_path: String,
    pub script_content: String,
    pub tests_content: String,
    pub metadata: Value,
    pub fragment_path: Option<String>,
    pub fragment_content: Option<String>,
    pub catalog_content: Option<String>,
}

/// Legacy simple-node result retained for existing callers/tests.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreparedSimpleNode {
    pub node_name: String,
    pub directory: String,
    pub language: String,
    pub script_path: String,
    pub fragment_path: String,
    pub fragment_content: String,
    pub tests_path: String,
    pub script_content: String,
    pub tests_content: String,
}

pub fn canonical_mock_type(type_name: &str) -> Result<String, String> {
    let trimmed = type_name.trim();
    let mapped = match trimmed.to_ascii_lowercase().as_str() {
        "str" => "string",
        "boolean" => "bool",
        "int64" => "int",
        "float64" | "double" => "float",
        "object" | "none" | "nonetype" => "Value",
        _ => trimmed,
    };
    parse_canonical_value_type(mapped)
}

pub fn validate_mock_value(type_name: &str, value: &Value) -> Result<(), String> {
    let canonical = canonical_mock_type(type_name)?;
    coerce_value_for_type(value, &canonical)
        .map(|_| ())
        .map_err(|error| format!("mock value is invalid for type '{type_name}': {error}"))
}

pub fn parse_mock_text(text: &str) -> Result<Option<Value>, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let value: Value = serde_json::from_str(trimmed)
        .map_err(|error| format!("Mock value must be valid JSON: {error}"))?;
    Ok(Some(value))
}

pub fn resolve_abstract_mock(type_name: &str, mock: Option<&Value>) -> Result<Value, String> {
    let canonical = canonical_mock_type(type_name)?;
    match mock {
        Some(value) => coerce_value_for_type(value, &canonical),
        None => default_value_for_type(&canonical),
    }
}

pub fn default_script_file_name(name: &str, language: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    match language {
        "rust" => format!("{trimmed}.rs"),
        _ => format!("{trimmed}.py"),
    }
}

pub fn default_language_version(language: &str) -> &'static str {
    match language {
        "rust" => "1.85",
        _ => "3.14",
    }
}

pub fn script_extension(language: &str) -> &'static str {
    match language {
        "rust" => ".rs",
        _ => ".py",
    }
}

pub fn is_node_identifier(value: &str) -> bool {
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

pub fn is_language_keyword(language: &str, name: &str) -> bool {
    match language {
        "rust" => matches!(
            name,
            "as" | "break"
                | "const"
                | "continue"
                | "crate"
                | "else"
                | "enum"
                | "extern"
                | "false"
                | "fn"
                | "for"
                | "if"
                | "impl"
                | "in"
                | "let"
                | "loop"
                | "match"
                | "mod"
                | "move"
                | "mut"
                | "pub"
                | "ref"
                | "return"
                | "self"
                | "Self"
                | "static"
                | "struct"
                | "super"
                | "trait"
                | "true"
                | "type"
                | "unsafe"
                | "use"
                | "where"
                | "while"
                | "async"
                | "await"
                | "dyn"
                | "abstract"
                | "become"
                | "box"
                | "do"
                | "final"
                | "macro"
                | "override"
                | "priv"
                | "typeof"
                | "unsized"
                | "virtual"
                | "yield"
                | "try"
                | "union"
                | "gen"
        ),
        _ => matches!(
            name,
            "False"
                | "None"
                | "True"
                | "and"
                | "as"
                | "assert"
                | "async"
                | "await"
                | "break"
                | "class"
                | "continue"
                | "def"
                | "del"
                | "elif"
                | "else"
                | "except"
                | "finally"
                | "for"
                | "from"
                | "global"
                | "if"
                | "import"
                | "in"
                | "is"
                | "lambda"
                | "nonlocal"
                | "not"
                | "or"
                | "pass"
                | "raise"
                | "return"
                | "try"
                | "while"
                | "with"
                | "yield"
        ),
    }
}

#[derive(Clone, Debug)]
struct ParsedPinType {
    ctype: CType,
    registry: Option<CatalogTypeRegistry>,
}

impl ParsedPinType {
    fn expanded(&self) -> CType {
        match &self.registry {
            Some(registry) => registry.expand_aliases(&self.ctype),
            None => self.ctype.clone(),
        }
    }
}

struct PinTypeParser<'a> {
    text: &'a str,
    pos: usize,
    type_params: &'a [String],
    registry: Option<&'a CatalogTypeRegistry>,
}

impl<'a> PinTypeParser<'a> {
    fn new(
        text: &'a str,
        type_params: &'a [String],
        registry: Option<&'a CatalogTypeRegistry>,
    ) -> Self {
        Self {
            text,
            pos: 0,
            type_params,
            registry,
        }
    }

    fn error<T>(&self, message: impl AsRef<str>) -> Result<T, String> {
        Err(format!(
            "Invalid type '{}': {}",
            self.text,
            message.as_ref()
        ))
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

    fn peek_char(&mut self) -> Option<char> {
        self.skip_ws();
        self.text[self.pos..].chars().next()
    }

    fn expect(&mut self, expected: char) -> Result<(), String> {
        if self.peek_char() == Some(expected) {
            self.pos += expected.len_utf8();
            Ok(())
        } else {
            self.error(format!(
                "expected '{expected}' at position {}",
                self.pos + 1
            ))
        }
    }

    fn identifier(&mut self) -> String {
        self.skip_ws();
        let mut end = self.pos;
        for ch in self.text[self.pos..].chars() {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                end += ch.len_utf8();
            } else {
                break;
            }
        }
        let name = self.text[self.pos..end].to_string();
        self.pos = end;
        name
    }

    fn parse_arguments(&mut self, depth: usize) -> Result<Vec<CType>, String> {
        if self.peek_char() != Some('<') {
            return Ok(Vec::new());
        }
        self.expect('<')?;
        let mut args = Vec::new();
        if self.peek_char() == Some('>') {
            self.expect('>')?;
            return Ok(args);
        }
        loop {
            let arg = self.parse_type(depth + 1)?;
            if arg.contains_resource() {
                return self
                    .error("resource types cannot be nested in list, map, or generic arguments");
            }
            args.push(arg);
            match self.peek_char() {
                Some(',') => {
                    self.expect(',')?;
                }
                Some('>') => {
                    self.expect('>')?;
                    break;
                }
                _ => {
                    return self.error(format!("expected ',' or '>' at position {}", self.pos + 1));
                }
            }
        }
        Ok(args)
    }

    fn parse_type(&mut self, depth: usize) -> Result<CType, String> {
        if depth > 128 {
            return self.error("type nesting depth exceeds 128");
        }
        let name = self.identifier();
        if name.is_empty() {
            return self.error(format!("expected a type name at position {}", self.pos + 1));
        }
        if name == "any" {
            return self.error("any is retired; use Value instead");
        }
        match name.as_str() {
            "bool" => return Ok(CType::Bool),
            "int" => return Ok(CType::Int),
            "float" => return Ok(CType::Float),
            "string" => return Ok(CType::String),
            "bytes" => return Ok(CType::Bytes),
            "Value" => return Ok(CType::Value),
            "Error" => {
                if self.peek_char() == Some('<') {
                    return self.error("prelude type 'Error' takes no type arguments");
                }
                return Ok(CType::Nominal {
                    name: "Error".into(),
                    args: Vec::new(),
                });
            }
            "Result" => {
                if self.peek_char() != Some('<') {
                    return self.error("prelude type 'Result' expects 1 type argument: Result<T>");
                }
                let args = self.parse_arguments(depth)?;
                if args.len() != 1 {
                    return self.error("prelude type 'Result' expects 1 type argument");
                }
                return Ok(CType::Nominal {
                    name: "Result".into(),
                    args,
                });
            }
            "list" => {
                self.expect('<')?;
                let item = self.parse_type(depth + 1)?;
                if item.contains_resource() {
                    return self.error("resource types cannot be nested in list or map");
                }
                self.expect('>')?;
                return Ok(CType::List(Box::new(item)));
            }
            "map" => {
                self.expect('<')?;
                let key = self.parse_type(depth + 1)?;
                if key != CType::String {
                    return self.error("map keys must be 'string'");
                }
                self.expect(',')?;
                let value = self.parse_type(depth + 1)?;
                if value.contains_resource() {
                    return self.error("resource types cannot be nested in list or map");
                }
                self.expect('>')?;
                return Ok(CType::Map(Box::new(value)));
            }
            "queue" | "callable" | "job" => {
                if self.peek_char() == Some('<') {
                    return self.error(format!("resource type '{name}' takes no type arguments"));
                }
                return Ok(CType::Resource(name));
            }
            _ => {}
        }
        if self.type_params.iter().any(|param| param == &name) {
            if self.peek_char() == Some('<') {
                return self.error(format!(
                    "type parameter '{name}' cannot take type arguments"
                ));
            }
            return Ok(CType::Nominal {
                name,
                args: Vec::new(),
            });
        }
        let args = self.parse_arguments(depth)?;
        if let Some(registry) = self.registry {
            if let Some(arity) = registry.arity(&name) {
                if args.len() != arity {
                    if arity == 0 {
                        return self
                            .error(format!("nominal type '{name}' takes no type arguments"));
                    }
                    return self.error(format!(
                        "nominal type '{name}' expects {arity} type argument(s)"
                    ));
                }
                return Ok(CType::Nominal { name, args });
            }
            return self.error(format!(
                "unsupported type '{name}'; supported types are bool, int, float, string, bytes, Value, Error, Result<T>, list<T>, map<string, T>, {}",
                if self.type_params.is_empty() {
                    registry.names().join(", ")
                } else {
                    format!("{}, {}", self.type_params.join(", "), registry.names().join(", "))
                }
            ));
        }
        // Without catalog type declarations, accept PascalCase nominal names as
        // opaque/late-bound names; lowercase unknown names are rejected.
        let is_nominal = name
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_uppercase());
        if is_nominal {
            return Ok(CType::Nominal { name, args });
        }
        self.error(format!(
            "unsupported type '{name}'; supported types are bool, int, float, string, bytes, Value, Error, Result<T>, list<T>, map<string, T>, queue, callable, job, and nominal/type-parameter identifiers"
        ))
    }

    fn parse_all(&mut self) -> Result<CType, String> {
        self.skip_ws();
        let parsed = self.parse_type(0)?;
        self.skip_ws();
        if self.pos != self.text.len() {
            return self.error(format!(
                "unexpected trailing input at position {}",
                self.pos + 1
            ));
        }
        Ok(parsed)
    }
}

fn parse_pin_type_with_context(
    text: &str,
    type_params: &[String],
    types: Option<&[NominalTypeDecl]>,
) -> Result<ParsedPinType, String> {
    let registry = types.map(CatalogTypeRegistry::from_declarations);
    let ctype = {
        let mut parser = PinTypeParser::new(text, type_params, registry.as_ref());
        parser.parse_all()?
    };
    Ok(ParsedPinType { ctype, registry })
}

fn parse_pin_type(text: &str) -> Result<ParsedPinType, String> {
    parse_pin_type_with_context(text, &[], None)
}

fn rust_type_of_ctype(ty: &CType) -> Option<String> {
    let rust = match ty {
        CType::Bool => "bool".to_string(),
        CType::Int => "i64".to_string(),
        CType::Float => "f64".to_string(),
        CType::String => "String".to_string(),
        CType::Bytes => "Vec<u8>".to_string(),
        CType::Value => "SaberValue".to_string(),
        CType::List(item) => format!("Vec<{}>", rust_type_of_ctype(item)?),
        CType::Map(item) => format!("HashMap<String, {}>", rust_type_of_ctype(item)?),
        CType::Resource(_) => return None,
        CType::Nominal { .. } => "SaberValue".to_string(),
    };
    Some(rust)
}

fn rust_type_of(parsed: &ParsedPinType) -> Option<String> {
    rust_type_of_ctype(&parsed.expanded())
}

pub fn rust_type_for_pin_type(type_name: &str) -> Option<String> {
    rust_type_of(&parse_pin_type(type_name.trim()).ok()?)
}

/// Map a pin type to its Rust stub type using the node's type parameters and
/// catalog nominal declarations (aliases expand to concrete types; records,
/// enums, and prelude `Value`/`Result`/`Error` map to `SaberValue`).
pub fn rust_type_for_pin_type_in_context(
    type_name: &str,
    type_params: &[String],
    types: &[NominalTypeDecl],
) -> Option<String> {
    rust_type_of(&parse_pin_type_with_context(type_name.trim(), type_params, Some(types)).ok()?)
}

fn validate_parsed_pin_type(
    language: &str,
    type_name: &str,
    parsed: Result<ParsedPinType, String>,
) -> Option<String> {
    if language != "rust" {
        return None;
    }
    match parsed {
        Ok(parsed) if parsed.ctype.contains_resource() => Some(format!(
            "resource type '{}' is not allowed on script nodes",
            type_name.trim()
        )),
        Ok(_) => None,
        Err(error) => Some(error),
    }
}

/// Legacy context-free pin type validation for Rust script stubs. Accepts the
/// canonical types, `Value`, `Error`, `Result<T>`, containers, and opaque
/// PascalCase nominal/type-parameter identifiers (mapped to `SaberValue`).
pub fn validate_pin_type_for_language(language: &str, type_name: &str) -> Option<String> {
    validate_parsed_pin_type(language, type_name, parse_pin_type(type_name.trim()))
}

/// Context-aware Rust pin type validation. When catalog declarations are
/// supplied, nominal names must be declared (with matching arity) or be a
/// declared type parameter; aliases are accepted. Python stays permissive here
/// (stub annotations map unknown/nominal types to `object`).
pub fn validate_pin_type_for_language_in_context(
    language: &str,
    type_name: &str,
    type_params: &[String],
    types: &[NominalTypeDecl],
) -> Option<String> {
    validate_parsed_pin_type(
        language,
        type_name,
        parse_pin_type_with_context(type_name.trim(), type_params, Some(types)),
    )
}

/// Validate a pin type string against catalog type context. Returns the
/// canonical formatted type on success.
pub fn validate_pin_type(
    type_name: &str,
    type_params: &[String],
    types: &[NominalTypeDecl],
) -> Result<String, String> {
    let parsed = parse_pin_type_with_context(type_name.trim(), type_params, Some(types))?;
    Ok(parsed.expanded().format())
}

fn pin_type_contains_map(type_name: &str) -> bool {
    parse_pin_type(type_name.trim())
        .map(|parsed| type_contains_map(&parsed))
        .unwrap_or(false)
}

fn type_contains_map(parsed: &ParsedPinType) -> bool {
    fn contains(ty: &CType) -> bool {
        match ty {
            CType::Map(_) => true,
            CType::List(item) => contains(item),
            CType::Nominal { args, .. } => args.iter().any(contains),
            _ => false,
        }
    }
    contains(&parsed.expanded())
}

fn python_annotation_of_ctype(ty: &CType) -> Option<&'static str> {
    match ty {
        CType::Bool => Some("bool"),
        CType::Int => Some("int"),
        CType::Float => Some("float"),
        CType::String => Some("str"),
        CType::Bytes => Some("bytes"),
        CType::Value => Some("object"),
        CType::List(_) => Some("list"),
        CType::Map(_) => Some("dict"),
        CType::Nominal { name, .. } if name == "None" => Some("None"),
        CType::Nominal { .. } => Some("object"),
        CType::Resource(_) => None,
    }
}

fn python_type_annotation(type_name: &str) -> Option<&'static str> {
    let trimmed = type_name.trim();
    match trimmed.to_ascii_lowercase().as_str() {
        "int" | "int64" => return Some("int"),
        "float" | "float64" | "double" => return Some("float"),
        "bool" | "boolean" => return Some("bool"),
        "string" | "str" => return Some("str"),
        "bytes" => return Some("bytes"),
        "none" => return Some("None"),
        "value" => return Some("object"),
        _ => {}
    }
    let parsed = parse_pin_type(trimmed).ok()?;
    python_annotation_of_ctype(&parsed.expanded())
}

fn python_return_annotation(outputs: &[PinInput]) -> String {
    if outputs.is_empty() {
        " -> None".to_string()
    } else if outputs.len() == 1 {
        match python_type_annotation(&outputs[0].data_type) {
            Some(annotation) => format!(" -> {annotation}"),
            None => String::new(),
        }
    } else {
        let annotations = outputs
            .iter()
            .map(|pin| python_type_annotation(&pin.data_type))
            .collect::<Vec<_>>();
        if annotations.iter().all(Option::is_some) {
            let joined = annotations
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(", ");
            format!(" -> tuple[{joined}]")
        } else {
            String::new()
        }
    }
}

fn generate_python_script_stub(input: &CreateBaseNodeInput) -> String {
    let name = input.name.trim();
    let persistent = input.invocation == NodeInvocation::Persistent;
    let mut params = Vec::new();
    if persistent {
        params.push("inbox".to_string());
    }
    params.extend(input.inputs.iter().map(|pin| {
        let name = pin.name.trim();
        match python_type_annotation(&pin.data_type) {
            Some(annotation) => format!("{name}: {annotation}"),
            None => name.to_string(),
        }
    }));
    let params = params.join(", ");
    let return_annotation = python_return_annotation(&input.outputs);
    if persistent {
        format!(
            "def {name}({params}){return_annotation}:\n    \"\"\"TODO: implement the {name} node.\n\n    Persistent invocation: `inbox` is injected by the worker harness.\n    Use `inbox.recv()` (blocking), `inbox.try_recv()` (non-blocking), or\n    `inbox.set_wakeup(callback)`. Each message exposes `msg.op`, `msg.inputs`,\n    `msg.args`, `msg.reply(...)`, and `msg.fail(message)`.\n    \"\"\"\n    raise NotImplementedError(\"{name} is not implemented yet\")\n"
        )
    } else {
        format!(
            "def {name}({params}){return_annotation}:\n    \"\"\"TODO: implement the {name} node.\"\"\"\n    raise NotImplementedError(\"{name} is not implemented yet\")\n"
        )
    }
}

fn generate_rust_script_stub(input: &CreateBaseNodeInput) -> String {
    let name = input.name.trim();
    let persistent = input.invocation == NodeInvocation::Persistent;
    let mut params = Vec::new();
    if persistent {
        params.push("inbox: &mut Inbox".to_string());
    }
    params.extend(input.inputs.iter().map(|pin| {
        let rust = rust_type_for_pin_type(&pin.data_type).unwrap_or_else(|| "()".into());
        format!("{}: {rust}", pin.name.trim())
    }));
    let params = params.join(", ");
    let return_type = if input.outputs.len() == 1 {
        rust_type_for_pin_type(&input.outputs[0].data_type).unwrap_or_else(|| "()".into())
    } else if input.outputs.len() > 1 {
        let types = input
            .outputs
            .iter()
            .map(|pin| rust_type_for_pin_type(&pin.data_type).unwrap_or_else(|| "()".into()))
            .collect::<Vec<_>>();
        format!("({})", types.join(", "))
    } else {
        "()".to_string()
    };
    let uses_map = input
        .inputs
        .iter()
        .chain(input.outputs.iter())
        .any(|pin| pin_type_contains_map(&pin.data_type));
    let mut lines = Vec::new();
    if uses_map {
        lines.push("use std::collections::HashMap;".to_string());
        lines.push(String::new());
    }
    lines.push(format!("/// TODO: implement the {name} node."));
    if persistent {
        lines.push("///".into());
        lines.push(
            "/// Persistent invocation: `inbox` is injected by the worker harness.".to_string(),
        );
        lines.push(
            "/// Use `inbox.recv()`, `inbox.try_recv()`, or `inbox.set_wakeup(...)`;".to_string(),
        );
        lines.push(
            "/// each message exposes `msg.op`, `msg.inputs`, `msg.args`, `msg.reply(...)`,"
                .to_string(),
        );
        lines.push("/// and `msg.fail(...)`.".to_string());
    }
    lines.push(format!("pub fn {name}({params}) -> {return_type} {{"));
    lines.push(format!("    panic!(\"{name} is not implemented yet\")"));
    lines.push("}".to_string());
    lines.push(String::new());
    lines.join("\n")
}

fn python_literal(value: &Value) -> String {
    match value {
        Value::Null => "None".into(),
        Value::Bool(value) => {
            if *value {
                "True".into()
            } else {
                "False".into()
            }
        }
        Value::Number(number) => number.to_string(),
        Value::String(text) => format!("{:?}", text),
        Value::Array(items) => format!(
            "[{}]",
            items
                .iter()
                .map(python_literal)
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Value::Object(entries) => format!(
            "{{{}}}",
            entries
                .iter()
                .map(|(key, value)| format!(
                    "{}: {}",
                    python_literal(&Value::String(key.clone())),
                    python_literal(value)
                ))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

fn rust_value_literal(value: &Value) -> String {
    match value {
        Value::Null => "SaberValue::Null".into(),
        Value::Bool(value) => format!("SaberValue::Bool({value})"),
        Value::Number(number) => {
            if let Some(value) = number.as_i64() {
                format!("SaberValue::Int({value})")
            } else {
                let value = number.as_f64().unwrap_or(0.0);
                format!("SaberValue::Float({value:?})")
            }
        }
        Value::String(text) => format!("SaberValue::String({text:?}.to_string())"),
        Value::Array(items) => format!(
            "SaberValue::List(vec![{}])",
            items
                .iter()
                .map(rust_value_literal)
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Value::Object(entries) => format!(
            "SaberValue::Map(HashMap::from([{}]))",
            entries
                .iter()
                .map(|(key, value)| format!("({key:?}.to_string(), {})", rust_value_literal(value)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

fn rust_literal(type_name: &str, value: &Value) -> String {
    let canonical = canonical_mock_type(type_name).unwrap_or_else(|_| "Value".into());
    if canonical.starts_with("list<")
        && let Value::Array(items) = value
    {
        let inner = canonical
            .strip_prefix("list<")
            .and_then(|text| text.strip_suffix('>'))
            .unwrap_or("Value");
        return format!(
            "vec![{}]",
            items
                .iter()
                .map(|item| rust_literal(inner, item))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    if canonical.starts_with("map<")
        && let Value::Object(entries) = value
    {
        let inner = canonical
            .strip_prefix("map<")
            .and_then(|text| text.strip_suffix('>'))
            .and_then(|text| text.split_once(',').map(|(_, value)| value.trim()))
            .unwrap_or("Value");
        return format!(
            "HashMap::from([{}])",
            entries
                .iter()
                .map(|(key, item)| format!("({key:?}.to_string(), {})", rust_literal(inner, item)))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    match canonical.as_str() {
        "bool" => match value {
            Value::Bool(value) => value.to_string(),
            _ => "false".into(),
        },
        "int" => match value {
            Value::Number(number) => number
                .as_i64()
                .map(|value| format!("{value}i64"))
                .unwrap_or_else(|| "0i64".into()),
            _ => "0i64".into(),
        },
        "float" => match value {
            Value::Number(number) => {
                let value = number.as_f64().unwrap_or(0.0);
                format!("{value:?}f64")
            }
            _ => "0.0f64".into(),
        },
        "string" => match value {
            Value::String(text) => format!("{text:?}.to_string()"),
            _ => "String::new()".into(),
        },
        "bytes" => match value {
            Value::String(text) => format!("{text:?}.as_bytes().to_vec()"),
            Value::Array(items) => format!(
                "vec![{}]",
                items
                    .iter()
                    .map(|item| item.as_u64().unwrap_or(0).to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            _ => "Vec::new()".into(),
        },
        _ => rust_value_literal(value),
    }
}

fn generate_python_abstract_stub(input: &CreateBaseNodeInput) -> String {
    let name = input.name.trim();
    let params = input
        .inputs
        .iter()
        .map(|pin| {
            let name = pin.name.trim();
            match python_type_annotation(&pin.data_type) {
                Some(annotation) => format!("{name}: {annotation}"),
                None => name.to_string(),
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    let return_annotation = if input.outputs.is_empty() {
        " -> None".to_string()
    } else if input.outputs.len() == 1 {
        match python_type_annotation(&input.outputs[0].data_type) {
            Some(annotation) => format!(" -> {annotation}"),
            None => String::new(),
        }
    } else {
        let annotations = input
            .outputs
            .iter()
            .map(|pin| python_type_annotation(&pin.data_type))
            .collect::<Vec<_>>();
        if annotations.iter().all(Option::is_some) {
            let joined = annotations
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(", ");
            format!(" -> tuple[{joined}]")
        } else {
            String::new()
        }
    };
    let returns = input
        .outputs
        .iter()
        .map(|pin| {
            let value =
                resolve_abstract_mock(&pin.data_type, pin.mock.as_ref()).unwrap_or(Value::Null);
            python_literal(&value)
        })
        .collect::<Vec<_>>();
    let body = match returns.len() {
        0 => "return None".to_string(),
        1 => format!("return {}", returns[0]),
        _ => format!("return {}", returns.join(", ")),
    };
    format!(
        "def {name}({params}){return_annotation}:\n    \"\"\"Abstract node stub: replace with implementation.\"\"\"\n    {body}\n"
    )
}

fn generate_rust_abstract_stub(input: &CreateBaseNodeInput) -> String {
    let name = input.name.trim();
    let params = input
        .inputs
        .iter()
        .map(|pin| {
            let rust = rust_type_for_pin_type(&pin.data_type).unwrap_or_else(|| "()".into());
            format!("{}: {rust}", pin.name.trim())
        })
        .collect::<Vec<_>>()
        .join(", ");
    let return_type = if input.outputs.len() == 1 {
        rust_type_for_pin_type(&input.outputs[0].data_type).unwrap_or_else(|| "()".into())
    } else if input.outputs.len() > 1 {
        let types = input
            .outputs
            .iter()
            .map(|pin| rust_type_for_pin_type(&pin.data_type).unwrap_or_else(|| "()".into()))
            .collect::<Vec<_>>();
        format!("({})", types.join(", "))
    } else {
        "()".to_string()
    };
    let uses_map = input
        .inputs
        .iter()
        .chain(input.outputs.iter())
        .any(|pin| pin_type_contains_map(&pin.data_type))
        || input
            .outputs
            .iter()
            .any(|pin| pin.mock.as_ref().is_some_and(|value| value.is_object()));
    let mut lines = Vec::new();
    if uses_map {
        lines.push("use std::collections::HashMap;".to_string());
        lines.push(String::new());
    }
    lines.push("/// Abstract node stub: replace with implementation.".into());
    lines.push(format!("pub fn {name}({params}) -> {return_type} {{"));
    let values = input
        .outputs
        .iter()
        .map(|pin| {
            let value =
                resolve_abstract_mock(&pin.data_type, pin.mock.as_ref()).unwrap_or(Value::Null);
            rust_literal(&pin.data_type, &value)
        })
        .collect::<Vec<_>>();
    let body = match values.len() {
        0 => "()".to_string(),
        1 => values[0].clone(),
        _ => format!("({})", values.join(", ")),
    };
    lines.push(format!("    {body}"));
    lines.push("}".to_string());
    lines.push(String::new());
    lines.join("\n")
}

pub fn generate_base_script_stub(input: &CreateBaseNodeInput) -> String {
    if input.is_abstract {
        if input.language == "rust" {
            generate_rust_abstract_stub(input)
        } else {
            generate_python_abstract_stub(input)
        }
    } else if input.language == "rust" {
        generate_rust_script_stub(input)
    } else {
        generate_python_script_stub(input)
    }
}

pub fn generate_script_stub(name: &str, language: &str) -> String {
    let contract = simple_contract_input(name, language, default_language_version(language));
    generate_base_script_stub(&contract)
}

fn build_pin_metadata(pins: &[PinInput]) -> Value {
    Value::Array(
        pins.iter()
            .map(|pin| {
                let mut object = Map::new();
                object.insert("name".into(), json!(pin.name.trim()));
                object.insert("type".into(), json!(pin.data_type.trim()));
                if let Some(mock) = &pin.mock {
                    object.insert("mock".into(), mock.clone());
                }
                if let Some(value_class) = pin
                    .value_class
                    .as_deref()
                    .map(str::trim)
                    .filter(|class| !class.is_empty())
                {
                    object.insert("valueClass".into(), json!(value_class));
                }
                Value::Object(object)
            })
            .collect(),
    )
}

pub fn build_node_metadata(input: &CreateBaseNodeInput) -> Value {
    let mut metadata = Map::new();
    metadata.insert("kind".into(), json!("script"));
    metadata.insert(
        "language".into(),
        json!(if input.language.trim().is_empty() {
            "python"
        } else {
            input.language.trim()
        }),
    );
    metadata.insert(
        "languageVersion".into(),
        json!(input.language_version.trim()),
    );
    metadata.insert("script".into(), json!(input.script_file.trim()));
    metadata.insert(
        "exec".into(),
        json!({ "in": input.exec_in, "out": input.exec_out }),
    );
    metadata.insert("inputs".into(), build_pin_metadata(&input.inputs));
    metadata.insert("outputs".into(), build_pin_metadata(&input.outputs));
    if input.error_enabled {
        let error_type =
            normalize_error_pin_type(&input.error_type).unwrap_or_else(|_| "Error".to_string());
        metadata.insert(
            "error".into(),
            json!({
                "name": input.error_name.trim(),
                "type": error_type,
            }),
        );
    }
    if input.is_abstract {
        metadata.insert("abstract".into(), json!(true));
    }
    if input.invocation == NodeInvocation::Persistent {
        metadata.insert("invocation".into(), json!("persistent"));
    }
    if !input.comment.trim().is_empty() {
        metadata.insert("comment".into(), json!(input.comment.trim()));
    }
    Value::Object(metadata)
}

pub fn update_catalog_json(
    existing_text: Option<&str>,
    node_name: &str,
    metadata: &Value,
) -> Result<String, String> {
    let Some(existing_text) = existing_text else {
        let mut nodes = Map::new();
        nodes.insert(node_name.to_string(), metadata.clone());
        let mut document = Map::new();
        document.insert(
            "version".into(),
            json!(crate::catalog::CATALOG_SCHEMA_VERSION),
        );
        document.insert("nodes".into(), Value::Object(nodes));
        return Ok(format!(
            "{}\n",
            serde_json::to_string_pretty(&Value::Object(document)).unwrap_or_default()
        ));
    };
    let parsed: Value = serde_json::from_str(existing_text)
        .map_err(|error| format!("Existing .saber is not valid JSON: {error}"))?;
    let Some(catalog) = parsed.as_object() else {
        return Err("Existing catalog must be a JSON object.".into());
    };
    let Some(nodes) = catalog.get("nodes").and_then(Value::as_object) else {
        return Err("Existing catalog.nodes must be an object.".into());
    };
    if nodes.contains_key(node_name) {
        return Err(format!("Node '{node_name}' already exists in the catalog."));
    }
    let mut updated = catalog.clone();
    let mut updated_nodes = nodes.clone();
    updated_nodes.insert(node_name.to_string(), metadata.clone());
    updated.insert("nodes".into(), Value::Object(updated_nodes));
    Ok(format!(
        "{}\n",
        serde_json::to_string_pretty(&Value::Object(updated)).unwrap_or_default()
    ))
}

fn directory_exists(project: &ProjectModel, directory: &str) -> bool {
    directory.is_empty()
        || project
            .entries
            .iter()
            .any(|entry| entry.kind == FileKind::Dir && entry.relative_path == directory)
}

fn entry_exists(project: &ProjectModel, relative_path: &str) -> bool {
    project
        .entries
        .iter()
        .any(|entry| entry.relative_path == relative_path)
}

fn project_type_declarations(project: &ProjectModel) -> Vec<NominalTypeDecl> {
    let mut seen = std::collections::HashSet::new();
    let mut declarations = Vec::new();
    for node in &project.nodes {
        for declaration in &node.types {
            if seen.insert(declaration.name.clone()) {
                declarations.push(declaration.clone());
            }
        }
    }
    declarations
}

pub fn validate_base_node_input(
    project: &ProjectModel,
    directory: &str,
    input: &CreateBaseNodeInput,
) -> Vec<String> {
    let mut errors = Vec::new();
    if !directory_exists(project, directory) {
        errors.push(
            "The selected directory no longer exists in the project. Reload the project.".into(),
        );
    }

    let language = if input.language == "rust" {
        "rust"
    } else {
        "python"
    };
    if input.language != "python" && input.language != "rust" {
        errors.push("Language must be 'python' or 'rust'.".into());
    }
    let label = if language == "rust" { "Rust" } else { "Python" };

    let name = input.name.trim();
    if name.is_empty() {
        errors.push("Node name is required.".into());
    } else if !is_node_identifier(name) {
        errors.push(format!("Node name must be a valid {label} identifier."));
    } else if is_language_keyword(language, name) {
        errors.push(format!("Node name '{name}' is a {label} keyword."));
    } else if RESERVED_NODE_NAMES.contains(&name) {
        errors.push(format!(
            "Node name '{name}' is reserved for a built-in node."
        ));
    } else if project.nodes.iter().any(|node| node.name == name) {
        errors.push(format!(
            "A node named '{name}' already exists in the project."
        ));
    }

    let script_file = input.script_file.trim();
    let extension = script_extension(language);
    if script_file.is_empty() {
        errors.push("Script file name is required.".into());
    } else if script_file.contains('/')
        || script_file.contains('\\')
        || script_file == "."
        || script_file == ".."
    {
        errors.push("Script file must be a plain file name in the selected directory.".into());
    } else if !script_file.ends_with(extension) {
        errors.push(format!("Script file must end with '{extension}'."));
    } else {
        let script_path = normalize_relative_path(&resolve_relative(directory, script_file));
        if escapes_root(&script_path) {
            errors.push("Script file must stay inside the project root.".into());
        } else if project
            .entries
            .iter()
            .any(|entry| entry.kind == FileKind::File && entry.relative_path == script_path)
        {
            errors.push(format!("Script file '{script_path}' already exists."));
        }
    }

    if input.language_version.trim().is_empty() {
        errors.push("Language version is required.".into());
    }
    if input.exec_in > 1 {
        errors.push("Exec input count must be 0 or 1.".into());
    }
    if input.exec_out > 1 {
        errors.push("Exec output count must be 0 or 1.".into());
    }
    let exec = ExecSpec {
        exec_in: input.exec_in as usize,
        exec_out: input.exec_out as usize,
    };
    if let Err(error) =
        validate_invocation_for_node(input.invocation, NodeKind::Script, input.is_abstract, exec)
    {
        errors.push(format!("Invocation: {error}"));
    }
    let catalog_types = project_type_declarations(project);

    let mut input_names = std::collections::HashSet::new();
    for (index, pin) in input.inputs.iter().enumerate() {
        let pin_name = pin.name.trim();
        let prefix = format!("Input {}", index + 1);
        if pin_name.is_empty() {
            errors.push(format!("{prefix} name is required."));
        } else if input.invocation == NodeInvocation::Persistent && pin_name == "inbox" {
            errors.push(format!(
                "{prefix} name 'inbox' is reserved for the persistent invocation inbox parameter."
            ));
        } else if !is_node_identifier(pin_name) {
            errors.push(format!(
                "{prefix} name '{pin_name}' must be a valid {label} identifier."
            ));
        } else if is_language_keyword(language, pin_name) {
            errors.push(format!("{prefix} name '{pin_name}' is a {label} keyword."));
        } else if !input_names.insert(pin_name.to_string()) {
            errors.push(format!("{prefix} name '{pin_name}' is duplicated."));
        }
        let pin_type = pin.data_type.trim();
        if pin_type.is_empty() {
            errors.push(format!("{prefix} type is required."));
        } else if let Some(error) =
            validate_pin_type_for_language_in_context(language, pin_type, &[], &catalog_types)
        {
            errors.push(format!("{prefix} type: {error}"));
        }
    }

    let mut output_names = std::collections::HashSet::new();
    for (index, pin) in input.outputs.iter().enumerate() {
        let pin_name = pin.name.trim();
        let prefix = format!("Output {}", index + 1);
        if pin_name.is_empty() {
            errors.push(format!("{prefix} name is required."));
        } else if !output_names.insert(pin_name.to_string()) {
            errors.push(format!("{prefix} name '{pin_name}' is duplicated."));
        }
        let pin_type = pin.data_type.trim();
        if pin_type.is_empty() {
            errors.push(format!("{prefix} type is required."));
        } else if let Some(error) =
            validate_pin_type_for_language_in_context(language, pin_type, &[], &catalog_types)
        {
            errors.push(format!("{prefix} type: {error}"));
        }
    }

    if input.error_enabled {
        let error_name = input.error_name.trim();
        let error_type = input.error_type.trim();
        if error_name.is_empty() {
            errors.push("Error pin name is required.".into());
        }
        if error_type.is_empty() {
            errors.push("Error pin type is required.".into());
        } else if let Err(message) = normalize_error_pin_type(error_type) {
            errors.push(format!("Error pin type: {message}"));
        }
        if !error_name.is_empty() && output_names.contains(error_name) {
            errors.push(format!(
                "Error pin name '{error_name}' conflicts with an output pin name."
            ));
        }
        if input.exec_in + input.exec_out == 0 {
            errors.push("Error pins require at least one normal exec pin.".into());
        }
    }
    if input.is_abstract {
        for (index, pin) in input.outputs.iter().enumerate() {
            let prefix = format!("Output {}", index + 1);
            if let Some(mock) = &pin.mock {
                if let Err(error) = validate_mock_value(&pin.data_type, mock) {
                    errors.push(format!("{prefix}: {error}"));
                }
            } else if let Err(error) = resolve_abstract_mock(&pin.data_type, None) {
                errors.push(format!("{prefix} needs a mock value: {error}"));
            }
        }
    }
    errors
}

pub fn simple_contract_input(
    name: &str,
    language: &str,
    language_version: &str,
) -> CreateBaseNodeInput {
    CreateBaseNodeInput {
        name: name.trim().to_string(),
        language: language.to_string(),
        script_file: default_script_file_name(name, language),
        language_version: language_version.trim().to_string(),
        exec_in: 0,
        exec_out: 0,
        inputs: Vec::new(),
        outputs: Vec::new(),
        error_enabled: false,
        error_name: "error".into(),
        error_type: "Error".into(),
        is_abstract: false,
        comment: String::new(),
        invocation: NodeInvocation::Stateless,
    }
}

pub fn validate_simple_contract_node(
    project: &ProjectModel,
    directory: &str,
    name: &str,
    language: &str,
    language_version: &str,
) -> Vec<String> {
    let contract = simple_contract_input(name, language, language_version);
    let mut errors = validate_base_node_input(project, directory, &contract);
    let name = name.trim();
    if !name.is_empty()
        && is_node_identifier(name)
        && !is_language_keyword(language, name)
        && !RESERVED_NODE_NAMES.contains(&name)
    {
        let fragment_path =
            normalize_relative_path(&resolve_relative(directory, &format!("{name}.saber")));
        if escapes_root(&fragment_path) {
            errors.push("Fragment file must stay inside the project root.".into());
        } else if entry_exists(project, &fragment_path) {
            errors.push(format!("Fragment file '{fragment_path}' already exists."));
        }
    }
    errors
}

pub fn prepare_base_node(
    project: &ProjectModel,
    directory: &str,
    input: &CreateBaseNodeInput,
    existing_catalog_text: Option<&str>,
    existing_tests_text: Option<&str>,
) -> Result<PreparedNodeScaffold, String> {
    let errors = validate_base_node_input(project, directory, input);
    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    let node_name = input.name.trim().to_string();
    let language = if input.language == "rust" {
        "rust"
    } else {
        "python"
    };
    let script_file = input.script_file.trim().to_string();
    let normalized = CreateBaseNodeInput {
        name: node_name.clone(),
        language: language.to_string(),
        script_file: script_file.clone(),
        language_version: input.language_version.trim().to_string(),
        exec_in: input.exec_in,
        exec_out: input.exec_out,
        inputs: input
            .inputs
            .iter()
            .map(|pin| PinInput {
                name: pin.name.trim().to_string(),
                data_type: pin.data_type.trim().to_string(),
                mock: pin.mock.clone(),
                value_class: pin.value_class.clone(),
            })
            .collect(),
        outputs: input
            .outputs
            .iter()
            .map(|pin| PinInput {
                name: pin.name.trim().to_string(),
                data_type: pin.data_type.trim().to_string(),
                mock: pin.mock.clone(),
                value_class: pin.value_class.clone(),
            })
            .collect(),
        error_enabled: input.error_enabled,
        error_name: input.error_name.trim().to_string(),
        error_type: normalize_error_pin_type(&input.error_type)
            .unwrap_or_else(|_| "Error".to_string()),
        is_abstract: input.is_abstract,
        comment: input.comment.trim().to_string(),
        invocation: input.invocation,
    };
    let mut normalized = normalized;
    if normalized.is_abstract {
        for pin in &mut normalized.outputs {
            if pin.mock.is_none() {
                pin.mock = Some(resolve_abstract_mock(&pin.data_type, None)?);
            }
        }
    }
    let metadata = build_node_metadata(&normalized);
    let catalog_path = catalog_path_for_directory(directory);
    let catalog_content = update_catalog_json(existing_catalog_text, &node_name, &metadata)?;
    let tests_path = tests_path_for_catalog(&catalog_path);
    let tests_content = ensure_tests_node_entry(existing_tests_text, &node_name)?;
    let script_path = normalize_relative_path(&resolve_relative(directory, &script_file));
    let script_content = generate_base_script_stub(&normalized);
    Ok(PreparedNodeScaffold {
        node_name,
        directory: directory.to_string(),
        language: language.to_string(),
        script_file,
        script_path,
        catalog_path,
        tests_path,
        script_content,
        tests_content,
        metadata,
        fragment_path: None,
        fragment_content: None,
        catalog_content: Some(catalog_content),
    })
}

pub fn prepare_simple_contract_node(
    project: &ProjectModel,
    directory: &str,
    name: &str,
    language: &str,
    language_version: &str,
    existing_tests_text: Option<&str>,
) -> Result<PreparedNodeScaffold, String> {
    let errors =
        validate_simple_contract_node(project, directory, name, language, language_version);
    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    let contract = simple_contract_input(name, language, language_version);
    let node_name = contract.name.clone();
    let lang = if language == "rust" { "rust" } else { "python" };
    let script_file = contract.script_file.clone();
    let script_path = normalize_relative_path(&resolve_relative(directory, &script_file));
    let catalog_path = catalog_path_for_directory(directory);
    let fragment_path =
        normalize_relative_path(&resolve_relative(directory, &format!("{node_name}.saber")));
    let metadata = build_node_metadata(&contract);
    let fragment_content = update_catalog_json(None, &node_name, &metadata)?;
    let tests_path = tests_path_for_catalog(&catalog_path);
    let tests_content = ensure_tests_node_entry(existing_tests_text, &node_name)?;
    let script_content = generate_base_script_stub(&contract);
    Ok(PreparedNodeScaffold {
        node_name,
        directory: directory.to_string(),
        language: lang.to_string(),
        script_file,
        script_path,
        catalog_path,
        tests_path,
        script_content,
        tests_content,
        metadata,
        fragment_path: Some(fragment_path),
        fragment_content: Some(fragment_content),
        catalog_content: None,
    })
}

pub fn prepare_simple_node(
    project: &ProjectModel,
    directory: &str,
    name: &str,
    language: &str,
    existing_tests_text: Option<&str>,
) -> Result<PreparedSimpleNode, String> {
    let lang = if language == "rust" { "rust" } else { "python" };
    let prepared = prepare_simple_contract_node(
        project,
        directory,
        name,
        lang,
        default_language_version(lang),
        existing_tests_text,
    )?;
    Ok(PreparedSimpleNode {
        node_name: prepared.node_name,
        directory: prepared.directory,
        language: prepared.language,
        script_path: prepared.script_path,
        fragment_path: prepared.fragment_path.unwrap_or_default(),
        fragment_content: prepared.fragment_content.unwrap_or_default(),
        tests_path: prepared.tests_path,
        script_content: prepared.script_content,
        tests_content: prepared.tests_content,
    })
}

/// Validate a simple node by name only (retained for callers that don't pass a version).
pub fn validate_simple_node(
    project: &ProjectModel,
    directory: &str,
    name: &str,
    language: &str,
) -> Vec<String> {
    validate_simple_contract_node(
        project,
        directory,
        name,
        language,
        default_language_version(language),
    )
}

pub fn catalog_path_for_directory(directory: &str) -> String {
    if directory.is_empty() {
        ".saber".to_string()
    } else {
        format!("{directory}/.saber")
    }
}

/// Validate a new script node whose source directory is the parent directory of
/// an existing file (helper for UI defaults).
pub fn directory_for_relative_path(relative_path: &str) -> String {
    parent_directory(relative_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{FileEntry, FileKind};

    fn project(entries: &[(&str, FileKind)]) -> ProjectModel {
        ProjectModel {
            root: "/project".into(),
            entries: entries
                .iter()
                .map(|(path, kind)| FileEntry {
                    relative_path: path.to_string(),
                    name: path.rsplit('/').next().unwrap_or(path).to_string(),
                    kind: *kind,
                })
                .collect(),
            ..ProjectModel::default()
        }
    }

    fn base_contract(name: &str, language: &str) -> CreateBaseNodeInput {
        CreateBaseNodeInput {
            name: name.into(),
            language: language.into(),
            script_file: default_script_file_name(name, language),
            language_version: default_language_version(language).into(),
            exec_in: 1,
            exec_out: 1,
            inputs: vec![PinInput {
                name: "x".into(),
                data_type: "int".into(),
                mock: None,
                value_class: None,
            }],
            outputs: vec![PinInput {
                name: "result".into(),
                data_type: "int".into(),
                mock: None,
                value_class: None,
            }],
            error_enabled: false,
            error_name: "error".into(),
            error_type: "Error".into(),
            is_abstract: false,
            comment: String::new(),
            invocation: NodeInvocation::Stateless,
        }
    }

    #[test]
    fn generates_script_stubs_and_validates_simple_nodes() {
        let model = project(&[
            ("scripts", FileKind::Dir),
            ("scripts/taken.py", FileKind::File),
        ]);
        assert_eq!(default_script_file_name("add_one", "python"), "add_one.py");
        assert_eq!(default_script_file_name("add_one", "rust"), "add_one.rs");
        let stub = generate_script_stub("add_one", "python");
        assert!(stub.contains("def add_one() -> None:"));
        assert!(stub.contains("raise NotImplementedError"));
        assert!(validate_simple_node(&model, "scripts", "add_one", "python").is_empty());
        assert!(
            validate_simple_node(&model, "scripts", "taken", "python")
                .join(" ")
                .contains("already exists")
        );
        assert!(
            validate_simple_node(&model, "scripts", "start", "python")
                .join(" ")
                .contains("reserved")
        );
        assert!(
            validate_simple_node(&model, "scripts", "not-valid", "python")
                .join(" ")
                .contains("identifier")
        );
    }

    #[test]
    fn prepares_fragment_script_and_tests_entry() {
        let model = project(&[("scripts", FileKind::Dir)]);
        let prepared = prepare_simple_node(&model, "scripts", "add_one", "python", None).unwrap();
        assert_eq!(prepared.script_path, "scripts/add_one.py");
        assert_eq!(prepared.fragment_path, "scripts/add_one.saber");
        assert_eq!(prepared.tests_path, "scripts/.tests");
        assert!(prepared.fragment_content.contains("\"add_one\""));
        assert!(prepared.tests_content.contains("\"add_one\": []"));
        assert!(prepared.script_content.contains("def add_one"));
        let existing = r#"{"nodes":{"other":[]}}"#;
        let prepared =
            prepare_simple_node(&model, "scripts", "add_two", "python", Some(existing)).unwrap();
        assert!(prepared.tests_content.contains("\"other\""));
        assert!(prepared.tests_content.contains("\"add_two\": []"));
    }

    #[test]
    fn prepares_base_node_with_contract_and_existing_catalog_entry() {
        let model = project(&[("nodes", FileKind::Dir)]);
        let existing = r#"{"nodes":{"keep":{"kind":"script"}}}"#;
        let input = base_contract("add_one", "python");
        let prepared = prepare_base_node(&model, "nodes", &input, Some(existing), None).unwrap();
        assert_eq!(prepared.script_path, "nodes/add_one.py");
        assert_eq!(prepared.catalog_path, "nodes/.saber");
        assert!(prepared.fragment_path.is_none());
        assert!(
            prepared
                .script_content
                .contains("def add_one(x: int) -> int:")
        );
        let catalog = prepared.catalog_content.unwrap();
        assert!(catalog.contains("\"keep\""));
        assert!(catalog.contains("\"kind\": \"script\""));
        assert!(catalog.contains("\"inputs\""));
        assert!(catalog.contains("\"languageVersion\": \"3.14\""));
    }

    #[test]
    fn validates_rust_pin_types_and_generates_rust_stubs() {
        assert_eq!(
            rust_type_for_pin_type("list<int>").as_deref(),
            Some("Vec<i64>")
        );
        assert_eq!(
            rust_type_for_pin_type("map<string, float>").as_deref(),
            Some("HashMap<String, f64>")
        );
        assert!(validate_pin_type_for_language("rust", "list<int>").is_none());
        assert!(validate_pin_type_for_language("rust", "queue").is_some());
        assert!(validate_pin_type_for_language("rust", "bogus").is_some());
        assert!(validate_pin_type_for_language("python", "bogus").is_none());

        let model = project(&[("nodes", FileKind::Dir)]);
        let mut input = base_contract("lookup", "rust");
        input.inputs = vec![PinInput {
            name: "items".into(),
            data_type: "map<string, int>".into(),
            mock: None,
            value_class: None,
        }];
        let prepared = prepare_base_node(&model, "nodes", &input, None, None).unwrap();
        assert!(
            prepared
                .script_content
                .contains("use std::collections::HashMap;")
        );
        assert!(
            prepared
                .script_content
                .contains("pub fn lookup(items: HashMap<String, i64>) -> i64")
        );
    }

    #[test]
    fn validates_error_pins_catalog_duplicates_and_pin_names() {
        let model = project(&[("nodes", FileKind::Dir)]);
        let mut input = base_contract("node", "python");
        input.exec_in = 0;
        input.exec_out = 0;
        input.error_enabled = true;
        input.outputs.push(PinInput {
            name: "error".into(),
            data_type: "string".into(),
            mock: None,
            value_class: None,
        });
        let errors = validate_base_node_input(&model, "nodes", &input).join("\n");
        assert!(errors.contains("at least one normal exec pin"));
        assert!(errors.contains("conflicts with an output pin name"));

        let mut input = base_contract("node", "python");
        input.inputs.push(PinInput {
            name: "x".into(),
            data_type: "int".into(),
            mock: None,
            value_class: None,
        });
        input.inputs.push(PinInput {
            name: "1bad".into(),
            data_type: "int".into(),
            mock: None,
            value_class: None,
        });
        let errors = validate_base_node_input(&model, "nodes", &input).join("\n");
        assert!(errors.contains("duplicated"));
        assert!(errors.contains("valid Python identifier"));

        let prepared = prepare_base_node(
            &model,
            "nodes",
            &base_contract("node", "python"),
            None,
            None,
        )
        .unwrap();
        let duplicate = update_catalog_json(
            prepared.catalog_content.as_deref(),
            "node",
            &prepared.metadata,
        );
        assert!(duplicate.unwrap_err().contains("already exists"));
    }

    #[test]
    fn supports_value_pin_type_across_stubs_and_mocks() {
        assert_eq!(
            rust_type_for_pin_type("Value").as_deref(),
            Some("SaberValue")
        );
        assert_eq!(
            rust_type_for_pin_type("list<Value>").as_deref(),
            Some("Vec<SaberValue>")
        );
        assert!(validate_pin_type_for_language("rust", "Value").is_none());
        assert!(validate_pin_type_for_language("rust", "any").is_some());

        let model = project(&[("nodes", FileKind::Dir)]);
        let mut python = base_contract("echo", "python");
        python.inputs = vec![PinInput {
            name: "value".into(),
            data_type: "Value".into(),
            mock: None,
            value_class: None,
        }];
        python.outputs = vec![PinInput {
            name: "result".into(),
            data_type: "Value".into(),
            mock: None,
            value_class: None,
        }];
        let prepared = prepare_base_node(&model, "nodes", &python, None, None).unwrap();
        assert!(
            prepared
                .script_content
                .contains("def echo(value: object) -> object:")
        );

        let mut rust = base_contract("echo", "rust");
        rust.inputs = vec![PinInput {
            name: "value".into(),
            data_type: "Value".into(),
            mock: None,
            value_class: None,
        }];
        rust.outputs = vec![PinInput {
            name: "result".into(),
            data_type: "Value".into(),
            mock: None,
            value_class: None,
        }];
        let prepared = prepare_base_node(&model, "nodes", &rust, None, None).unwrap();
        assert!(
            prepared
                .script_content
                .contains("pub fn echo(value: SaberValue) -> SaberValue")
        );

        assert_eq!(
            rust_literal("Value", &json!({"k": 1})),
            "SaberValue::Map(HashMap::from([(\"k\".to_string(), SaberValue::Int(1))]))"
        );
        assert_eq!(
            rust_literal("list<Value>", &json!([null])),
            "vec![SaberValue::Null]"
        );
    }

    #[test]
    fn error_pin_legacy_string_normalizes_and_invalid_types_are_rejected() {
        let model = project(&[("nodes", FileKind::Dir)]);
        let mut legacy = base_contract("guarded", "python");
        legacy.error_enabled = true;
        legacy.error_name = "error".into();
        legacy.error_type = "string".into();
        assert!(validate_base_node_input(&model, "nodes", &legacy).is_empty());
        let prepared = prepare_base_node(&model, "nodes", &legacy, None, None).unwrap();
        assert_eq!(prepared.metadata["error"]["type"], "Error");

        let mut invalid = legacy.clone();
        invalid.error_type = "int".into();
        let errors = validate_base_node_input(&model, "nodes", &invalid).join("\n");
        assert!(errors.contains("Error pin type"), "{errors}");
        assert!(normalize_error_pin_type("Error").unwrap() == "Error");
    }

    #[test]
    fn persistent_invocation_validation_metadata_and_python_stub() {
        let model = project(&[("nodes", FileKind::Dir)]);
        let mut persistent = base_contract("server", "python");
        persistent.invocation = NodeInvocation::Persistent;
        persistent.inputs = vec![
            PinInput {
                name: "op".into(),
                data_type: "string".into(),
                mock: None,
                value_class: None,
            },
            PinInput {
                name: "value".into(),
                data_type: "int".into(),
                mock: None,
                value_class: None,
            },
        ];
        persistent.outputs = vec![PinInput {
            name: "result".into(),
            data_type: "int".into(),
            mock: None,
            value_class: None,
        }];
        assert!(validate_base_node_input(&model, "nodes", &persistent).is_empty());
        let prepared = prepare_base_node(&model, "nodes", &persistent, None, None).unwrap();
        assert_eq!(prepared.metadata["invocation"], "persistent");
        let stub = &prepared.script_content;
        assert!(
            stub.contains("def server(inbox, op: str, value: int) -> int:"),
            "{stub}"
        );
        for needle in [
            "inbox.recv()",
            "inbox.try_recv()",
            "inbox.set_wakeup(",
            "msg.op",
            "msg.inputs",
            "msg.args",
            "msg.reply(",
            "msg.fail(",
        ] {
            assert!(stub.contains(needle), "missing {needle}: {stub}");
        }

        // Stateless omits the invocation field and keeps the old signature.
        let mut stateless = persistent.clone();
        stateless.invocation = NodeInvocation::Stateless;
        stateless.inputs.clear();
        stateless.outputs.clear();
        let prepared = prepare_base_node(&model, "nodes", &stateless, None, None).unwrap();
        assert!(prepared.metadata.get("invocation").is_none());
        assert!(prepared.script_content.contains("def server() -> None:"));
        assert!(!prepared.script_content.contains("inbox"));

        // Zero inputs/outputs and tuple outputs for persistent Python nodes.
        let mut empty = persistent.clone();
        empty.inputs.clear();
        empty.outputs.clear();
        assert!(generate_base_script_stub(&empty).contains("def server(inbox) -> None:"));
        let mut tuple = persistent.clone();
        tuple.outputs = vec![
            PinInput {
                name: "a".into(),
                data_type: "int".into(),
                mock: None,
                value_class: None,
            },
            PinInput {
                name: "b".into(),
                data_type: "string".into(),
                mock: None,
                value_class: None,
            },
        ];
        assert!(
            generate_base_script_stub(&tuple)
                .contains("def server(inbox, op: str, value: int) -> tuple[int, str]:")
        );

        // Invalid combinations: non-1/1 exec, abstract, reserved inbox input.
        let mut bad_exec = persistent.clone();
        bad_exec.exec_in = 0;
        let errors = validate_base_node_input(&model, "nodes", &bad_exec).join("\n");
        assert!(
            errors.contains("Invocation") && errors.contains("exec"),
            "{errors}"
        );
        let mut abstract_persistent = persistent.clone();
        abstract_persistent.is_abstract = true;
        let errors = validate_base_node_input(&model, "nodes", &abstract_persistent).join("\n");
        assert!(
            errors.contains("Invocation") && errors.contains("abstract"),
            "{errors}"
        );
        let mut inbox_pin = persistent.clone();
        inbox_pin.inputs[0].name = "inbox".into();
        let errors = validate_base_node_input(&model, "nodes", &inbox_pin).join("\n");
        assert!(errors.contains("reserved"), "{errors}");
        assert!(validate_base_node_input(&model, "nodes", &persistent).is_empty());
    }

    #[test]
    fn persistent_invocation_rust_stubs_and_type_mapping() {
        let model = project(&[("nodes", FileKind::Dir)]);
        let mut persistent = base_contract("server", "rust");
        persistent.invocation = NodeInvocation::Persistent;
        persistent.inputs = vec![
            PinInput {
                name: "op".into(),
                data_type: "string".into(),
                mock: None,
                value_class: None,
            },
            PinInput {
                name: "value".into(),
                data_type: "int".into(),
                mock: None,
                value_class: None,
            },
        ];
        persistent.outputs = vec![PinInput {
            name: "result".into(),
            data_type: "int".into(),
            mock: None,
            value_class: None,
        }];
        assert!(validate_base_node_input(&model, "nodes", &persistent).is_empty());
        let prepared = prepare_base_node(&model, "nodes", &persistent, None, None).unwrap();
        assert_eq!(prepared.metadata["invocation"], "persistent");
        let stub = &prepared.script_content;
        assert!(
            stub.contains("pub fn server(inbox: &mut Inbox, op: String, value: i64) -> i64"),
            "{stub}"
        );
        for needle in [
            "inbox.recv()",
            "inbox.try_recv()",
            "inbox.set_wakeup(",
            "msg.op",
            "msg.inputs",
            "msg.args",
            "msg.reply(",
            "msg.fail(",
        ] {
            assert!(stub.contains(needle), "missing {needle}: {stub}");
        }

        let mut unit = persistent.clone();
        unit.inputs.clear();
        unit.outputs.clear();
        assert!(
            generate_base_script_stub(&unit).contains("pub fn server(inbox: &mut Inbox) -> ()")
        );
        let mut tuple = persistent.clone();
        tuple.outputs = vec![
            PinInput {
                name: "a".into(),
                data_type: "int".into(),
                mock: None,
                value_class: None,
            },
            PinInput {
                name: "b".into(),
                data_type: "string".into(),
                mock: None,
                value_class: None,
            },
        ];
        assert!(
            generate_base_script_stub(&tuple).contains(
                "pub fn server(inbox: &mut Inbox, op: String, value: i64) -> (i64, String)"
            )
        );

        // Nominal/prelude types map to SaberValue/object in stubs.
        let mut rust = base_contract("convert", "rust");
        rust.inputs = vec![
            PinInput {
                name: "err".into(),
                data_type: "Error".into(),
                mock: None,
                value_class: None,
            },
            PinInput {
                name: "point".into(),
                data_type: "Point".into(),
                mock: None,
                value_class: None,
            },
            PinInput {
                name: "items".into(),
                data_type: "list<Result<Point>>".into(),
                mock: None,
                value_class: None,
            },
        ];
        rust.outputs = vec![PinInput {
            name: "out".into(),
            data_type: "Result<Point>".into(),
            mock: None,
            value_class: None,
        }];
        let rust_stub = generate_base_script_stub(&rust);
        assert!(
            rust_stub.contains(
                "pub fn convert(err: SaberValue, point: SaberValue, items: Vec<SaberValue>) -> SaberValue"
            ),
            "{rust_stub}"
        );
        let mut python = rust.clone();
        python.language = "python".into();
        python.script_file = "convert.py".into();
        let python_stub = generate_base_script_stub(&python);
        assert!(
            python_stub.contains("def convert(err: object, point: object, items: list) -> object:"),
            "{python_stub}"
        );
    }
}
