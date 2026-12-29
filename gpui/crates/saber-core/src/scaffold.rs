//! New node scaffolding and validation, ported from `src/lib/scaffold.ts`.

use crate::catalog::nominal::{CType, CatalogTypeRegistry, parse_ctype, parse_ctype_opaque};
use crate::catalog::{
    escapes_root, normalize_error_pin_type, normalize_relative_path, parent_directory,
    resolve_relative,
};
use crate::graph_vars::{
    coerce_value_for_type, default_value_for_type, is_queue_type_name, parse_canonical_value_type,
};
use crate::model::{EmitsOn, ExecSpec, FileKind, NominalTypeDecl, ProjectModel};
use crate::tests_file::{ensure_tests_node_entry, tests_path_for_catalog};
use serde_json::{Map, Value, json};

const RESERVED_NODE_NAMES: &[&str] = &["start", "branch", "return", "literal", "fork", "join"];

fn is_dynamic_type_name(type_name: &str) -> bool {
    crate::schema::type_system().is_dynamic_pin_type(type_name.trim())
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PinInput {
    pub name: String,
    pub data_type: String,
    pub mock: Option<Value>,
    /// Explicit value class metadata (`valueClass`). `None` omits the field.
    pub value_class: Option<String>,
    /// Exec output ownership for data output pins (`emitsOn`).
    pub emits_on: Option<EmitsOn>,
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
    pub exec_in_names: Vec<String>,
    pub exec_out_names: Vec<String>,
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

fn parse_pin_type_with_context(
    text: &str,
    type_params: &[String],
    types: Option<&[NominalTypeDecl]>,
) -> Result<ParsedPinType, String> {
    let registry = types.map(CatalogTypeRegistry::from_declarations);
    let ctype = match registry.as_ref() {
        Some(registry) => parse_ctype(text, type_params, registry),
        None => parse_ctype_opaque(text, type_params),
    }
    .map_err(|message| format!("Invalid type '{text}': {message}"))?;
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
        CType::Dynamic => return None,
        CType::List(item) => format!("Vec<{}>", rust_type_of_ctype(item)?),
        CType::Map(item) => format!("HashMap<String, {}>", rust_type_of_ctype(item)?),
        CType::Queue(_) => return None,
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
        match parsed {
            Ok(parsed) if parsed.ctype.contains_resource() => match &parsed.ctype {
                CType::Queue(element) => {
                    if element.format() == "Value" {
                        None
                    } else {
                        Some(format!(
                            "Python queue capability pins must use queue<Value>, got '{}'",
                            type_name.trim()
                        ))
                    }
                }
                _ => Some(format!(
                    "resource type '{}' is not allowed on script nodes",
                    type_name.trim()
                )),
            },
            Ok(_) => None,
            Err(error) if error.to_ascii_lowercase().contains("dynamic") => Some(error),
            Err(_) => None,
        }
    } else {
        match parsed {
            Ok(parsed) if matches!(parsed.ctype, CType::Queue(_)) => {
                if let CType::Queue(element) = &parsed.ctype
                    && matches!(**element, CType::Dynamic)
                {
                    return Some("Rust queue element type cannot be dynamic".into());
                }
                None
            }
            Ok(parsed) if parsed.ctype.contains_resource() => Some(format!(
                "resource type '{}' is not allowed on script nodes",
                type_name.trim()
            )),
            Ok(parsed) if matches!(parsed.ctype, CType::Dynamic) => Some(
                "dynamic pins are only allowed on non-abstract Python script nodes; Rust scripts cannot use dynamic"
                    .into(),
            ),
            Ok(_) => None,
            Err(error) => Some(error),
        }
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

/// Validate a pin type in its node contract context. `dynamic` is permitted
/// only on non-abstract Python script nodes; nested dynamic types are always
/// rejected, and Rust/graph/abstract/primitive contexts reject dynamic too.
pub fn validate_pin_type_for_node_context(
    language: Option<&str>,
    is_abstract: bool,
    type_name: &str,
    type_params: &[String],
    types: &[NominalTypeDecl],
) -> Option<String> {
    let parsed = parse_pin_type_with_context(type_name.trim(), type_params, Some(types));
    match &parsed {
        Ok(parsed) if matches!(parsed.ctype, CType::Dynamic) => {
            if language == Some("python") && !is_abstract {
                None
            } else {
                let context = match language {
                    Some("rust") => "Rust script nodes cannot use dynamic",
                    Some("python") if is_abstract => "abstract nodes cannot use dynamic",
                    Some(other) => match other {
                        "graph" => "graph nodes cannot use dynamic",
                        _ => "only non-abstract Python script nodes can use dynamic",
                    },
                    None => "graph/abstract nodes cannot use dynamic",
                };
                Some(format!(
                    "dynamic pins are only allowed on non-abstract Python script nodes ({context})"
                ))
            }
        }
        Err(error) if error.to_ascii_lowercase().contains("dynamic") => Some(error.clone()),
        _ => validate_parsed_pin_type(language.unwrap_or("python"), type_name, parsed),
    }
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
        CType::Dynamic => None,
        CType::List(_) => Some("list"),
        CType::Map(_) => Some("dict"),
        CType::Nominal { name, .. } if name == "None" => Some("None"),
        CType::Nominal { .. } => Some("object"),
        CType::Queue(_) => None,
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

fn is_event_component(input: &CreateBaseNodeInput) -> bool {
    input.exec_in > 1
        || input.exec_out > 1
        || !input.exec_in_names.is_empty()
        || !input.exec_out_names.is_empty()
        || input
            .inputs
            .iter()
            .any(|pin| is_queue_type_name(&pin.data_type))
        || input.outputs.iter().any(|pin| pin.emits_on.is_some())
}

fn component_group_zero_outputs(input: &CreateBaseNodeInput) -> Vec<&PinInput> {
    let zero_name = input.exec_out_names.first().map(String::as_str);
    input
        .outputs
        .iter()
        .filter(|pin| match &pin.emits_on {
            None => true,
            Some(EmitsOn::Index(0)) => true,
            Some(EmitsOn::Name(name)) => zero_name.is_some_and(|zero| zero == name),
            Some(EmitsOn::Index(_)) => false,
        })
        .collect()
}

fn component_abi_lines(input: &CreateBaseNodeInput) -> Vec<String> {
    let mut lines = vec![
        "- Event component ABI: the function takes a single `ctx` capability. Call `ctx.recv()` to receive exec-in `Command`s (or register `ctx.set_wakeup(callback)` and poll `ctx.try_recv()`); emit named exec outputs with `ctx.emit(event, values...)` / `ctx.emit_at(ordinal, values...)`.".to_string(),
    ];
    for pin in &input.inputs {
        if is_queue_type_name(&pin.data_type) {
            lines.push(format!(
                "- Queue input `{}` ({}): read `cmd.queue(\"{}\").items` / `.closed` in Python, or `cmd.typed_queue::<T>(\"{}\")` / `cmd.queue(\"{}\")` in Rust.",
                pin.name.trim(),
                pin.data_type.trim(),
                pin.name.trim(),
                pin.name.trim(),
                pin.name.trim()
            ));
        }
    }
    let exec_outs: Vec<String> = if input.exec_out_names.is_empty() {
        (0..input.exec_out).map(|index| index.to_string()).collect()
    } else {
        input.exec_out_names.clone()
    };
    for pin in &input.outputs {
        let owner = match &pin.emits_on {
            Some(EmitsOn::Name(name)) => name.clone(),
            Some(EmitsOn::Index(index)) => exec_outs
                .get(*index)
                .cloned()
                .unwrap_or_else(|| index.to_string()),
            None => exec_outs
                .first()
                .cloned()
                .unwrap_or_else(|| "0".to_string()),
        };
        lines.push(format!(
            "- Output `{}` ({}) is owned by exec output `{}`; emit it with `ctx.emit(\"{}\", ...)` or return it for exec output 0.",
            pin.name.trim(),
            pin.data_type.trim(),
            owner,
            owner
        ));
    }
    if input.exec_out > 1 || !input.exec_out_names.is_empty() {
        lines.push(format!(
            "- Exec outputs: {}; return values populate exec output 0 (`{}`) data pins; emit other exec outputs with `ctx.emit(\"<name>\", ...)`.",
            if input.exec_out_names.is_empty() {
                format!("{} output pin(s)", input.exec_out)
            } else {
                input.exec_out_names.join(", ")
            },
            exec_outs.first().map(String::as_str).unwrap_or("0")
        ));
    }
    lines
}

fn generate_python_script_stub(input: &CreateBaseNodeInput) -> String {
    let name = input.name.trim();
    if is_event_component(input) {
        let mut doc = format!("    \"\"\"TODO: implement the {name} event component.\n");
        for line in component_abi_lines(input) {
            doc.push_str(&format!("    {line}\n"));
        }
        doc.push_str("    \"\"\"\n");
        let default_outputs = component_group_zero_outputs(input);
        let return_annotation = if default_outputs.is_empty() {
            "None".to_string()
        } else if default_outputs.len() == 1 {
            python_type_annotation(&default_outputs[0].data_type)
                .unwrap_or("object")
                .to_string()
        } else {
            let annotations = default_outputs
                .iter()
                .map(|pin| {
                    python_type_annotation(&pin.data_type)
                        .unwrap_or("object")
                        .to_string()
                })
                .collect::<Vec<_>>();
            format!("tuple[{}]", annotations.join(", "))
        };
        return format!(
            "def {name}(ctx) -> {return_annotation}:\n{doc}    raise NotImplementedError(\"{name} is not implemented yet\")\n"
        );
    }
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
    let return_annotation = python_return_annotation(&input.outputs);
    format!(
        "def {name}({params}){return_annotation}:\n    \"\"\"TODO: implement the {name} node.\"\"\"\n    raise NotImplementedError(\"{name} is not implemented yet\")\n"
    )
}

fn generate_rust_script_stub(input: &CreateBaseNodeInput) -> String {
    let name = input.name.trim();
    if is_event_component(input) {
        let mut lines = vec![format!("/// TODO: implement the {name} event component.")];
        for line in component_abi_lines(input) {
            lines.push(format!("/// {}", line.trim_start_matches("- ")));
        }
        let default_outputs = component_group_zero_outputs(input);
        let return_type = if default_outputs.is_empty() {
            "()".to_string()
        } else if default_outputs.len() == 1 {
            rust_type_for_pin_type(&default_outputs[0].data_type)
                .unwrap_or_else(|| "()".to_string())
        } else {
            let types = default_outputs
                .iter()
                .map(|pin| rust_type_for_pin_type(&pin.data_type).unwrap_or_else(|| "()".into()))
                .collect::<Vec<_>>();
            format!("({})", types.join(", "))
        };
        lines.push(format!(
            "pub fn {name}(ctx: &mut ComponentContext) -> {return_type} {{"
        ));
        lines.push(format!("    panic!(\"{name} is not implemented yet\")"));
        lines.push("}".to_string());
        lines.push(String::new());
        return lines.join("\n");
    }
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
        .any(|pin| pin_type_contains_map(&pin.data_type));
    let mut lines = Vec::new();
    if uses_map {
        lines.push("use std::collections::HashMap;".to_string());
        lines.push(String::new());
    }
    lines.push(format!("/// TODO: implement the {name} node."));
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
                if let Some(emits_on) = &pin.emits_on {
                    object.insert("emitsOn".into(), json!(emits_on));
                }
                Value::Object(object)
            })
            .collect(),
    )
}

fn normalize_exec_names(names: &[String], count: usize) -> Vec<String> {
    names
        .iter()
        .map(|name| name.trim().to_string())
        .filter(|name| !name.is_empty())
        .take(count)
        .collect()
}

pub fn validate_exec_names(
    names: &[String],
    count: usize,
    field: &str,
) -> Result<Vec<String>, String> {
    if names.is_empty() {
        return Ok(Vec::new());
    }
    if names.len() != count {
        return Err(format!(
            "{field} has {} name(s) but exec declares {count} pin(s)",
            names.len()
        ));
    }
    let mut normalized = Vec::with_capacity(names.len());
    let mut seen = std::collections::HashSet::new();
    for (index, raw) in names.iter().enumerate() {
        let name = raw.trim();
        if name.is_empty() {
            return Err(format!("{field}[{index}] must be a non-empty string"));
        }
        if !is_node_identifier(name) {
            return Err(format!(
                "{field}[{index}]: '{name}' must be a valid identifier"
            ));
        }
        if !seen.insert(name.to_string()) {
            return Err(format!("{field} repeats exec pin name '{name}'"));
        }
        normalized.push(name.to_string());
    }
    Ok(normalized)
}

fn validate_pin_emits_on(
    pin: &PinInput,
    exec_out: u8,
    exec_out_names: &[String],
    is_output: bool,
) -> Option<String> {
    let emits_on = pin.emits_on.as_ref()?;
    if !is_output {
        return Some(format!(
            "Input pin '{}': emitsOn is only allowed on output pins",
            pin.name.trim()
        ));
    }
    match emits_on {
        EmitsOn::Name(name) => {
            let trimmed = name.trim();
            if trimmed.is_empty() {
                Some(format!(
                    "Output pin '{}': emitsOn name must not be empty",
                    pin.name.trim()
                ))
            } else if exec_out_names.iter().any(|item| item == trimmed) {
                None
            } else if exec_out_names.is_empty() {
                Some(format!(
                    "Output pin '{}': emitsOn '{}' requires execOut names on the node",
                    pin.name.trim(),
                    trimmed
                ))
            } else {
                Some(format!(
                    "Output pin '{}': unknown emitsOn execOut name '{}'",
                    pin.name.trim(),
                    trimmed
                ))
            }
        }
        EmitsOn::Index(index) => {
            if *index < exec_out as usize {
                None
            } else {
                Some(format!(
                    "Output pin '{}': emitsOn index {index} is out of range (exec declares {exec_out} output(s))",
                    pin.name.trim()
                ))
            }
        }
    }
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
    if !input.exec_in_names.is_empty() {
        let names = normalize_exec_names(&input.exec_in_names, input.exec_in as usize);
        if !names.is_empty() {
            metadata.insert("execIn".into(), json!(names));
        }
    }
    if !input.exec_out_names.is_empty() {
        let names = normalize_exec_names(&input.exec_out_names, input.exec_out as usize);
        if !names.is_empty() {
            metadata.insert("execOut".into(), json!(names));
        }
    }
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

pub(crate) fn project_type_declarations(project: &ProjectModel) -> Vec<NominalTypeDecl> {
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
    let exec = ExecSpec {
        exec_in: input.exec_in as usize,
        exec_out: input.exec_out as usize,
    };
    let _exec_in_names = match validate_exec_names(&input.exec_in_names, exec.exec_in, "execIn") {
        Ok(names) => names,
        Err(error) => {
            errors.push(error);
            Vec::new()
        }
    };
    let exec_out_names = match validate_exec_names(&input.exec_out_names, exec.exec_out, "execOut")
    {
        Ok(names) => names,
        Err(error) => {
            errors.push(error);
            Vec::new()
        }
    };
    let catalog_types = project_type_declarations(project);

    let mut input_names = std::collections::HashSet::new();
    for (index, pin) in input.inputs.iter().enumerate() {
        let pin_name = pin.name.trim();
        let prefix = format!("Input {}", index + 1);
        if pin_name.is_empty() {
            errors.push(format!("{prefix} name is required."));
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
        } else if let Some(error) = validate_pin_type_for_node_context(
            Some(language),
            input.is_abstract,
            pin_type,
            &[],
            &catalog_types,
        ) {
            errors.push(format!("{prefix} type: {error}"));
        }
        if is_dynamic_type_name(pin_type) {
            if pin.value_class.is_some() {
                errors.push(format!(
                    "{prefix} value class: dynamic pins have fixed valueClass 'immutable' and cannot declare valueClass"
                ));
            }
            if pin.mock.is_some() {
                errors.push(format!("{prefix}: dynamic pins cannot have mock values"));
            }
        }
        if let Some(error) = validate_pin_emits_on(pin, input.exec_out, &exec_out_names, false) {
            errors.push(error);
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
        } else if let Some(error) = validate_pin_type_for_node_context(
            Some(language),
            input.is_abstract,
            pin_type,
            &[],
            &catalog_types,
        ) {
            errors.push(format!("{prefix} type: {error}"));
        }
        if is_dynamic_type_name(pin_type) {
            if pin.value_class.is_some() {
                errors.push(format!(
                    "{prefix} value class: dynamic pins have fixed valueClass 'immutable' and cannot declare valueClass"
                ));
            }
            if pin.mock.is_some() {
                errors.push(format!("{prefix}: dynamic pins cannot have mock values"));
            }
        }
        if is_queue_type_name(pin_type) {
            errors.push(format!(
                "{prefix} type: queue capability pins are only allowed on script node inputs"
            ));
        }
        if let Some(error) = validate_pin_emits_on(pin, input.exec_out, &exec_out_names, true) {
            errors.push(error);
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
        exec_in_names: Vec::new(),
        exec_out_names: Vec::new(),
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
                emits_on: pin.emits_on.clone(),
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
                emits_on: pin.emits_on.clone(),
            })
            .collect(),
        error_enabled: input.error_enabled,
        error_name: input.error_name.trim().to_string(),
        error_type: normalize_error_pin_type(&input.error_type)
            .unwrap_or_else(|_| "Error".to_string()),
        is_abstract: input.is_abstract,
        comment: input.comment.trim().to_string(),
        exec_in_names: input
            .exec_in_names
            .iter()
            .map(|name| name.trim().to_string())
            .collect(),
        exec_out_names: input
            .exec_out_names
            .iter()
            .map(|name| name.trim().to_string())
            .collect(),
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
                emits_on: None,
            }],
            outputs: vec![PinInput {
                name: "result".into(),
                data_type: "int".into(),
                mock: None,
                value_class: None,
                emits_on: None,
            }],
            error_enabled: false,
            error_name: "error".into(),
            error_type: "Error".into(),
            is_abstract: false,
            comment: String::new(),
            exec_in_names: Vec::new(),
            exec_out_names: Vec::new(),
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
            emits_on: None,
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
            emits_on: None,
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
            emits_on: None,
        });
        input.inputs.push(PinInput {
            name: "1bad".into(),
            data_type: "int".into(),
            mock: None,
            value_class: None,
            emits_on: None,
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
            emits_on: None,
        }];
        python.outputs = vec![PinInput {
            name: "result".into(),
            data_type: "Value".into(),
            mock: None,
            value_class: None,
            emits_on: None,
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
            emits_on: None,
        }];
        rust.outputs = vec![PinInput {
            name: "result".into(),
            data_type: "Value".into(),
            mock: None,
            value_class: None,
            emits_on: None,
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
    fn plain_scripts_keep_simple_signature_and_no_invocation_metadata() {
        let model = project(&[("nodes", FileKind::Dir)]);
        let mut py = base_contract("server", "python");
        py.inputs = vec![
            PinInput {
                name: "op".into(),
                data_type: "string".into(),
                mock: None,
                value_class: None,
                emits_on: None,
            },
            PinInput {
                name: "value".into(),
                data_type: "int".into(),
                mock: None,
                value_class: None,
                emits_on: None,
            },
        ];
        py.outputs = vec![PinInput {
            name: "result".into(),
            data_type: "int".into(),
            mock: None,
            value_class: None,
            emits_on: None,
        }];
        assert!(validate_base_node_input(&model, "nodes", &py).is_empty());
        let prepared = prepare_base_node(&model, "nodes", &py, None, None).unwrap();
        assert!(prepared.metadata.get("invocation").is_none());
        assert!(
            prepared
                .script_content
                .contains("def server(op: str, value: int) -> int:"),
            "{}",
            prepared.script_content
        );
        assert!(!prepared.script_content.contains("inbox"));
        assert!(!prepared.script_content.contains("ctx"));
    }

    #[test]
    fn event_component_scaffold_uses_ctx_emitter_and_exec_names() {
        let model = project(&[("nodes", FileKind::Dir)]);
        let mut component = base_contract("ui", "python");
        component.exec_in = 2;
        component.exec_out = 2;
        component.exec_in_names = vec!["start".into(), "wake".into()];
        component.exec_out_names = vec!["end".into(), "button_clicked".into()];
        component.inputs = vec![PinInput {
            name: "commands".into(),
            data_type: "queue<Value>".into(),
            mock: None,
            value_class: None,
            emits_on: None,
        }];
        component.outputs = vec![PinInput {
            name: "button".into(),
            data_type: "string".into(),
            mock: None,
            value_class: None,
            emits_on: Some(crate::model::EmitsOn::Name("button_clicked".into())),
        }];
        assert!(
            validate_base_node_input(&model, "nodes", &component).is_empty(),
            "{:?}",
            validate_base_node_input(&model, "nodes", &component)
        );
        let prepared = prepare_base_node(&model, "nodes", &component, None, None).unwrap();
        let stub = &prepared.script_content;
        assert!(stub.contains("def ui(ctx) -> None:"), "{stub}");
        assert!(stub.contains("cmd.queue(\"commands\")"), "{stub}");
        assert!(stub.contains("ctx.emit(\"button_clicked\""), "{stub}");
        assert!(!stub.contains("ctx.drain"), "{stub}");
        assert!(!stub.contains("EventEmitter"), "{stub}");
        assert!(stub.contains("button_clicked"), "{stub}");
        assert!(!stub.contains("inbox"), "{stub}");
        assert_eq!(prepared.metadata["execIn"][1], "wake");
        assert_eq!(prepared.metadata["execOut"][0], "end");
        assert_eq!(prepared.metadata["outputs"][0]["emitsOn"], "button_clicked");

        // Python queue pins require queue<Value>.
        let mut bad_queue = component.clone();
        bad_queue.inputs[0].data_type = "queue<int>".into();
        let errors = validate_base_node_input(&model, "nodes", &bad_queue).join("\n");
        assert!(errors.contains("queue<Value>"), "{errors}");

        // Mismatched exec name array length is rejected.
        let mut bad_names = component.clone();
        bad_names.exec_out_names = vec!["end".into()];
        let errors = validate_base_node_input(&model, "nodes", &bad_names).join("\n");
        assert!(
            errors.contains("execOut") && errors.contains("exec"),
            "{errors}"
        );
    }

    #[test]
    fn rust_plain_and_event_component_stubs_and_type_mapping() {
        let model = project(&[("nodes", FileKind::Dir)]);
        let mut plain = base_contract("server", "rust");
        plain.inputs = vec![
            PinInput {
                name: "op".into(),
                data_type: "string".into(),
                mock: None,
                value_class: None,
                emits_on: None,
            },
            PinInput {
                name: "value".into(),
                data_type: "int".into(),
                mock: None,
                value_class: None,
                emits_on: None,
            },
        ];
        plain.outputs = vec![PinInput {
            name: "result".into(),
            data_type: "int".into(),
            mock: None,
            value_class: None,
            emits_on: None,
        }];
        assert!(validate_base_node_input(&model, "nodes", &plain).is_empty());
        let prepared = prepare_base_node(&model, "nodes", &plain, None, None).unwrap();
        assert!(prepared.metadata.get("invocation").is_none());
        assert!(
            prepared
                .script_content
                .contains("pub fn server(op: String, value: i64) -> i64"),
            "{}",
            prepared.script_content
        );
        assert!(!prepared.script_content.contains("inbox"));

        let mut component = plain.clone();
        component.exec_in = 2;
        component.exec_out = 2;
        component.exec_in_names = vec!["start".into(), "wake".into()];
        component.exec_out_names = vec!["end".into(), "button_clicked".into()];
        component.inputs = vec![PinInput {
            name: "commands".into(),
            data_type: "queue<Value>".into(),
            mock: None,
            value_class: None,
            emits_on: None,
        }];
        component.outputs = vec![PinInput {
            name: "button".into(),
            data_type: "string".into(),
            mock: None,
            value_class: None,
            emits_on: Some(crate::model::EmitsOn::Index(1)),
        }];
        let stub = generate_base_script_stub(&component);
        assert!(
            stub.contains("pub fn server(ctx: &mut ComponentContext) -> ()"),
            "{stub}"
        );
        assert!(
            stub.contains("cmd.typed_queue::<T>(\"commands\")"),
            "{stub}"
        );
        assert!(stub.contains("ctx.emit(\"button_clicked\""), "{stub}");
        assert!(!stub.contains("ctx.drain"), "{stub}");
        assert!(!stub.contains("EventEmitter"), "{stub}");
        assert!(!stub.contains("inbox"), "{stub}");

        let mut unit = plain.clone();
        unit.inputs.clear();
        unit.outputs.clear();
        assert!(generate_base_script_stub(&unit).contains("pub fn server() -> ()"));

        // Nominal/prelude types map to SaberValue/object in stubs.
        let mut rust = base_contract("convert", "rust");
        rust.inputs = vec![
            PinInput {
                name: "err".into(),
                data_type: "Error".into(),
                mock: None,
                value_class: None,
                emits_on: None,
            },
            PinInput {
                name: "point".into(),
                data_type: "Point".into(),
                mock: None,
                value_class: None,
                emits_on: None,
            },
            PinInput {
                name: "items".into(),
                data_type: "list<Result<Point>>".into(),
                mock: None,
                value_class: None,
                emits_on: None,
            },
        ];
        rust.outputs = vec![PinInput {
            name: "out".into(),
            data_type: "Result<Point>".into(),
            mock: None,
            value_class: None,
            emits_on: None,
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
    #[test]
    fn dynamic_pin_type_scaffold_validation_and_stubs() {
        assert!(rust_type_for_pin_type("dynamic").is_none());
        assert!(rust_type_for_pin_type_in_context("dynamic", &[], &[]).is_none());
        assert!(validate_pin_type_for_language("rust", "dynamic").is_some());
        assert!(validate_pin_type_for_language("python", "dynamic").is_none());
        assert!(validate_pin_type_for_language("python", "list<dynamic>").is_some());
        assert!(
            validate_pin_type_for_node_context(Some("python"), false, "dynamic", &[], &[])
                .is_none()
        );
        assert!(
            validate_pin_type_for_node_context(Some("python"), true, "dynamic", &[], &[]).is_some()
        );
        assert!(
            validate_pin_type_for_node_context(Some("rust"), false, "dynamic", &[], &[]).is_some()
        );
        assert!(validate_pin_type_for_node_context(None, false, "dynamic", &[], &[]).is_some());

        let model = project(&[("scripts", FileKind::Dir)]);
        let mut python = base_contract("echo", "python");
        python.inputs[0].data_type = "dynamic".into();
        python.outputs[0].data_type = "dynamic".into();
        assert!(validate_base_node_input(&model, "scripts", &python).is_empty());
        let stub = generate_base_script_stub(&python);
        assert!(stub.contains("def echo(x)"), "{stub}");
        assert!(!stub.contains("dynamic"), "{stub}");

        let mut rust = base_contract("echo", "rust");
        rust.inputs[0].data_type = "dynamic".into();
        let errors = validate_base_node_input(&model, "scripts", &rust).join("\n");
        assert!(
            errors.contains("dynamic") && errors.contains("Python"),
            "{errors}"
        );

        let mut abstract_python = base_contract("echo", "python");
        abstract_python.is_abstract = true;
        abstract_python.outputs[0].data_type = "dynamic".into();
        let errors = validate_base_node_input(&model, "scripts", &abstract_python).join("\n");
        assert!(
            errors.contains("dynamic") && errors.contains("abstract"),
            "{errors}"
        );

        let mut bad_mock = base_contract("echo", "python");
        bad_mock.outputs[0].data_type = "dynamic".into();
        bad_mock.outputs[0].mock = Some(json!(1));
        let errors = validate_base_node_input(&model, "scripts", &bad_mock).join("\n");
        assert!(
            errors.contains("dynamic") && errors.contains("mock"),
            "{errors}"
        );

        let mut bad_class = base_contract("echo", "python");
        bad_class.inputs[0].data_type = "dynamic".into();
        bad_class.inputs[0].value_class = Some("immutable".into());
        let errors = validate_base_node_input(&model, "scripts", &bad_class).join("\n");
        assert!(
            errors.contains("dynamic") && errors.contains("valueClass"),
            "{errors}"
        );
    }
}
