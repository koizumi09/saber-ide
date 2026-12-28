//! Project catalog loading and `.saber` parsing, mirrored from `src/lib/catalog.ts`.
//!
//! Validation coverage starts with the structural checks needed by the canvas
//! importer; compile checks and full type-system validation land with the
//! editor host integration.

use crate::model::NodeTestSuite;
use crate::model::{
    CatalogIssue, EnumVariantDecl, ExecSpec, FileEntry, FileKind, IssueSeverity, NodeDefinition,
    NodeInvocation, NodeIssue, NodeKind, NominalTypeDecl, PinSpec, ProjectModel, Severity,
    TypeDeclKind, TypeField, WorkspaceFiles,
};
use crate::schema::{IntrinsicSpec, is_reserved_type_name, type_system};
use crate::tests_file::{TESTS_FILE, index_test_suites, sibling_catalog_path};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};

pub const SABER_FILE: &str = ".saber";
pub const CATALOG_SCHEMA_VERSION: u32 = 1;

const TOP_LEVEL_FIELDS: &[&str] = &["version", "nodes", "types", "extensions"];

const SCRIPT_REQUIRED: &[&str] = &[
    "language",
    "languageVersion",
    "script",
    "exec",
    "inputs",
    "outputs",
];
const SCRIPT_ALLOWED: &[&str] = &[
    "language",
    "languageVersion",
    "script",
    "exec",
    "inputs",
    "outputs",
    "error",
    "kind",
    "files",
    "abstract",
    "comment",
    "typeParams",
    "effects",
    "invocation",
    "typeConstraints",
];
const GRAPH_REQUIRED: &[&str] = &["kind", "graph", "exec", "inputs", "outputs"];
const GRAPH_ALLOWED: &[&str] = &[
    "kind",
    "graph",
    "exec",
    "inputs",
    "outputs",
    "error",
    "abstract",
    "comment",
    "typeParams",
    "effects",
    "invocation",
    "typeConstraints",
];
const PRIMITIVE_REQUIRED: &[&str] = &["kind", "intrinsic", "exec", "inputs", "outputs"];
const PRIMITIVE_ALLOWED: &[&str] = &[
    "kind",
    "intrinsic",
    "exec",
    "inputs",
    "outputs",
    "error",
    "comment",
    "typeParams",
    "effects",
    "invocation",
    "typeConstraints",
];
const PRIMITIVE_FORBIDDEN: &[&str] =
    &["language", "languageVersion", "script", "files", "abstract"];
const RESERVED_NAMES: &[&str] = &[
    "start",
    "branch",
    "return",
    "literal",
    "fork",
    "join",
    "sequence",
    "emit",
    "listen",
    "var",
    "var_set",
    "queue_add",
    "queue_pop",
    "queue_close",
    "queue_wait",
    "activation",
    "callable_runner",
    "await",
    "break_tuple",
];

pub fn builtin_nodes() -> Vec<NodeDefinition> {
    vec![
        NodeDefinition::builtin("start", 0, 1),
        NodeDefinition::builtin("branch", 1, 2).with_inputs(&[("condition", "bool")]),
        NodeDefinition::builtin("return", 1, 0),
        NodeDefinition::builtin("literal", 0, 0).with_outputs(&[("value", "string")]),
        NodeDefinition::builtin("fork", 1, 2),
        NodeDefinition::builtin("join", 2, 1),
        NodeDefinition::builtin("sequence", 1, 2),
        NodeDefinition::builtin("emit", 1, 1).with_inputs(&[("payload", "Value")]),
        NodeDefinition::builtin("listen", 0, 1).with_outputs(&[("payload", "Value")]),
        NodeDefinition::builtin("var", 0, 0).with_outputs(&[("value", "queue")]),
        NodeDefinition::builtin("var_set", 1, 1)
            .with_inputs(&[("value", "Value")])
            .with_outputs(&[("value", "Value")]),
        NodeDefinition::builtin("queue_add", 1, 1)
            .with_inputs(&[("queue", "queue"), ("callable", "callable")])
            .with_outputs(&[("job", "job")])
            .with_error("error", "string"),
        NodeDefinition::builtin("queue_pop", 1, 1)
            .with_inputs(&[("queue", "queue")])
            .with_outputs(&[("callable", "callable")])
            .with_error("error", "string"),
        NodeDefinition::builtin("queue_close", 1, 1).with_inputs(&[("queue", "queue")]),
        NodeDefinition::builtin("queue_wait", 1, 1)
            .with_inputs(&[("queue", "queue")])
            .with_outputs(&[("state", "string"), ("length", "int"), ("revision", "int")]),
        NodeDefinition::builtin("activation", 1, 3)
            .with_inputs(&[("queue", "queue")])
            .with_outputs(&[("state", "string"), ("length", "int"), ("revision", "int")]),
        NodeDefinition::builtin("callable_runner", 1, 1).with_inputs(&[("callable", "callable")]),
        NodeDefinition::builtin("await", 1, 2)
            .with_inputs(&[("job", "job")])
            .with_outputs(&[("result", "Value"), ("error", "string")]),
        NodeDefinition::builtin("break_tuple", 0, 0)
            .with_inputs(&[("tuple", "Value")])
            .with_outputs(&[("item0", "Value"), ("item1", "Value")]),
    ]
}

pub fn normalize_relative_path(input: &str) -> String {
    let normalized = input.replace('\\', "/");
    let mut parts: Vec<&str> = Vec::new();
    for part in normalized.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            if parts.last().is_some_and(|last| *last != "..") {
                parts.pop();
            } else {
                parts.push(part);
            }
        } else {
            parts.push(part);
        }
    }
    parts.join("/")
}

pub fn is_absolute_path(value: &str) -> bool {
    value.starts_with('/')
        || (value.len() >= 3
            && value.as_bytes()[0].is_ascii_alphabetic()
            && value.as_bytes()[1] == b':'
            && matches!(value.as_bytes()[2], b'/' | b'\\'))
}

pub fn parent_directory(relative_path: &str) -> String {
    let normalized = normalize_relative_path(relative_path);
    match normalized.rfind('/') {
        Some(index) => normalized[..index].to_string(),
        None => String::new(),
    }
}

pub fn basename(relative_path: &str) -> String {
    let normalized = normalize_relative_path(relative_path);
    match normalized.rfind('/') {
        Some(index) => normalized[index + 1..].to_string(),
        None => normalized,
    }
}

pub fn resolve_relative(directory: &str, relative: &str) -> String {
    if directory.is_empty() {
        normalize_relative_path(relative)
    } else {
        normalize_relative_path(&format!("{directory}/{relative}"))
    }
}

pub fn escapes_root(relative_path: &str) -> bool {
    relative_path == ".." || relative_path.starts_with("../")
}

fn as_string(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .filter(|text| !text.trim().is_empty())
        .map(str::to_string)
}

fn add_issue(issues: &mut Vec<NodeIssue>, severity: IssueSeverity, code: &str, message: String) {
    issues.push(NodeIssue {
        code: code.into(),
        message,
        severity,
    });
}

const TYPE_PARAM_RESERVED_HINT: &str = "cannot shadow a canonical/prelude type";
const VALUE_CLASS_NAMES: &[&str] = &["copy", "immutable", "shared", "affine", "linear"];

fn is_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

fn is_pascal_type_identifier(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_uppercase() {
        return false;
    }
    chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

fn is_intrinsic_identifier(text: &str) -> bool {
    if text.is_empty() {
        return false;
    }
    text.split('.').all(|segment| {
        let mut chars = segment.chars();
        let Some(first) = chars.next() else {
            return false;
        };
        if !first.is_ascii_lowercase() {
            return false;
        }
        chars.all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_')
    })
}

fn is_effect_label(text: &str) -> bool {
    !text.is_empty()
        && text.split('.').all(|segment| {
            let mut chars = segment.chars();
            let Some(first) = chars.next() else {
                return false;
            };
            first.is_ascii_lowercase()
                && chars.all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_')
        })
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum CType {
    Bool,
    Int,
    Float,
    String,
    Bytes,
    Value,
    List(Box<CType>),
    Map(Box<CType>),
    Resource(String),
    Nominal { name: String, args: Vec<CType> },
}

impl CType {
    fn contains_resource(&self) -> bool {
        match self {
            Self::Resource(_) => true,
            Self::List(item) | Self::Map(item) => item.contains_resource(),
            Self::Nominal { args, .. } => args.iter().any(Self::contains_resource),
            _ => false,
        }
    }

    fn contains_type_param(&self, type_params: &[String]) -> bool {
        match self {
            Self::Nominal { name, args } => {
                if args.is_empty() && type_params.iter().any(|param| param == name) {
                    return true;
                }
                args.iter().any(|arg| arg.contains_type_param(type_params))
            }
            Self::List(item) | Self::Map(item) => item.contains_type_param(type_params),
            _ => false,
        }
    }

    fn format(&self) -> String {
        match self {
            Self::Bool => "bool".into(),
            Self::Int => "int".into(),
            Self::Float => "float".into(),
            Self::String => "string".into(),
            Self::Bytes => "bytes".into(),
            Self::Value => "Value".into(),
            Self::List(item) => format!("list<{}>", item.format()),
            Self::Map(item) => format!("map<string, {}>", item.format()),
            Self::Resource(name) => name.clone(),
            Self::Nominal { name, args } => {
                if args.is_empty() {
                    name.clone()
                } else {
                    let args = args.iter().map(Self::format).collect::<Vec<_>>().join(", ");
                    format!("{name}<{args}>")
                }
            }
        }
    }
}

fn substitute_ctype(ty: &CType, bindings: &BTreeMap<String, CType>) -> CType {
    match ty {
        CType::List(item) => CType::List(Box::new(substitute_ctype(item, bindings))),
        CType::Map(item) => CType::Map(Box::new(substitute_ctype(item, bindings))),
        CType::Nominal { name, args } => {
            if args.is_empty()
                && let Some(replacement) = bindings.get(name)
            {
                return replacement.clone();
            }
            CType::Nominal {
                name: name.clone(),
                args: args
                    .iter()
                    .map(|arg| substitute_ctype(arg, bindings))
                    .collect(),
            }
        }
        other => other.clone(),
    }
}

struct TypeParser<'a> {
    chars: Vec<char>,
    pos: usize,
    params: &'a [String],
    registry: &'a CatalogTypeRegistry,
}

impl<'a> TypeParser<'a> {
    fn new(text: &str, params: &'a [String], registry: &'a CatalogTypeRegistry) -> Self {
        Self {
            chars: text.chars().collect(),
            pos: 0,
            params,
            registry,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.chars.len() && self.chars[self.pos].is_whitespace() {
            self.pos += 1;
        }
    }

    fn peek_char(&mut self) -> Option<char> {
        self.skip_ws();
        self.chars.get(self.pos).copied()
    }

    fn expect(&mut self, expected: char) -> Result<(), String> {
        self.skip_ws();
        if self.pos >= self.chars.len() || self.chars[self.pos] != expected {
            return Err(format!(
                "expected {:?} at position {}",
                expected.to_string(),
                self.pos + 1
            ));
        }
        self.pos += 1;
        Ok(())
    }

    fn identifier(&mut self) -> Result<String, String> {
        self.skip_ws();
        let start = self.pos;
        while self.pos < self.chars.len() {
            let ch = self.chars[self.pos];
            if ch.is_alphanumeric() || ch == '_' {
                self.pos += 1;
            } else {
                break;
            }
        }
        if start == self.pos {
            return Err(format!("expected a type name at position {}", self.pos + 1));
        }
        Ok(self.chars[start..self.pos].iter().collect())
    }

    fn parse_nominal(&mut self, name: &str, arity: usize, depth: usize) -> Result<CType, String> {
        let has_arguments = self.peek_char() == Some('<');
        if arity == 0 {
            if has_arguments {
                return Err(format!("nominal type '{name}' takes no type arguments"));
            }
            return Ok(CType::Nominal {
                name: name.to_string(),
                args: Vec::new(),
            });
        }
        if !has_arguments {
            return Err(format!(
                "nominal type '{name}' expects {arity} type argument(s)"
            ));
        }
        self.expect('<')?;
        let mut args = Vec::with_capacity(arity);
        for index in 0..arity {
            if index > 0 {
                self.expect(',')?;
            }
            let arg = self.parse_type_inner(depth + 1)?;
            if arg.contains_resource() {
                return Err(
                    "resource types cannot be nested in Result or generic type arguments".into(),
                );
            }
            args.push(arg);
        }
        if self.peek_char() == Some(',') {
            return Err(format!(
                "nominal type '{name}' takes exactly {arity} type argument(s)"
            ));
        }
        self.expect('>')?;
        Ok(CType::Nominal {
            name: name.to_string(),
            args,
        })
    }

    fn parse_type_inner(&mut self, depth: usize) -> Result<CType, String> {
        if depth > 128 {
            return Err("type nesting depth exceeds 128".into());
        }
        let name = self.identifier()?;
        if name == "any" {
            return Err("any is retired; use Value instead".into());
        }
        let schema = type_system();
        if schema.is_primitive(&name) {
            if name == schema.dynamic_type {
                return Ok(CType::Value);
            }
            return match name.as_str() {
                "bool" => Ok(CType::Bool),
                "int" => Ok(CType::Int),
                "float" => Ok(CType::Float),
                "string" => Ok(CType::String),
                "bytes" => Ok(CType::Bytes),
                other => Err(format!("unsupported primitive type '{other}'")),
            };
        }
        if schema.is_resource(&name) {
            return Ok(CType::Resource(name));
        }
        if name == "list" {
            self.expect('<')?;
            let item = self.parse_type_inner(depth + 1)?;
            self.expect('>')?;
            if item.contains_resource() {
                return Err("resource types cannot be nested in list or map".into());
            }
            return Ok(CType::List(Box::new(item)));
        }
        if name == "map" {
            self.expect('<')?;
            let key = self.parse_type_inner(depth + 1)?;
            if key != CType::String {
                return Err("map keys must be 'string'".into());
            }
            self.expect(',')?;
            let value = self.parse_type_inner(depth + 1)?;
            self.expect('>')?;
            if value.contains_resource() {
                return Err("resource types cannot be nested in list or map".into());
            }
            return Ok(CType::Map(Box::new(value)));
        }
        if name == "Result" {
            let has_arguments = self.peek_char() == Some('<');
            if !has_arguments {
                return Err("prelude type 'Result' expects 1 type argument: Result<T>".into());
            }
            return self.parse_nominal("Result", 1, depth);
        }
        if name == "Error" {
            let has_arguments = self.peek_char() == Some('<');
            if has_arguments {
                return Err("prelude type 'Error' takes no type arguments".into());
            }
            return Ok(CType::Nominal {
                name: "Error".into(),
                args: Vec::new(),
            });
        }
        if self.params.iter().any(|param| param == &name) {
            if self.peek_char() == Some('<') {
                return Err(format!(
                    "type parameter '{name}' cannot take type arguments"
                ));
            }
            return Ok(CType::Nominal {
                name,
                args: Vec::new(),
            });
        }
        if let Some(arity) = self.registry.arity(&name) {
            return self.parse_nominal(&name, arity, depth);
        }
        Err(format!(
            "unsupported type '{}'; supported types are {}",
            name,
            schema.supported_type_names(self.params, &self.registry.names())
        ))
    }
}

fn parse_ctype(
    text: &str,
    params: &[String],
    registry: &CatalogTypeRegistry,
) -> Result<CType, String> {
    let mut parser = TypeParser::new(text, params, registry);
    let parsed = parser.parse_type_inner(0)?;
    parser.skip_ws();
    if parser.pos < parser.chars.len() {
        return Err(format!(
            "unexpected trailing input at position {}",
            parser.pos + 1
        ));
    }
    Ok(parsed)
}

#[derive(Clone, Debug, Default)]
struct CatalogNominalEntry {
    type_params: Vec<String>,
    alias: Option<CType>,
}

#[derive(Clone, Debug, Default)]
struct CatalogTypeRegistry {
    entries: BTreeMap<String, CatalogNominalEntry>,
}

impl CatalogTypeRegistry {
    fn arity(&self, name: &str) -> Option<usize> {
        self.entries.get(name).map(|entry| entry.type_params.len())
    }

    fn contains(&self, name: &str) -> bool {
        self.entries.contains_key(name)
    }

    fn names(&self) -> Vec<String> {
        self.entries.keys().cloned().collect()
    }

    fn register_placeholder(&mut self, name: &str, type_params: Vec<String>) {
        self.entries.insert(
            name.to_string(),
            CatalogNominalEntry {
                type_params,
                alias: None,
            },
        );
    }

    fn declare_alias(&mut self, name: &str, type_params: Vec<String>, alias: CType) {
        self.entries.insert(
            name.to_string(),
            CatalogNominalEntry {
                type_params,
                alias: Some(alias),
            },
        );
    }

    fn value_class(&self, spec: &CType) -> String {
        self.value_class_inner(spec, &mut Vec::new())
    }

    fn value_class_inner(&self, spec: &CType, stack: &mut Vec<String>) -> String {
        let schema = type_system();
        match spec {
            CType::Nominal { name, args } => {
                if name == "Value" && args.is_empty() {
                    return schema.value_class("Value").unwrap_or("immutable").into();
                }
                if name == "Result" || name == "Error" {
                    return "immutable".into();
                }
                match self.entries.get(name) {
                    Some(entry) => {
                        if let Some(alias) = &entry.alias {
                            if stack.iter().any(|seen| seen == name) {
                                return "immutable".into();
                            }
                            stack.push(name.clone());
                            let bindings: BTreeMap<String, CType> = entry
                                .type_params
                                .iter()
                                .cloned()
                                .zip(args.iter().cloned())
                                .collect();
                            let resolved = substitute_ctype(alias, &bindings);
                            let class = self.value_class_inner(&resolved, stack);
                            stack.pop();
                            class
                        } else {
                            "immutable".into()
                        }
                    }
                    None => "immutable".into(),
                }
            }
            CType::Bool => schema.value_class("bool").unwrap_or("copy").into(),
            CType::Int => schema.value_class("int").unwrap_or("copy").into(),
            CType::Float => schema.value_class("float").unwrap_or("copy").into(),
            CType::String => schema.value_class("string").unwrap_or("immutable").into(),
            CType::Bytes => schema.value_class("bytes").unwrap_or("immutable").into(),
            CType::Value => schema.value_class("Value").unwrap_or("immutable").into(),
            CType::List(_) => schema.value_class("list").unwrap_or("immutable").into(),
            CType::Map(_) => schema.value_class("map").unwrap_or("immutable").into(),
            CType::Resource(name) => schema.value_class(name).unwrap_or("immutable").into(),
        }
    }
}

fn parse_type_params_value(raw: Option<&Value>, context: &str) -> Result<Vec<String>, String> {
    let Some(raw) = raw else {
        return Ok(Vec::new());
    };
    let Some(items) = raw.as_array() else {
        return Err(format!("{context}.typeParams must be an array"));
    };
    let mut params = Vec::with_capacity(items.len());
    let mut seen: HashSet<String> = HashSet::new();
    for (index, item) in items.iter().enumerate() {
        let Some(text) = item.as_str() else {
            return Err(format!(
                "{context}.typeParams[{index}] must be a non-empty string"
            ));
        };
        if text.trim().is_empty() || !is_identifier(text) {
            return Err(format!(
                "{context}.typeParams[{index}]: type parameter '{text}' is not a valid identifier"
            ));
        }
        if is_reserved_type_name(text) {
            return Err(format!(
                "{context}.typeParams[{index}]: type parameter '{text}' {TYPE_PARAM_RESERVED_HINT}"
            ));
        }
        if !seen.insert(text.to_string()) {
            return Err(format!(
                "{context}.typeParams repeats type parameter '{text}'"
            ));
        }
        params.push(text.to_string());
    }
    Ok(params)
}

fn parse_effects_value(raw: Option<&Value>, context: &str) -> Result<Vec<String>, String> {
    let Some(raw) = raw else {
        return Ok(Vec::new());
    };
    let Some(items) = raw.as_array() else {
        return Err(format!("{context}.effects must be an array"));
    };
    let mut effects = Vec::with_capacity(items.len());
    let mut seen = HashSet::new();
    for (index, item) in items.iter().enumerate() {
        let Some(text) = item.as_str() else {
            return Err(format!(
                "{context}.effects[{index}] must be a non-empty string"
            ));
        };
        if !is_effect_label(text) {
            return Err(format!(
                "{context}.effects[{index}]: effect label '{text}' must be dot-separated lowercase identifier segments (e.g. 'fs.read')"
            ));
        }
        if !seen.insert(text.to_string()) {
            return Err(format!("{context}.effects repeats label '{text}'"));
        }
        effects.push(text.to_string());
    }
    Ok(effects)
}

fn parse_invocation_value(
    raw: Option<&Value>,
    context: &str,
    exec: ExecSpec,
) -> Result<NodeInvocation, String> {
    let invocation = match raw {
        None => NodeInvocation::Stateless,
        Some(Value::String(text)) => match text.as_str() {
            "stateless" => NodeInvocation::Stateless,
            "persistent" => NodeInvocation::Persistent,
            _ => {
                return Err(format!(
                    "{context}.invocation must be 'stateless' or 'persistent', got '{text}'"
                ));
            }
        },
        Some(_) => {
            return Err(format!(
                "{context}.invocation must be 'stateless' or 'persistent'"
            ));
        }
    };
    if invocation == NodeInvocation::Persistent && exec.exec_in == 0 && exec.exec_out == 0 {
        return Err(format!(
            "{context}.invocation: persistent invocation requires an exec interface (nonzero exec pins)"
        ));
    }
    Ok(invocation)
}

fn parse_type_constraints_value(
    raw: Option<&Value>,
    context: &str,
    type_params: &[String],
    registry: &CatalogTypeRegistry,
) -> Result<BTreeMap<String, Vec<String>>, String> {
    let Some(raw) = raw else {
        return Ok(BTreeMap::new());
    };
    let Some(obj) = raw.as_object() else {
        return Err(format!("{context}.typeConstraints must be an object"));
    };
    let mut constraints = BTreeMap::new();
    for (param, raw_values) in obj {
        if !type_params.iter().any(|declared| declared == param) {
            return Err(format!(
                "{context}.typeConstraints: constraint for undeclared type parameter '{param}'"
            ));
        }
        let Some(values) = raw_values.as_array() else {
            return Err(format!(
                "{context}.typeConstraints.{param} must be an array of type strings"
            ));
        };
        let mut normalized = Vec::with_capacity(values.len());
        for (index, value) in values.iter().enumerate() {
            let Some(text) = value.as_str() else {
                return Err(format!(
                    "{context}.typeConstraints.{param}[{index}] must be a non-empty string"
                ));
            };
            if text.trim().is_empty() {
                return Err(format!(
                    "{context}.typeConstraints.{param}[{index}] must be a non-empty string"
                ));
            }
            let parsed = parse_ctype(text.trim(), &[], registry).map_err(|message| {
                format!("{context}.typeConstraints.{param}[{index}]: {message}")
            })?;
            normalized.push(parsed.format());
        }
        constraints.insert(param.clone(), normalized);
    }
    Ok(constraints)
}

fn parse_value_class_value(raw: Option<&Value>, context: &str) -> Result<Option<String>, String> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    let Some(text) = raw.as_str() else {
        return Err(format!("{context}.valueClass must be a string"));
    };
    if VALUE_CLASS_NAMES.contains(&text) {
        Ok(Some(text.to_string()))
    } else {
        Err(format!(
            "{context}.valueClass must be one of copy, immutable, shared, affine, linear; got '{text}'"
        ))
    }
}

fn validate_pin_value_class(
    explicit: &Option<String>,
    parsed_type: &CType,
    registry: &CatalogTypeRegistry,
    type_params: &[String],
    context: &str,
) -> Result<(), String> {
    let Some(text) = explicit else {
        return Ok(());
    };
    let class = text.as_str();
    if !matches!(parsed_type, CType::List(_) | CType::Map(_))
        && parsed_type.contains_type_param(type_params)
    {
        if class != "immutable" && class != "copy" {
            return Err(format!(
                "{context}.valueClass: generic/type-parameter pin '{}' supports 'immutable' or 'copy', got '{text}'",
                parsed_type.format()
            ));
        }
        return Ok(());
    }
    let schema = type_system();
    if let CType::Resource(name) = parsed_type {
        let Some(expected) = schema.value_class(name) else {
            return Err(format!(
                "{context}: unknown resource type '{name}' has no value class"
            ));
        };
        if class != expected {
            return Err(format!(
                "{context}.valueClass: resource type '{name}' has fixed valueClass '{expected}', got '{text}'"
            ));
        }
        return Ok(());
    }
    let expected = registry.value_class(parsed_type);
    if class != expected {
        return Err(format!(
            "{context}.valueClass: type '{}' has fixed valueClass '{expected}', got '{text}'",
            parsed_type.format()
        ));
    }
    Ok(())
}

fn parse_field_declarations(raw: &Value, context: &str) -> Result<Vec<TypeField>, String> {
    let Some(items) = raw.as_array() else {
        return Err(format!("{context} must be an array"));
    };
    let mut fields = Vec::with_capacity(items.len());
    let mut seen = HashSet::new();
    for (index, raw_field) in items.iter().enumerate() {
        let field_context = format!("{context}[{index}]");
        let Some(field_obj) = raw_field.as_object() else {
            return Err(format!("{field_context} must be an object"));
        };
        for key in field_obj.keys() {
            if key != "name" && key != "type" {
                return Err(format!("{field_context} has unknown field '{key}'"));
            }
        }
        let name = as_string(field_obj.get("name"))
            .ok_or_else(|| format!("{field_context}.name must be a non-empty string"))?;
        if name.trim().is_empty() {
            return Err(format!("{field_context}.name must be non-empty"));
        }
        if !seen.insert(name.clone()) {
            return Err(format!("{context} repeats field name '{name}'"));
        }
        let data_type = as_string(field_obj.get("type"))
            .ok_or_else(|| format!("{field_context}.type must be a non-empty string"))?;
        fields.push(TypeField { name, data_type });
    }
    Ok(fields)
}

enum RawTypeKind {
    Record(Vec<TypeField>),
    Enum(Vec<(String, Vec<TypeField>)>),
    Alias(String),
}

struct RawTypeDecl {
    name: String,
    type_params: Vec<String>,
    kind: RawTypeKind,
}

fn parse_top_level_types(
    raw: Option<&Value>,
    catalog_path: &str,
    directory: &str,
    issues: &mut Vec<CatalogIssue>,
) -> (CatalogTypeRegistry, Vec<NominalTypeDecl>) {
    let mut registry = CatalogTypeRegistry::default();
    let mut declarations = Vec::new();
    let Some(raw) = raw else {
        return (registry, declarations);
    };
    let Some(entries) = raw.as_object() else {
        issues.push(CatalogIssue {
            catalog_path: catalog_path.to_string(),
            directory: directory.to_string(),
            message: "catalog.types must be an object".into(),
            severity: Severity::Error,
        });
        return (registry, declarations);
    };
    let mut raw_types: Vec<RawTypeDecl> = Vec::new();
    for (name, raw_entry) in entries {
        let context = format!("types.{name}");
        let push_issue = |issues: &mut Vec<CatalogIssue>, message: String| {
            issues.push(CatalogIssue {
                catalog_path: catalog_path.to_string(),
                directory: directory.to_string(),
                message,
                severity: Severity::Error,
            });
        };
        if name.trim().is_empty() || !is_pascal_type_identifier(name) {
            push_issue(
                issues,
                format!("types: type name '{name}' must be a valid PascalCase identifier"),
            );
            continue;
        }
        if is_reserved_type_name(name) {
            push_issue(
                issues,
                format!("types.{name}: prelude/canonical type '{name}' cannot be redefined"),
            );
            continue;
        }
        let Some(entry) = raw_entry.as_object() else {
            push_issue(issues, format!("{context} must be an object"));
            continue;
        };
        let Some(kind_value) = entry.get("kind") else {
            push_issue(
                issues,
                format!("{context} is missing required field(s): kind"),
            );
            continue;
        };
        let Some(kind_text) = kind_value.as_str() else {
            push_issue(issues, format!("{context}.kind must be a string"));
            continue;
        };
        let type_params = match parse_type_params_value(entry.get("typeParams"), &context) {
            Ok(params) => params,
            Err(message) => {
                push_issue(issues, message);
                Vec::new()
            }
        };
        let check_keys = |required: &[&str],
                          allowed: &[&str],
                          entry: &serde_json::Map<String, Value>|
         -> Option<String> {
            for key in required {
                if !entry.contains_key(*key) {
                    return Some(format!("{context} is missing required field(s): {key}"));
                }
            }
            let mut unknown: Vec<&str> = entry
                .keys()
                .map(String::as_str)
                .filter(|key| !allowed.contains(key))
                .collect();
            unknown.sort_unstable();
            if !unknown.is_empty() {
                return Some(format!(
                    "{context} has unknown field(s): {}",
                    unknown.join(", ")
                ));
            }
            None
        };
        let (raw_kind, model_decl, alias_target) = match kind_text {
            "record" => {
                if let Some(message) = check_keys(
                    &["kind", "fields"],
                    &["kind", "fields", "typeParams"],
                    entry,
                ) {
                    push_issue(issues, message);
                    continue;
                }
                let fields = match parse_field_declarations(
                    entry.get("fields").unwrap_or(&Value::Null),
                    &format!("{context}.fields"),
                ) {
                    Ok(fields) => fields,
                    Err(message) => {
                        push_issue(issues, message);
                        continue;
                    }
                };
                let decl = NominalTypeDecl {
                    name: name.clone(),
                    kind: TypeDeclKind::Record,
                    type_params: type_params.clone(),
                    fields: fields.clone(),
                    variants: Vec::new(),
                    alias_type: None,
                };
                (RawTypeKind::Record(fields), decl, None)
            }
            "enum" => {
                if let Some(message) = check_keys(
                    &["kind", "variants"],
                    &["kind", "variants", "typeParams"],
                    entry,
                ) {
                    push_issue(issues, message);
                    continue;
                }
                let raw_variants = entry.get("variants").unwrap_or(&Value::Null);
                let Some(items) = raw_variants.as_array() else {
                    push_issue(issues, format!("{context}.variants must be an array"));
                    continue;
                };
                let mut variants = Vec::with_capacity(items.len());
                let mut seen_variants = HashSet::new();
                let mut model_variants = Vec::with_capacity(items.len());
                let mut failed = false;
                for (index, raw_variant) in items.iter().enumerate() {
                    let variant_context = format!("{context}.variants[{index}]");
                    let Some(variant_obj) = raw_variant.as_object() else {
                        push_issue(issues, format!("{variant_context} must be an object"));
                        failed = true;
                        break;
                    };
                    let mut keys_ok = true;
                    if !variant_obj.contains_key("name") {
                        push_issue(
                            issues,
                            format!("{variant_context} is missing required field(s): name"),
                        );
                        failed = true;
                        keys_ok = false;
                    }
                    for key in variant_obj.keys() {
                        if key != "name" && key != "fields" {
                            push_issue(
                                issues,
                                format!("{variant_context} has unknown field '{key}'"),
                            );
                            failed = true;
                            keys_ok = false;
                        }
                    }
                    if !keys_ok {
                        break;
                    }
                    let Some(variant_name) = as_string(variant_obj.get("name")) else {
                        push_issue(
                            issues,
                            format!("{variant_context}.name must be a non-empty string"),
                        );
                        failed = true;
                        break;
                    };
                    if !seen_variants.insert(variant_name.clone()) {
                        push_issue(
                            issues,
                            format!("{context}.variants repeats variant name '{variant_name}'"),
                        );
                        failed = true;
                        break;
                    }
                    let fields = match variant_obj.get("fields") {
                        None | Some(Value::Null) => Vec::new(),
                        Some(raw_fields) => match parse_field_declarations(
                            raw_fields,
                            &format!("{variant_context}.fields"),
                        ) {
                            Ok(fields) => fields,
                            Err(message) => {
                                push_issue(issues, message);
                                failed = true;
                                break;
                            }
                        },
                    };
                    model_variants.push(EnumVariantDecl {
                        name: variant_name.clone(),
                        fields: fields.clone(),
                    });
                    variants.push((variant_name, fields));
                }
                if failed {
                    continue;
                }
                let decl = NominalTypeDecl {
                    name: name.clone(),
                    kind: TypeDeclKind::Enum,
                    type_params: type_params.clone(),
                    fields: Vec::new(),
                    variants: model_variants,
                    alias_type: None,
                };
                (RawTypeKind::Enum(variants), decl, None)
            }
            "alias" => {
                if let Some(message) =
                    check_keys(&["kind", "type"], &["kind", "type", "typeParams"], entry)
                {
                    push_issue(issues, message);
                    continue;
                }
                let Some(target) = as_string(entry.get("type")) else {
                    push_issue(issues, format!("{context}.type must be a non-empty string"));
                    continue;
                };
                let decl = NominalTypeDecl {
                    name: name.clone(),
                    kind: TypeDeclKind::Alias,
                    type_params: type_params.clone(),
                    fields: Vec::new(),
                    variants: Vec::new(),
                    alias_type: Some(target.clone()),
                };
                (RawTypeKind::Alias(target.clone()), decl, Some(target))
            }
            other => {
                push_issue(
                    issues,
                    format!("{context}.kind must be 'record', 'enum', or 'alias', got '{other}'"),
                );
                continue;
            }
        };
        let _ = alias_target;
        registry.register_placeholder(name, type_params.clone());
        declarations.push(model_decl);
        raw_types.push(RawTypeDecl {
            name: name.clone(),
            type_params,
            kind: raw_kind,
        });
    }

    for decl in &raw_types {
        let name = decl.name.clone();
        let context = format!("types.{name}");
        let push_issue = |issues: &mut Vec<CatalogIssue>, message: String| {
            issues.push(CatalogIssue {
                catalog_path: catalog_path.to_string(),
                directory: directory.to_string(),
                message,
                severity: Severity::Error,
            });
        };
        let mut parse_type = |text: &str, field_context: &str| -> Option<CType> {
            match parse_ctype(text.trim(), &decl.type_params, &registry) {
                Ok(parsed) => {
                    if parsed.contains_resource() {
                        push_issue(
                            issues,
                            format!(
                                "{field_context}: resource types are not allowed in nominal type declarations"
                            ),
                        );
                        return None;
                    }
                    Some(parsed)
                }
                Err(message) => {
                    push_issue(issues, format!("{field_context}: {message}"));
                    None
                }
            }
        };
        match &decl.kind {
            RawTypeKind::Record(fields) => {
                let mut valid = true;
                for (index, field) in fields.iter().enumerate() {
                    if parse_type(&field.data_type, &format!("{context}.fields[{index}].type"))
                        .is_none()
                    {
                        valid = false;
                    }
                }
                if !valid {
                    // Keep placeholder arity; class falls back to immutable.
                }
            }
            RawTypeKind::Enum(variants) => {
                for (variant_index, (_, fields)) in variants.iter().enumerate() {
                    for (field_index, field) in fields.iter().enumerate() {
                        let field_context = format!(
                            "{context}.variants[{variant_index}].fields[{field_index}].type"
                        );
                        let _ = parse_type(&field.data_type, &field_context);
                    }
                }
            }
            RawTypeKind::Alias(target) => {
                if let Some(parsed) = parse_type(target, &format!("{context}.type")) {
                    registry.declare_alias(&name, decl.type_params.clone(), parsed);
                }
            }
        }
    }
    (registry, declarations)
}

fn parse_script_pin_types(
    inputs: &[PinSpec],
    outputs: &[PinSpec],
    type_params: &[String],
    registry: &CatalogTypeRegistry,
    issues: &mut Vec<NodeIssue>,
) {
    for (side, pins) in [("inputs", inputs), ("outputs", outputs)] {
        for (index, pin) in pins.iter().enumerate() {
            if let Ok(parsed) = parse_ctype(&pin.data_type, type_params, registry)
                && parsed.contains_resource()
            {
                add_issue(
                    issues,
                    IssueSeverity::Error,
                    "invalid-pin",
                    format!(
                        "{side}[{index}].type: resource type '{}' is not allowed on script nodes",
                        pin.data_type
                    ),
                );
            }
        }
    }
}

fn normalize_intrinsic_constraints(intrinsic: &IntrinsicSpec) -> BTreeMap<String, Vec<String>> {
    let registry = CatalogTypeRegistry::default();
    intrinsic
        .type_constraints
        .iter()
        .map(|(param, values)| {
            let normalized = values
                .iter()
                .map(|text| {
                    parse_ctype(text.trim(), &intrinsic.type_params, &registry)
                        .map(|parsed| parsed.format())
                        .unwrap_or_else(|_| text.clone())
                })
                .collect();
            (param.clone(), normalized)
        })
        .collect()
}

fn format_intrinsic_pins(
    pins: &[crate::schema::IntrinsicPin],
    intrinsic: &IntrinsicSpec,
) -> Vec<String> {
    let registry = CatalogTypeRegistry::default();
    pins.iter()
        .map(|pin| {
            let formatted = parse_ctype(&pin.type_name, &intrinsic.type_params, &registry)
                .map(|parsed| parsed.format())
                .unwrap_or_else(|_| pin.type_name.clone());
            format!("{}: {}", pin.name, formatted)
        })
        .collect()
}

fn format_project_pins(
    pins: &[PinSpec],
    registry: &CatalogTypeRegistry,
    type_params: &[String],
) -> Result<Vec<String>, String> {
    pins.iter()
        .map(|pin| {
            let parsed = parse_ctype(&pin.data_type, type_params, registry)?;
            Ok(format!("{}: {}", pin.name, parsed.format()))
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn compare_primitive_pins(
    node_name: &str,
    intrinsic_id: &str,
    side: &str,
    project_pins: &[PinSpec],
    canonical_pins: &[crate::schema::IntrinsicPin],
    intrinsic: &IntrinsicSpec,
    registry: &CatalogTypeRegistry,
    type_params: &[String],
    issues: &mut Vec<NodeIssue>,
) {
    let expected = format_intrinsic_pins(canonical_pins, intrinsic);
    let actual = match format_project_pins(project_pins, registry, type_params) {
        Ok(actual) => actual,
        Err(message) => {
            add_issue(
                issues,
                IssueSeverity::Error,
                "primitive-contract-mismatch",
                format!(
                    "primitive node '{node_name}' intrinsic '{intrinsic_id}' contract mismatch: {side}: {message}"
                ),
            );
            return;
        }
    };
    if expected.len() != actual.len() {
        add_issue(
            issues,
            IssueSeverity::Error,
            "primitive-contract-mismatch",
            format!(
                "primitive node '{node_name}' intrinsic '{intrinsic_id}' contract mismatch: {side} expected [{}], got [{}]",
                expected.join(", "),
                actual.join(", ")
            ),
        );
        return;
    }
    for (index, (expected_pin, actual_pin)) in expected.iter().zip(actual.iter()).enumerate() {
        if expected_pin != actual_pin {
            let (expected_name, expected_type) = expected_pin
                .split_once(": ")
                .unwrap_or((expected_pin.as_str(), ""));
            let (actual_name, actual_type) = actual_pin
                .split_once(": ")
                .unwrap_or((actual_pin.as_str(), ""));
            let detail = if expected_name != actual_name {
                format!("{side}[{index}].name: expected '{expected_name}', got '{actual_name}'")
            } else {
                format!("{side}[{index}].type: expected '{expected_type}', got '{actual_type}'")
            };
            add_issue(
                issues,
                IssueSeverity::Error,
                "primitive-contract-mismatch",
                format!(
                    "primitive node '{node_name}' intrinsic '{intrinsic_id}' contract mismatch: {detail}"
                ),
            );
            return;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn validate_primitive_contract(
    node_name: &str,
    intrinsic_id: &str,
    exec: &ExecSpec,
    inputs: &[PinSpec],
    outputs: &[PinSpec],
    type_params: &[String],
    type_constraints: &BTreeMap<String, Vec<String>>,
    effects: &[String],
    registry: &CatalogTypeRegistry,
    issues: &mut Vec<NodeIssue>,
) {
    let schema = crate::schema::intrinsics();
    let Some(canonical) = schema.get(intrinsic_id) else {
        add_issue(
            issues,
            IssueSeverity::Error,
            "unknown-intrinsic",
            format!("primitive node '{node_name}' references unknown intrinsic '{intrinsic_id}'"),
        );
        return;
    };
    let mismatch = |detail: String| {
        format!(
            "primitive node '{node_name}' intrinsic '{intrinsic_id}' contract mismatch: {detail}"
        )
    };
    if exec.exec_in != canonical.exec.inputs || exec.exec_out != canonical.exec.outputs {
        add_issue(
            issues,
            IssueSeverity::Error,
            "primitive-contract-mismatch",
            mismatch(format!(
                "exec expected in={}, out={}, got in={}, out={}",
                canonical.exec.inputs, canonical.exec.outputs, exec.exec_in, exec.exec_out
            )),
        );
    }
    if type_params != canonical.type_params.as_slice() {
        add_issue(
            issues,
            IssueSeverity::Error,
            "primitive-contract-mismatch",
            mismatch(format!(
                "typeParams expected {:?}, got {:?}",
                canonical.type_params, type_params
            )),
        );
    }
    let expected_constraints = normalize_intrinsic_constraints(canonical);
    if type_constraints != &expected_constraints {
        add_issue(
            issues,
            IssueSeverity::Error,
            "primitive-contract-mismatch",
            mismatch(format!(
                "typeConstraints expected {:?}, got {:?}",
                expected_constraints, type_constraints
            )),
        );
    }
    if effects != canonical.effects.as_slice() {
        add_issue(
            issues,
            IssueSeverity::Error,
            "primitive-contract-mismatch",
            mismatch(format!(
                "effects expected {:?}, got {:?}",
                canonical.effects, effects
            )),
        );
    }
    compare_primitive_pins(
        node_name,
        intrinsic_id,
        "inputs",
        inputs,
        &canonical.inputs,
        canonical,
        registry,
        type_params,
        issues,
    );
    compare_primitive_pins(
        node_name,
        intrinsic_id,
        "outputs",
        outputs,
        &canonical.outputs,
        canonical,
        registry,
        type_params,
        issues,
    );
}

fn check_keys(
    obj: &serde_json::Map<String, Value>,
    required: &[&str],
    allowed: &[&str],
    issues: &mut Vec<NodeIssue>,
) {
    let missing: Vec<&str> = required
        .iter()
        .copied()
        .filter(|key| !obj.contains_key(*key))
        .collect();
    if !missing.is_empty() {
        add_issue(
            issues,
            IssueSeverity::Error,
            "missing-fields",
            format!("missing required field(s): {}", missing.join(", ")),
        );
    }
    let mut unknown: Vec<&str> = obj
        .keys()
        .map(String::as_str)
        .filter(|key| !allowed.contains(key))
        .collect();
    unknown.sort_unstable();
    if !unknown.is_empty() {
        add_issue(
            issues,
            IssueSeverity::Error,
            "unknown-fields",
            format!("unknown field(s): {}", unknown.join(", ")),
        );
    }
}

fn non_negative_int(value: Option<&Value>) -> Option<usize> {
    value
        .and_then(Value::as_u64)
        .and_then(|value| usize::try_from(value).ok())
}

fn parse_exec(raw: Option<&Value>, issues: &mut Vec<NodeIssue>) -> ExecSpec {
    let Some(obj) = raw.and_then(Value::as_object) else {
        add_issue(
            issues,
            IssueSeverity::Error,
            "invalid-exec",
            "exec must be an object".into(),
        );
        return ExecSpec::default();
    };
    for key in obj.keys() {
        if key != "in" && key != "out" {
            add_issue(
                issues,
                IssueSeverity::Error,
                "unknown-fields",
                format!("exec has unknown field '{key}'"),
            );
        }
    }
    let exec_in = match non_negative_int(obj.get("in")) {
        Some(value) => value,
        None => {
            add_issue(
                issues,
                IssueSeverity::Error,
                "invalid-exec",
                "exec.in must be a non-negative integer".into(),
            );
            0
        }
    };
    let exec_out = match non_negative_int(obj.get("out")) {
        Some(value) => value,
        None => {
            add_issue(
                issues,
                IssueSeverity::Error,
                "invalid-exec",
                "exec.out must be a non-negative integer".into(),
            );
            0
        }
    };
    ExecSpec { exec_in, exec_out }
}

fn is_canonical_coercible_type(ty: &CType) -> bool {
    match ty {
        CType::Bool | CType::Int | CType::Float | CType::String | CType::Bytes | CType::Value => {
            true
        }
        CType::List(item) | CType::Map(item) => is_canonical_coercible_type(item),
        CType::Resource(_) | CType::Nominal { .. } => false,
    }
}

fn parse_pins(
    raw: Option<&Value>,
    field: &str,
    issues: &mut Vec<NodeIssue>,
    allow_defaults: bool,
    allow_mocks: bool,
    registry: &CatalogTypeRegistry,
    type_params: &[String],
) -> Vec<PinSpec> {
    let Some(items) = raw.and_then(Value::as_array) else {
        add_issue(
            issues,
            IssueSeverity::Error,
            "invalid-pins",
            format!("{field} must be an array"),
        );
        return Vec::new();
    };
    let mut pins = Vec::new();
    let mut seen = HashSet::new();
    for (index, value) in items.iter().enumerate() {
        let context = format!("{field}[{index}]");
        let Some(obj) = value.as_object() else {
            add_issue(
                issues,
                IssueSeverity::Error,
                "invalid-pin",
                format!("{context} must be an object"),
            );
            continue;
        };
        for key in obj.keys() {
            if key != "name"
                && key != "type"
                && key != "default"
                && key != "mock"
                && key != "valueClass"
            {
                add_issue(
                    issues,
                    IssueSeverity::Error,
                    "unknown-fields",
                    format!("{context} has unknown field '{key}'"),
                );
            }
        }
        let name = as_string(obj.get("name"));
        let data_type = as_string(obj.get("type"));
        if name.is_none() {
            add_issue(
                issues,
                IssueSeverity::Error,
                "invalid-pin",
                format!("{context}.name must be a non-empty string"),
            );
        }
        if data_type.is_none() {
            add_issue(
                issues,
                IssueSeverity::Error,
                "invalid-pin",
                format!("{context}.type must be a non-empty string"),
            );
        }
        let (Some(name), Some(data_type)) = (name, data_type) else {
            continue;
        };
        if !seen.insert(name.clone()) {
            add_issue(
                issues,
                IssueSeverity::Error,
                "duplicate-pin",
                format!("{field} has duplicate pin name '{name}'"),
            );
        }
        let parsed_type = match parse_ctype(&data_type, type_params, registry) {
            Ok(parsed) => Some(parsed),
            Err(message) => {
                add_issue(
                    issues,
                    IssueSeverity::Error,
                    "invalid-type",
                    format!("{context}.type: {message}"),
                );
                None
            }
        };
        let value_class = match parse_value_class_value(obj.get("valueClass"), &context) {
            Ok(value_class) => {
                if let (Some(parsed), Some(explicit)) = (parsed_type.as_ref(), value_class.as_ref())
                    && let Err(message) = validate_pin_value_class(
                        &Some(explicit.clone()),
                        parsed,
                        registry,
                        type_params,
                        &context,
                    )
                {
                    add_issue(issues, IssueSeverity::Error, "invalid-value-class", message);
                }
                value_class
            }
            Err(message) => {
                add_issue(issues, IssueSeverity::Error, "invalid-value-class", message);
                None
            }
        };
        let mut pin = PinSpec::new(&name, &data_type);
        pin.value_class = value_class;
        if let Some(default) = obj.get("default") {
            if !allow_defaults {
                add_issue(
                    issues,
                    IssueSeverity::Error,
                    "default-not-allowed",
                    format!("{context}.default: defaults are only allowed on input pins"),
                );
            } else if parsed_type.as_ref().is_some_and(CType::contains_resource) {
                add_issue(
                    issues,
                    IssueSeverity::Error,
                    "invalid-default",
                    format!("{context}.default: resource types cannot have default values"),
                );
            } else if parsed_type
                .as_ref()
                .is_some_and(is_canonical_coercible_type)
            {
                match crate::graph_vars::parse_canonical_value_type(&data_type) {
                    Ok(canonical) => {
                        if let Err(error) =
                            crate::graph_vars::coerce_value_for_type(default, &canonical)
                        {
                            add_issue(
                                issues,
                                IssueSeverity::Error,
                                "invalid-default",
                                format!("{context}.default: {error}"),
                            );
                        } else {
                            pin.has_default = Some(true);
                            pin.default = Some(default.clone());
                        }
                    }
                    Err(error) => add_issue(
                        issues,
                        IssueSeverity::Error,
                        "invalid-default",
                        format!("{context}.default: {error}"),
                    ),
                }
            } else {
                // Nominal/prelude/generic values are validated by the compiler's
                // nominal registry; preserve the literal for IDE editing.
                pin.has_default = Some(true);
                pin.default = Some(default.clone());
            }
        }
        if let Some(mock) = obj.get("mock") {
            if allow_defaults {
                add_issue(
                    issues,
                    IssueSeverity::Error,
                    "mock-not-allowed",
                    format!("{context}.mock: mocks are only allowed on output pins"),
                );
            } else if !allow_mocks {
                add_issue(
                    issues,
                    IssueSeverity::Error,
                    "mock-not-allowed",
                    format!("{context}.mock: mocks are only allowed on abstract nodes"),
                );
            } else if parsed_type.as_ref().is_some_and(CType::contains_resource) {
                add_issue(
                    issues,
                    IssueSeverity::Error,
                    "invalid-mock",
                    format!("{context}.mock: resource types cannot have mock values"),
                );
            } else if parsed_type
                .as_ref()
                .is_some_and(is_canonical_coercible_type)
            {
                match crate::graph_vars::parse_canonical_value_type(&data_type) {
                    Ok(canonical) => {
                        if let Err(error) =
                            crate::graph_vars::coerce_value_for_type(mock, &canonical)
                        {
                            add_issue(
                                issues,
                                IssueSeverity::Error,
                                "invalid-mock",
                                format!("{context}.mock: {error}"),
                            );
                        } else {
                            pin.mock = Some(mock.clone());
                        }
                    }
                    Err(error) => add_issue(
                        issues,
                        IssueSeverity::Error,
                        "invalid-mock-type",
                        format!("{context}.mock: output type cannot be mocked: {error}"),
                    ),
                }
            } else {
                pin.mock = Some(mock.clone());
            }
        }
        pins.push(pin);
    }
    pins
}

fn parse_error_spec(
    raw: Option<&Value>,
    issues: &mut Vec<NodeIssue>,
    exec: &ExecSpec,
    outputs: &[PinSpec],
    registry: &CatalogTypeRegistry,
    type_params: &[String],
) -> Option<PinSpec> {
    let raw = raw?;
    if raw.is_null() {
        return None;
    }
    let Some(obj) = raw.as_object() else {
        add_issue(
            issues,
            IssueSeverity::Error,
            "invalid-error",
            "error must be an object or null".into(),
        );
        return None;
    };
    for key in obj.keys() {
        if key != "name" && key != "type" && key != "valueClass" {
            add_issue(
                issues,
                IssueSeverity::Error,
                "unknown-fields",
                format!("error has unknown field '{key}'"),
            );
        }
    }
    let name = as_string(obj.get("name"));
    let data_type = as_string(obj.get("type"));
    if name.is_none() {
        add_issue(
            issues,
            IssueSeverity::Error,
            "invalid-error",
            "error.name must be a non-empty string".into(),
        );
    }
    if data_type.is_none() {
        add_issue(
            issues,
            IssueSeverity::Error,
            "invalid-error",
            "error.type must be a non-empty string".into(),
        );
    }
    let (Some(name), Some(data_type)) = (name, data_type) else {
        return None;
    };
    if outputs.iter().any(|pin| pin.name == name) {
        add_issue(
            issues,
            IssueSeverity::Error,
            "error-name-conflict",
            format!("error.name '{name}' conflicts with an output pin name"),
        );
    }
    if exec.exec_in == 0 && exec.exec_out == 0 {
        add_issue(
            issues,
            IssueSeverity::Error,
            "error-pins-require-exec",
            "error pins require at least one normal exec pin".into(),
        );
    }
    let trimmed_type = data_type.trim();
    let type_valid = trimmed_type == "Error" || trimmed_type == "string";
    if !type_valid {
        add_issue(
            issues,
            IssueSeverity::Error,
            "invalid-error-type",
            format!(
                "error.type: error pins must use structured 'Error' (legacy 'string' is still accepted), got '{data_type}'"
            ),
        );
    }
    let value_class = match parse_value_class_value(obj.get("valueClass"), "error") {
        Ok(value_class) => {
            if let Ok(parsed) = parse_ctype(trimmed_type, type_params, registry)
                && let Err(message) =
                    validate_pin_value_class(&value_class, &parsed, registry, type_params, "error")
            {
                add_issue(issues, IssueSeverity::Error, "invalid-value-class", message);
            }
            value_class
        }
        Err(message) => {
            add_issue(issues, IssueSeverity::Error, "invalid-value-class", message);
            None
        }
    };
    let mut pin = PinSpec::new(&name, &data_type);
    pin.value_class = value_class;
    Some(pin)
}

fn resolve_project_file(
    raw: Option<&Value>,
    field: &str,
    directory: &str,
    file_set: &HashSet<String>,
    issues: &mut Vec<NodeIssue>,
) -> Option<String> {
    let Some(value) = as_string(raw) else {
        add_issue(
            issues,
            IssueSeverity::Error,
            "invalid-path",
            format!("{field} must be a non-empty string"),
        );
        return None;
    };
    if is_absolute_path(&value) {
        add_issue(
            issues,
            IssueSeverity::Error,
            "absolute-path",
            format!("{field} must be a relative path"),
        );
        return None;
    }
    let resolved = resolve_relative(directory, &value);
    if escapes_root(&resolved) {
        add_issue(
            issues,
            IssueSeverity::Error,
            "path-escape",
            format!("{field} must stay inside the project root"),
        );
        return None;
    }
    if !file_set.contains(&resolved) {
        add_issue(
            issues,
            IssueSeverity::Error,
            "missing-file",
            format!("{field}: file not found: {resolved}"),
        );
    }
    Some(resolved)
}

fn parse_node_files(
    raw: Option<&Value>,
    directory: &str,
    existing_paths: &HashSet<String>,
    issues: &mut Vec<NodeIssue>,
) -> Vec<String> {
    let Some(raw) = raw else {
        return Vec::new();
    };
    let Some(items) = raw.as_array() else {
        add_issue(
            issues,
            IssueSeverity::Error,
            "invalid-files",
            "files must be an array of relative paths".into(),
        );
        return Vec::new();
    };
    let mut files = Vec::new();
    for (index, value) in items.iter().enumerate() {
        let context = format!("files[{index}]");
        let Some(value) = value.as_str().filter(|text| !text.trim().is_empty()) else {
            add_issue(
                issues,
                IssueSeverity::Error,
                "invalid-files",
                format!("{context} must be a non-empty string"),
            );
            continue;
        };
        if is_absolute_path(value) {
            add_issue(
                issues,
                IssueSeverity::Error,
                "absolute-path",
                format!("{context} must be a relative path"),
            );
            continue;
        }
        let resolved = resolve_relative(directory, value);
        let stays_inside = if directory.is_empty() {
            resolved != ".." && !resolved.starts_with("../")
        } else {
            resolved == directory || resolved.starts_with(&format!("{directory}/"))
        };
        if !stays_inside {
            add_issue(
                issues,
                IssueSeverity::Error,
                "path-escape",
                format!("{context}: helper path must stay inside the catalog directory"),
            );
            continue;
        }
        if !existing_paths.contains(&resolved) {
            add_issue(
                issues,
                IssueSeverity::Error,
                "missing-file",
                format!("{context}: path not found: {resolved}"),
            );
            continue;
        }
        files.push(resolved);
    }
    files
}

fn parse_node_definition(
    name: &str,
    raw_entry: &Value,
    catalog_path: &str,
    file_set: &HashSet<String>,
    existing_paths: &HashSet<String>,
    registry: &CatalogTypeRegistry,
    document_types: &[NominalTypeDecl],
) -> NodeDefinition {
    let issues = Vec::new();
    let directory = parent_directory(catalog_path);
    let mut definition = NodeDefinition {
        name: name.into(),
        kind: NodeKind::Script,
        abstract_node: false,
        comment: None,
        language: None,
        language_version: None,
        script: None,
        files: Vec::new(),
        graph: None,
        exec: ExecSpec::default(),
        inputs: Vec::new(),
        outputs: Vec::new(),
        error: None,
        intrinsic: None,
        type_params: Vec::new(),
        effects: Vec::new(),
        invocation: NodeInvocation::Stateless,
        type_constraints: BTreeMap::new(),
        types: document_types.to_vec(),
        catalog_path: Some(catalog_path.into()),
        fragment_path: None,
        directory,
        issues,
    };
    if name.trim().is_empty() {
        add_issue(
            &mut definition.issues,
            IssueSeverity::Error,
            "invalid-node-name",
            "node name must be non-empty".into(),
        );
    }
    if RESERVED_NAMES.contains(&name) {
        add_issue(
            &mut definition.issues,
            IssueSeverity::Error,
            "reserved-node-name",
            format!("node name '{name}' is reserved for a built-in node"),
        );
    }
    let Some(entry) = raw_entry.as_object() else {
        add_issue(
            &mut definition.issues,
            IssueSeverity::Error,
            "invalid-node",
            "node metadata must be an object".into(),
        );
        return definition;
    };
    if let Some(raw_kind) = entry.get("kind") {
        if raw_kind.is_null() {
            definition.kind = NodeKind::Script;
        } else {
            match raw_kind.as_str() {
                Some("script") => definition.kind = NodeKind::Script,
                Some("graph") => definition.kind = NodeKind::Graph,
                Some("primitive") => definition.kind = NodeKind::Primitive,
                _ => {
                    definition.kind = NodeKind::Script;
                    add_issue(
                        &mut definition.issues,
                        IssueSeverity::Error,
                        "invalid-kind",
                        "kind must be 'script', 'graph', or 'primitive'".into(),
                    );
                }
            }
        }
    }
    if definition.kind == NodeKind::Primitive {
        for forbidden in PRIMITIVE_FORBIDDEN {
            if entry.contains_key(*forbidden) {
                add_issue(
                    &mut definition.issues,
                    IssueSeverity::Error,
                    "forbidden-field",
                    format!("nodes.{name}: field '{forbidden}' is not allowed on primitive nodes"),
                );
            }
        }
        let mut allowed: Vec<&str> = PRIMITIVE_ALLOWED.to_vec();
        allowed.extend_from_slice(PRIMITIVE_FORBIDDEN);
        check_keys(entry, PRIMITIVE_REQUIRED, &allowed, &mut definition.issues);
    } else {
        let (required, allowed) = match definition.kind {
            NodeKind::Graph => (GRAPH_REQUIRED, GRAPH_ALLOWED),
            _ => (SCRIPT_REQUIRED, SCRIPT_ALLOWED),
        };
        check_keys(entry, required, allowed, &mut definition.issues);
    }
    match entry.get("abstract") {
        None | Some(Value::Null) => {}
        Some(Value::Bool(value)) if definition.kind != NodeKind::Primitive => {
            definition.abstract_node = *value;
        }
        Some(Value::Bool(_)) => {}
        Some(_) => add_issue(
            &mut definition.issues,
            IssueSeverity::Error,
            "invalid-abstract",
            "abstract must be a boolean".into(),
        ),
    }
    match entry.get("comment") {
        None | Some(Value::Null) => {}
        Some(Value::String(text)) => {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                definition.comment = Some(trimmed.to_string());
            }
        }
        Some(_) => add_issue(
            &mut definition.issues,
            IssueSeverity::Error,
            "invalid-comment",
            "comment must be a string".into(),
        ),
    }
    let node_context = format!("nodes.{name}");
    let type_params = match parse_type_params_value(entry.get("typeParams"), &node_context) {
        Ok(params) => {
            for param in &params {
                if registry.contains(param) {
                    add_issue(
                        &mut definition.issues,
                        IssueSeverity::Error,
                        "invalid-type-params",
                        format!(
                            "{node_context}.typeParams: type parameter '{param}' conflicts with declared nominal type '{param}'"
                        ),
                    );
                }
            }
            params
        }
        Err(message) => {
            add_issue(
                &mut definition.issues,
                IssueSeverity::Error,
                "invalid-type-params",
                message,
            );
            Vec::new()
        }
    };
    definition.type_params = type_params.clone();
    definition.exec = parse_exec(entry.get("exec"), &mut definition.issues);
    definition.type_constraints = match parse_type_constraints_value(
        entry.get("typeConstraints"),
        &node_context,
        &type_params,
        registry,
    ) {
        Ok(constraints) => constraints,
        Err(message) => {
            add_issue(
                &mut definition.issues,
                IssueSeverity::Error,
                "invalid-type-constraints",
                message,
            );
            BTreeMap::new()
        }
    };
    definition.effects = match parse_effects_value(entry.get("effects"), &node_context) {
        Ok(effects) => effects,
        Err(message) => {
            add_issue(
                &mut definition.issues,
                IssueSeverity::Error,
                "invalid-effects",
                message,
            );
            Vec::new()
        }
    };
    if definition.exec.exec_in == 0
        && definition.exec.exec_out == 0
        && !definition.effects.is_empty()
    {
        add_issue(
            &mut definition.issues,
            IssueSeverity::Error,
            "invalid-effects",
            format!("{node_context}.effects: pure nodes (exec 0/0) must not declare effects"),
        );
    }
    definition.invocation =
        match parse_invocation_value(entry.get("invocation"), &node_context, definition.exec) {
            Ok(invocation) => invocation,
            Err(message) => {
                add_issue(
                    &mut definition.issues,
                    IssueSeverity::Error,
                    "invalid-invocation",
                    message,
                );
                NodeInvocation::Stateless
            }
        };
    definition.inputs = parse_pins(
        entry.get("inputs"),
        "inputs",
        &mut definition.issues,
        true,
        false,
        registry,
        &type_params,
    );
    definition.outputs = parse_pins(
        entry.get("outputs"),
        "outputs",
        &mut definition.issues,
        false,
        definition.abstract_node,
        registry,
        &type_params,
    );
    if definition.kind == NodeKind::Primitive {
        if entry.get("error").is_some_and(|value| !value.is_null()) {
            add_issue(
                &mut definition.issues,
                IssueSeverity::Error,
                "primitive-error",
                format!(
                    "{node_context}: primitive nodes cannot declare an error pin; intrinsic contracts have no error interface"
                ),
            );
        }
        if definition
            .inputs
            .iter()
            .any(|pin| pin.has_default == Some(true))
            || definition.outputs.iter().any(|pin| pin.mock.is_some())
        {
            add_issue(
                &mut definition.issues,
                IssueSeverity::Error,
                "invalid-primitive-pins",
                format!(
                    "{node_context}: primitive pins cannot declare defaults or mocks; built-in intrinsic contracts are authoritative"
                ),
            );
        }
    } else {
        definition.error = parse_error_spec(
            entry.get("error"),
            &mut definition.issues,
            &definition.exec,
            &definition.outputs,
            registry,
            &type_params,
        );
    }

    if definition.kind == NodeKind::Script {
        definition.language = as_string(entry.get("language"));
        definition.language_version = as_string(entry.get("languageVersion"));
        match definition.language.as_deref() {
            None => add_issue(
                &mut definition.issues,
                IssueSeverity::Error,
                "invalid-language",
                "language must be a non-empty string".into(),
            ),
            Some(language) if language != "python" && language != "rust" => add_issue(
                &mut definition.issues,
                IssueSeverity::Error,
                "invalid-language",
                format!("language '{language}' is not supported (expected 'python' or 'rust')"),
            ),
            _ => {}
        }
        if definition.language_version.is_none() {
            add_issue(
                &mut definition.issues,
                IssueSeverity::Error,
                "invalid-language-version",
                "languageVersion must be a non-empty string".into(),
            );
        }
        definition.script = resolve_project_file(
            entry.get("script"),
            "script",
            &definition.directory,
            file_set,
            &mut definition.issues,
        );
        definition.files = parse_node_files(
            entry.get("files"),
            &definition.directory,
            existing_paths,
            &mut definition.issues,
        );
        parse_script_pin_types(
            &definition.inputs,
            &definition.outputs,
            &definition.type_params,
            registry,
            &mut definition.issues,
        );
        return definition;
    }

    if definition.kind == NodeKind::Primitive {
        if let Some(raw_intrinsic) = entry.get("intrinsic") {
            match as_string(Some(raw_intrinsic)) {
                Some(intrinsic) => {
                    if !is_intrinsic_identifier(&intrinsic) {
                        add_issue(
                            &mut definition.issues,
                            IssueSeverity::Error,
                            "invalid-intrinsic",
                            format!(
                                "{node_context}.intrinsic: '{intrinsic}' must be a dot-namespaced intrinsic identifier (e.g. 'int.add')"
                            ),
                        );
                    } else {
                        validate_primitive_contract(
                            name,
                            &intrinsic,
                            &definition.exec,
                            &definition.inputs,
                            &definition.outputs,
                            &type_params,
                            &definition.type_constraints,
                            &definition.effects,
                            registry,
                            &mut definition.issues,
                        );
                    }
                    definition.intrinsic = Some(intrinsic);
                }
                None => add_issue(
                    &mut definition.issues,
                    IssueSeverity::Error,
                    "invalid-intrinsic",
                    format!("{node_context}.intrinsic must be a non-empty string"),
                ),
            }
        }
        return definition;
    }

    definition.graph = resolve_project_file(
        entry.get("graph"),
        "graph",
        &definition.directory,
        file_set,
        &mut definition.issues,
    );
    if let Some(graph) = &definition.graph
        && !graph.ends_with(".excalidraw")
    {
        add_issue(
            &mut definition.issues,
            IssueSeverity::Error,
            "invalid-graph-path",
            "graph must point to an .excalidraw file".into(),
        );
    }
    let exec_ok = (definition.exec.exec_in == 0 && definition.exec.exec_out == 0)
        || (definition.exec.exec_in == 1 && definition.exec.exec_out == 1);
    if !exec_ok {
        add_issue(
            &mut definition.issues,
            IssueSeverity::Error,
            "invalid-graph-exec",
            "graph nodes must have exec in/out of 0/0 (pure) or 1/1 (control)".into(),
        );
    }
    if definition.exec.exec_in == 0
        && definition.exec.exec_out == 0
        && definition.outputs.is_empty()
    {
        add_issue(
            &mut definition.issues,
            IssueSeverity::Error,
            "pure-graph-requires-output",
            "pure graph nodes require at least one output".into(),
        );
    }
    definition
}

/// Parsed contents of one `.saber` catalog or fragment document.
#[derive(Clone, Debug, PartialEq)]
pub struct CatalogDocumentParse {
    pub version: u32,
    pub nodes: Vec<NodeDefinition>,
    pub types: Vec<NominalTypeDecl>,
    pub issues: Vec<CatalogIssue>,
}

impl Default for CatalogDocumentParse {
    fn default() -> Self {
        Self {
            version: CATALOG_SCHEMA_VERSION,
            nodes: Vec::new(),
            types: Vec::new(),
            issues: Vec::new(),
        }
    }
}

struct DuplicateKeyCheck;

impl<'de> serde::Deserialize<'de> for DuplicateKeyCheck {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        struct CheckVisitor;

        impl<'de> serde::de::Visitor<'de> for CheckVisitor {
            type Value = DuplicateKeyCheck;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("any JSON value")
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: serde::de::MapAccess<'de>,
            {
                let mut seen: std::collections::BTreeSet<String> =
                    std::collections::BTreeSet::new();
                while let Some(key) = map.next_key::<String>()? {
                    if !seen.insert(key.clone()) {
                        return Err(serde::de::Error::custom(format!("duplicate key '{key}'")));
                    }
                    let _ = map.next_value::<DuplicateKeyCheck>()?;
                }
                Ok(DuplicateKeyCheck)
            }

            fn visit_seq<A>(self, mut seq: A) -> Result<Self::Value, A::Error>
            where
                A: serde::de::SeqAccess<'de>,
            {
                while seq.next_element::<DuplicateKeyCheck>()?.is_some() {}
                Ok(DuplicateKeyCheck)
            }

            fn visit_bool<E>(self, _: bool) -> Result<Self::Value, E> {
                Ok(DuplicateKeyCheck)
            }
            fn visit_i64<E>(self, _: i64) -> Result<Self::Value, E> {
                Ok(DuplicateKeyCheck)
            }
            fn visit_u64<E>(self, _: u64) -> Result<Self::Value, E> {
                Ok(DuplicateKeyCheck)
            }
            fn visit_f64<E>(self, _: f64) -> Result<Self::Value, E> {
                Ok(DuplicateKeyCheck)
            }
            fn visit_str<E>(self, _: &str) -> Result<Self::Value, E> {
                Ok(DuplicateKeyCheck)
            }
            fn visit_string<E>(self, _: String) -> Result<Self::Value, E> {
                Ok(DuplicateKeyCheck)
            }
            fn visit_unit<E>(self) -> Result<Self::Value, E> {
                Ok(DuplicateKeyCheck)
            }
            fn visit_none<E>(self) -> Result<Self::Value, E> {
                Ok(DuplicateKeyCheck)
            }
            fn visit_some<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
            where
                D: serde::Deserializer<'de>,
            {
                DuplicateKeyCheck::deserialize(deserializer)
            }
        }

        deserializer.deserialize_any(CheckVisitor)
    }
}

fn parse_catalog_raw(
    path: &str,
    is_fragment: bool,
    text: &str,
    file_set: &HashSet<String>,
    existing_paths: &HashSet<String>,
) -> CatalogDocumentParse {
    let mut issues: Vec<CatalogIssue> = Vec::new();
    let mut nodes: Vec<NodeDefinition> = Vec::new();
    let directory = parent_directory(path);
    let data: Value = match serde_json::from_str(text) {
        Ok(data) => data,
        Err(error) => {
            issues.push(CatalogIssue {
                catalog_path: path.to_string(),
                directory,
                message: format!("invalid JSON: {error}"),
                severity: Severity::Error,
            });
            return CatalogDocumentParse {
                version: CATALOG_SCHEMA_VERSION,
                nodes,
                types: Vec::new(),
                issues,
            };
        }
    };
    if let Err(error) = serde_json::from_str::<DuplicateKeyCheck>(text) {
        issues.push(CatalogIssue {
            catalog_path: path.to_string(),
            directory,
            message: format!("invalid JSON: {error}"),
            severity: Severity::Error,
        });
        return CatalogDocumentParse {
            version: CATALOG_SCHEMA_VERSION,
            nodes,
            types: Vec::new(),
            issues,
        };
    }
    let Some(top) = data.as_object() else {
        issues.push(CatalogIssue {
            catalog_path: path.to_string(),
            directory,
            message: "catalog must be a JSON object".into(),
            severity: Severity::Error,
        });
        return CatalogDocumentParse {
            version: CATALOG_SCHEMA_VERSION,
            nodes,
            types: Vec::new(),
            issues,
        };
    };
    let push_issue = |issues: &mut Vec<CatalogIssue>, message: String| {
        issues.push(CatalogIssue {
            catalog_path: path.to_string(),
            directory: directory.clone(),
            message,
            severity: Severity::Error,
        });
    };
    if top.contains_key("interfaces") {
        push_issue(
            &mut issues,
            "catalog field 'interfaces' is reserved: formal interfaces are a reserved extension and are not accepted in .saber schema v1".into(),
        );
    }
    let mut unknown: Vec<&str> = top
        .keys()
        .map(String::as_str)
        .filter(|key| *key != "interfaces" && !TOP_LEVEL_FIELDS.contains(key))
        .collect();
    unknown.sort_unstable();
    if !unknown.is_empty() {
        push_issue(
            &mut issues,
            format!("catalog has unknown field(s): {}", unknown.join(", ")),
        );
    }
    let mut version = CATALOG_SCHEMA_VERSION;
    if let Some(raw_version) = top.get("version") {
        if raw_version.as_u64() == Some(CATALOG_SCHEMA_VERSION as u64) {
            version = CATALOG_SCHEMA_VERSION;
        } else {
            let rendered =
                serde_json::to_string(raw_version).unwrap_or_else(|_| raw_version.to_string());
            push_issue(
                &mut issues,
                format!(
                    "catalog-version: unsupported .saber catalog schema version {} (expected {})",
                    rendered, CATALOG_SCHEMA_VERSION
                ),
            );
            if let Some(value) = raw_version.as_u64() {
                version = value as u32;
            }
        }
    }
    if let Some(extensions) = top.get("extensions")
        && !extensions.is_object()
    {
        push_issue(&mut issues, "catalog.extensions must be an object".into());
    }
    if is_fragment && top.contains_key("types") {
        push_issue(
            &mut issues,
            "fragment cannot declare top-level types; declare shared nominal types in the directory .saber catalog".into(),
        );
    }
    let Some(raw_nodes) = top.get("nodes") else {
        push_issue(
            &mut issues,
            "catalog is missing required field(s): nodes".into(),
        );
        return CatalogDocumentParse {
            version,
            nodes,
            types: Vec::new(),
            issues,
        };
    };
    let Some(entries) = raw_nodes.as_object() else {
        push_issue(&mut issues, "catalog.nodes must be an object".into());
        return CatalogDocumentParse {
            version,
            nodes,
            types: Vec::new(),
            issues,
        };
    };
    let (registry, document_types) =
        parse_top_level_types(top.get("types"), path, &directory, &mut issues);
    if is_fragment {
        let stem = basename(path)
            .strip_suffix(".saber")
            .unwrap_or_default()
            .to_string();
        if entries.len() != 1 {
            push_issue(
                &mut issues,
                format!(
                    "fragment must contain exactly one node, found {}",
                    entries.len()
                ),
            );
            return CatalogDocumentParse {
                version,
                nodes,
                types: document_types,
                issues,
            };
        }
        let (node_name, raw_entry) = entries.iter().next().expect("one entry");
        if node_name != &stem {
            push_issue(
                &mut issues,
                format!("fragment node name '{node_name}' must match file name '{stem}.saber'"),
            );
            return CatalogDocumentParse {
                version,
                nodes,
                types: document_types,
                issues,
            };
        }
        let mut definition = parse_node_definition(
            node_name,
            raw_entry,
            path,
            file_set,
            existing_paths,
            &registry,
            &document_types,
        );
        let sibling_catalog = if directory.is_empty() {
            SABER_FILE.to_string()
        } else {
            format!("{directory}/{SABER_FILE}")
        };
        definition.catalog_path = Some(sibling_catalog);
        definition.fragment_path = Some(path.to_string());
        nodes.push(definition);
        return CatalogDocumentParse {
            version,
            nodes,
            types: document_types,
            issues,
        };
    }
    for (node_name, raw_entry) in entries {
        nodes.push(parse_node_definition(
            node_name,
            raw_entry,
            path,
            file_set,
            existing_paths,
            &registry,
            &document_types,
        ));
    }
    CatalogDocumentParse {
        version,
        nodes,
        types: document_types,
        issues,
    }
}

/// Parse one `.saber` catalog or fragment document against the project's file list.
///
/// Node definitions are returned in document order. No filesystem access is performed;
/// `entries` supplies the known project paths used for relative-path validation.
pub fn parse_catalog_document(
    catalog_path: &str,
    text: &str,
    entries: &[FileEntry],
) -> CatalogDocumentParse {
    let existing_paths: HashSet<String> = entries
        .iter()
        .map(|entry| entry.relative_path.clone())
        .collect();
    let file_set: HashSet<String> = entries
        .iter()
        .filter(|entry| entry.kind == FileKind::File)
        .map(|entry| entry.relative_path.clone())
        .collect();
    let file_name = basename(catalog_path);
    let is_fragment = file_name != SABER_FILE && file_name.ends_with(".saber");
    parse_catalog_raw(catalog_path, is_fragment, text, &file_set, &existing_paths)
}

/// Load the pure project model from a scanned workspace file list.
///
/// `read_text` is supplied by the host (filesystem or test fixture). Compile
/// checks and `tests` indexing are host/next-phase work and are intentionally
/// absent here.
pub fn load_project_model<F>(files: &WorkspaceFiles, read_text: F) -> ProjectModel
where
    F: Fn(&str) -> Result<String, String>,
{
    let existing_paths: HashSet<String> = files
        .entries
        .iter()
        .map(|entry| entry.relative_path.clone())
        .collect();
    let file_set: HashSet<String> = files
        .entries
        .iter()
        .filter(|entry| entry.kind == FileKind::File)
        .map(|entry| entry.relative_path.clone())
        .collect();
    let mut catalog_paths: Vec<String> = files
        .entries
        .iter()
        .filter(|entry| entry.kind == FileKind::File && entry.name == SABER_FILE)
        .map(|entry| entry.relative_path.clone())
        .collect();
    catalog_paths.sort();
    let mut fragment_paths: Vec<String> = files
        .entries
        .iter()
        .filter(|entry| {
            entry.kind == FileKind::File
                && entry.name != SABER_FILE
                && entry.name.ends_with(".saber")
                && !entry.name.starts_with('.')
        })
        .map(|entry| entry.relative_path.clone())
        .collect();
    fragment_paths.sort();

    let mut catalog_issues: Vec<CatalogIssue> = Vec::new();
    let mut nodes: Vec<NodeDefinition> = Vec::new();
    let mut sources: Vec<(String, bool)> = catalog_paths
        .iter()
        .map(|path| (path.clone(), false))
        .chain(fragment_paths.iter().map(|path| (path.clone(), true)))
        .collect();
    sources.sort_by(|a, b| a.0.cmp(&b.0));

    for (path, is_fragment) in sources {
        let directory = parent_directory(&path);
        let text = match read_text(&path) {
            Ok(text) => text,
            Err(error) => {
                catalog_issues.push(CatalogIssue {
                    catalog_path: path.clone(),
                    directory,
                    message: format!(
                        "cannot read {}: {error}",
                        if is_fragment { "fragment" } else { "catalog" }
                    ),
                    severity: Severity::Error,
                });
                continue;
            }
        };
        let parsed = parse_catalog_raw(&path, is_fragment, &text, &file_set, &existing_paths);
        catalog_issues.extend(parsed.issues);
        nodes.extend(parsed.nodes);
    }

    let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
    for (index, node) in nodes.iter().enumerate() {
        by_name.entry(node.name.clone()).or_default().push(index);
    }
    for (name, indices) in by_name {
        if indices.len() > 1 {
            let origins: Vec<String> = indices
                .iter()
                .map(|index| {
                    let node = &nodes[*index];
                    node.fragment_path
                        .clone()
                        .or_else(|| node.catalog_path.clone())
                        .unwrap_or_default()
                })
                .collect();
            for index in indices {
                add_issue(
                    &mut nodes[index].issues,
                    IssueSeverity::Error,
                    "duplicate-node",
                    format!("duplicate node '{name}' defined in: {}", origins.join(", ")),
                );
            }
        }
    }
    nodes.sort_by(|a, b| {
        a.name.cmp(&b.name).then_with(|| {
            a.catalog_path
                .as_deref()
                .unwrap_or("")
                .cmp(b.catalog_path.as_deref().unwrap_or(""))
        })
    });

    let mut tests_paths: Vec<String> = files
        .entries
        .iter()
        .filter(|entry| entry.kind == FileKind::File && entry.name == TESTS_FILE)
        .map(|entry| entry.relative_path.clone())
        .collect();
    tests_paths.sort();
    let mut test_suites: Vec<NodeTestSuite> = Vec::new();
    for tests_path in tests_paths {
        let directory = parent_directory(&tests_path);
        let catalog_path = sibling_catalog_path(&tests_path);
        let has_catalog = catalog_paths.contains(&catalog_path)
            || nodes
                .iter()
                .any(|node| node.catalog_path.as_deref() == Some(catalog_path.as_str()));
        if !has_catalog {
            catalog_issues.push(CatalogIssue {
                catalog_path: tests_path.clone(),
                directory,
                message: format!("no sibling {SABER_FILE} catalog found for {TESTS_FILE}"),
                severity: Severity::Error,
            });
            continue;
        }
        let text = match read_text(&tests_path) {
            Ok(text) => text,
            Err(error) => {
                catalog_issues.push(CatalogIssue {
                    catalog_path: tests_path.clone(),
                    directory,
                    message: format!("cannot read tests: {error}"),
                    severity: Severity::Error,
                });
                continue;
            }
        };
        let catalog_nodes: Vec<NodeDefinition> = nodes
            .iter()
            .filter(|node| node.catalog_path.as_deref() == Some(catalog_path.as_str()))
            .cloned()
            .collect();
        test_suites.extend(index_test_suites(
            &tests_path,
            &directory,
            &text,
            &catalog_nodes,
            &mut catalog_issues,
        ));
    }
    test_suites.sort_by(|a, b| {
        a.node_name
            .cmp(&b.node_name)
            .then_with(|| a.tests_path.cmp(&b.tests_path))
    });

    let graph_files = files
        .entries
        .iter()
        .filter(|entry| entry.kind == FileKind::File && entry.name.ends_with(".excalidraw"))
        .cloned()
        .collect();

    ProjectModel {
        root: files.root.clone(),
        entries: files.entries.clone(),
        nodes,
        builtins: builtin_nodes(),
        catalog_issues,
        graph_files,
        test_suites,
    }
}

/// Minimal workspace scan of a fixture/project directory for tests and the
/// current Phase 1 app spike. The host crate will own the real scanner.
pub fn scan_workspace_entries(root: &std::path::Path) -> Vec<FileEntry> {
    fn walk(root: &std::path::Path, dir: &std::path::Path, entries: &mut Vec<FileEntry>) {
        let Ok(read_dir) = std::fs::read_dir(dir) else {
            return;
        };
        let mut paths: Vec<_> = read_dir.filter_map(Result::ok).map(|e| e.path()).collect();
        paths.sort();
        for path in paths {
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if matches!(
                name,
                ".git" | ".obsidian" | ".venv" | "venv" | "__pycache__" | "node_modules"
            ) {
                continue;
            }
            let relative = path
                .strip_prefix(root)
                .ok()
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|| name.to_string());
            if path.is_dir() {
                entries.push(FileEntry {
                    relative_path: relative,
                    name: name.to_string(),
                    kind: FileKind::Dir,
                });
                walk(root, &path, entries);
            } else if path.is_file() {
                entries.push(FileEntry {
                    relative_path: relative,
                    name: name.to_string(),
                    kind: FileKind::File,
                });
            }
        }
    }
    let mut entries = Vec::new();
    walk(root, root, &mut entries);
    entries
}

/// Load a project directly from a directory on disk.
pub fn load_project_from_dir(root: &std::path::Path) -> ProjectModel {
    let files = WorkspaceFiles {
        root: root.to_string_lossy().to_string(),
        entries: scan_workspace_entries(root),
    };
    load_project_model(&files, |relative| {
        std::fs::read_to_string(root.join(relative)).map_err(|error| error.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fixture_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../tests/fixtures/project")
    }

    #[test]
    fn loads_fixture_catalog_nodes() {
        let project = load_project_from_dir(&fixture_root());
        assert!(
            project.catalog_issues.is_empty(),
            "{:?}",
            project.catalog_issues
        );
        let names: Vec<&str> = project.nodes.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["increment", "is_negative", "is_positive", "print", "source"]
        );
        let increment = project
            .nodes
            .iter()
            .find(|node| node.name == "increment")
            .unwrap();
        assert!(increment.issues.is_empty(), "{:?}", increment.issues);
        assert_eq!(increment.exec.exec_in, 1);
        assert_eq!(increment.exec.exec_out, 1);
        assert_eq!(increment.inputs[0].name, "x");
        assert_eq!(increment.inputs[0].data_type, "int");
        assert_eq!(increment.script.as_deref(), Some("scripts/math.py"));
        assert_eq!(project.builtins.len(), 19);
    }

    #[test]
    fn loads_sibling_tests_and_reports_unknown_nodes() {
        let files = WorkspaceFiles {
            root: "/project".into(),
            entries: vec![
                FileEntry {
                    relative_path: ".saber".into(),
                    name: ".saber".into(),
                    kind: FileKind::File,
                },
                FileEntry {
                    relative_path: "scripts/math.py".into(),
                    name: "math.py".into(),
                    kind: FileKind::File,
                },
                FileEntry {
                    relative_path: ".tests".into(),
                    name: ".tests".into(),
                    kind: FileKind::File,
                },
                FileEntry {
                    relative_path: "scripts/extra.py".into(),
                    name: "extra.py".into(),
                    kind: FileKind::File,
                },
            ],
        };
        let project = load_project_model(&files, |path| {
            match path {
            ".saber" => Ok(r#"{"nodes":{"increment":{"language":"python","languageVersion":"3.14","script":"scripts/math.py","exec":{"in":1,"out":1},"inputs":[{"name":"x","type":"int"}],"outputs":[{"name":"result","type":"int"}]}}}"#.into()),
            ".tests" => Ok(r#"{"nodes":{"increment":[{"name":"adds","inputs":{"x":1},"outputs":{"result":2}}],"ghost":[]}}"#.into()),
            _ => Ok(String::new()),
        }
        });
        assert_eq!(project.test_suites.len(), 2);
        let increment = project
            .test_suites
            .iter()
            .find(|suite| suite.node_name == "increment")
            .unwrap();
        assert!(increment.issues.is_empty());
        assert_eq!(increment.cases.len(), 1);
        assert_eq!(increment.catalog_path, ".saber");
        assert!(
            project
                .catalog_issues
                .iter()
                .any(|issue| issue.message.contains("unknown node 'ghost'"))
        );
    }
}

#[cfg(test)]
mod catalog_document_parse_tests {
    use super::*;

    #[test]
    fn parses_single_catalog_preserving_document_order() {
        let entries = vec![
            FileEntry {
                relative_path: "scripts/math.py".into(),
                name: "math.py".into(),
                kind: FileKind::File,
            },
            FileEntry {
                relative_path: ".saber".into(),
                name: ".saber".into(),
                kind: FileKind::File,
            },
        ];
        let raw = r#"{
  "nodes": {
    "zeta": {
      "language": "python",
      "languageVersion": "3.14",
      "script": "scripts/math.py",
      "exec": { "in": 0, "out": 0 },
      "inputs": [],
      "outputs": []
    },
    "alpha": {
      "language": "python",
      "languageVersion": "3.14",
      "script": "scripts/math.py",
      "exec": { "in": 0, "out": 0 },
      "inputs": [],
      "outputs": []
    }
  }
}"#;
        let parsed = parse_catalog_document(".saber", raw, &entries);
        assert!(parsed.issues.is_empty(), "{:?}", parsed.issues);
        let names: Vec<&str> = parsed.nodes.iter().map(|node| node.name.as_str()).collect();
        assert_eq!(names, vec!["zeta", "alpha"]);
    }
}

#[cfg(test)]
mod catalog_v1_tests {
    use super::*;
    use crate::model::{FileEntry, FileKind, NodeInvocation, NodeKind, TypeDeclKind};
    use serde_json::json;

    fn file_entries(paths: &[&str]) -> Vec<FileEntry> {
        paths
            .iter()
            .map(|path| FileEntry {
                relative_path: (*path).to_string(),
                name: basename(path),
                kind: FileKind::File,
            })
            .collect()
    }

    fn script_entries() -> Vec<FileEntry> {
        let mut entries = file_entries(&[".saber", "lib.py"]);
        entries.push(FileEntry {
            relative_path: "scripts".into(),
            name: "scripts".into(),
            kind: FileKind::Dir,
        });
        entries
    }

    fn parse(text: &str) -> CatalogDocumentParse {
        parse_catalog_document(".saber", text, &script_entries())
    }

    fn issue_messages(parsed: &CatalogDocumentParse) -> String {
        let mut messages: Vec<String> = parsed.issues.iter().map(|i| i.message.clone()).collect();
        for node in &parsed.nodes {
            messages.extend(node.issues.iter().map(|i| i.message.clone()));
        }
        messages.join("\n")
    }

    #[test]
    fn top_level_version_extensions_interfaces_and_strict_fields() {
        let absent = parse(r#"{"nodes":{}}"#);
        assert!(absent.issues.is_empty(), "{:?}", absent.issues);
        assert_eq!(absent.version, 1);

        let v1 = parse(r#"{"version":1,"nodes":{}}"#);
        assert!(v1.issues.is_empty(), "{:?}", v1.issues);
        assert_eq!(v1.version, 1);

        let v2 = parse(r#"{"version":2,"nodes":{}}"#);
        assert!(
            issue_messages(&v2).contains("catalog-version"),
            "{:?}",
            v2.issues
        );
        assert!(issue_messages(&v2).contains('2'));
        assert_eq!(v2.version, 2);

        let string_version = parse(r#"{"version":"1","nodes":{}}"#);
        assert!(issue_messages(&string_version).contains("catalog-version"));

        let typo = parse(r#"{"nodes":{},"typo":true}"#);
        assert!(issue_messages(&typo).contains("unknown field"));
        assert!(issue_messages(&typo).contains("typo"));

        let extensions =
            parse(r#"{"nodes":{},"extensions":{"x-experimental":{"anything":[1,2,3]}}}"#);
        assert!(extensions.issues.is_empty(), "{:?}", extensions.issues);
        assert_eq!(extensions.nodes.len(), 0);

        let bad_extensions = parse(r#"{"nodes":{},"extensions":[1,2]}"#);
        assert!(issue_messages(&bad_extensions).contains("extensions"));

        let interfaces = parse(r#"{"nodes":{},"interfaces":{}}"#);
        let interfaces_text = issue_messages(&interfaces);
        assert!(interfaces_text.contains("reserved"), "{interfaces_text}");
        assert!(interfaces_text.contains("interfaces"), "{interfaces_text}");

        let duplicate = parse(
            r#"{"nodes":{},"types":{"Point":{"kind":"record","fields":[]},"Point":{"kind":"record","fields":[]}}}"#,
        );
        let duplicate_text = issue_messages(&duplicate);
        assert!(duplicate_text.contains("duplicate"), "{duplicate_text}");
        assert!(duplicate_text.contains("Point"), "{duplicate_text}");
    }

    #[test]
    fn parses_and_validates_nominal_types_recursively() {
        let text = r#"{
  "version": 1,
  "types": {
    "Point": {
      "kind": "record",
      "fields": [
        {"name": "x", "type": "int"},
        {"name": "y", "type": "float"}
      ]
    },
    "Pair": {
      "kind": "record",
      "typeParams": ["A", "B"],
      "fields": [
        {"name": "left", "type": "A"},
        {"name": "right", "type": "B"}
      ]
    },
    "Shape": {
      "kind": "enum",
      "variants": [
        {"name": "Empty"},
        {"name": "Circle", "fields": [{"name": "radius", "type": "float"}]}
      ]
    },
    "Score": {"kind": "alias", "type": "int"},
    "Tree": {
      "kind": "record",
      "fields": [
        {"name": "value", "type": "int"},
        {"name": "children", "type": "list<Tree>"}
      ]
    }
  },
  "nodes": {
    "use": {
      "language": "python",
      "languageVersion": "3.14",
      "script": "lib.py",
      "exec": {"in": 0, "out": 0},
      "inputs": [
        {"name": "x", "type": "Point"},
        {"name": "r", "type": "Result<Point>"},
        {"name": "tree", "type": "Tree"}
      ],
      "outputs": [
        {"name": "pair", "type": "Pair<int, string>"},
        {"name": "shape", "type": "Shape"},
        {"name": "score", "type": "Score"}
      ]
    }
  }
}"#;
        let parsed = parse(text);
        assert!(parsed.issues.is_empty(), "{:?}", parsed.issues);
        let names: Vec<&str> = parsed.types.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, vec!["Point", "Pair", "Shape", "Score", "Tree"]);
        assert_eq!(parsed.types[0].kind, TypeDeclKind::Record);
        assert_eq!(parsed.types[1].type_params, vec!["A", "B"]);
        assert_eq!(parsed.types[2].kind, TypeDeclKind::Enum);
        assert_eq!(parsed.types[2].variants[1].fields[0].name, "radius");
        assert_eq!(parsed.types[3].kind, TypeDeclKind::Alias);
        assert_eq!(parsed.types[3].alias_type.as_deref(), Some("int"));
        assert_eq!(parsed.nodes.len(), 1);
        let node = &parsed.nodes[0];
        assert!(node.issues.is_empty(), "{:?}", node.issues);
        assert_eq!(node.types.len(), 5);
        assert_eq!(node.inputs[0].data_type, "Point");
        assert_eq!(node.outputs[0].data_type, "Pair<int, string>");

        let cases: Vec<(&str, &[&str])> = vec![
            (
                r#"{"types":{"Bad":{"kind":"record","fields":[{"name":"x","type":"Missing"}]}},"nodes":{}}"#,
                &["types.Bad", "Missing"],
            ),
            (
                r#"{"types":{"Box":{"kind":"record","typeParams":["T"],"fields":[{"name":"v","type":"T"}]},"Bad":{"kind":"record","fields":[{"name":"b","type":"Box<int, string>"}]}},"nodes":{}}"#,
                &["types.Bad", "type argument"],
            ),
            (
                r#"{"types":{"Point":{"kind":"record","fields":[]},"Bad":{"kind":"record","fields":[{"name":"p","type":"Point<int>"}]}},"nodes":{}}"#,
                &["Bad", "takes no type arguments"],
            ),
            (
                r#"{"types":{"Bad":{"kind":"record","fields":[{"name":"q","type":"queue"}]}},"nodes":{}}"#,
                &["types.Bad", "resource"],
            ),
            (
                r#"{"types":{"Bad":{"kind":"alias","type":"queue"}},"nodes":{}}"#,
                &["types.Bad", "resource"],
            ),
            (
                r#"{"types":{"Bad":{"kind":"record","fields":[{"name":"x","type":"int"},{"name":"x","type":"int"}]}},"nodes":{}}"#,
                &["types.Bad", "x"],
            ),
            (
                r#"{"types":{"Bad":{"kind":"enum","variants":[{"name":"A"},{"name":"A"}]}},"nodes":{}}"#,
                &["types.Bad", "A"],
            ),
            (
                r#"{"types":{"Value":{"kind":"alias","type":"int"}},"nodes":{}}"#,
                &["Value", "cannot be redefined"],
            ),
            (
                r#"{"types":{"int":{"kind":"alias","type":"int"}},"nodes":{}}"#,
                &["int", "PascalCase"],
            ),
            (
                r#"{"types":{"bad-name":{"kind":"record","fields":[]}},"nodes":{}}"#,
                &["bad-name", "PascalCase"],
            ),
            (
                r#"{"types":{"Point":{"kind":"record","fields":[],"typo":true}},"nodes":{}}"#,
                &["Point", "unknown field"],
            ),
            (
                r#"{"types":{"Point":{"kind":"record","fields":[{"name":"x","type":"int","typo":true}]}},"nodes":{}}"#,
                &["Point", "unknown field"],
            ),
            (
                r#"{"types":{"Point":{"kind":"enum","variants":[{"name":"A","typo":1}]}},"nodes":{}}"#,
                &["Point", "unknown field"],
            ),
            (
                r#"{"types":{"Point":{"kind":"record","typeParams":["T","T"],"fields":[]}},"nodes":{}}"#,
                &["Point", "repeats"],
            ),
        ];
        for (document, needles) in cases {
            let parsed = parse(document);
            let text = issue_messages(&parsed);
            for needle in needles {
                assert!(text.contains(needle), "expected {needle:?} in {text:?}");
            }
        }
    }

    #[test]
    fn primitive_nodes_validate_against_embedded_intrinsic_catalog() {
        let text = r#"{
  "version": 1,
  "nodes": {
    "add_local_alias": {
      "kind": "primitive",
      "intrinsic": "int.add",
      "exec": {"in": 0, "out": 0},
      "inputs": [{"name": "x", "type": "int"}, {"name": "y", "type": "int"}],
      "outputs": [{"name": "sum", "type": "int"}]
    },
    "length": {
      "kind": "primitive",
      "intrinsic": "list.length",
      "exec": {"in": 0, "out": 0},
      "typeParams": ["T"],
      "inputs": [{"name": "list", "type": "list<T>"}],
      "outputs": [{"name": "length", "type": "int"}]
    },
    "less": {
      "kind": "primitive",
      "intrinsic": "less",
      "exec": {"in": 0, "out": 0},
      "typeParams": ["T"],
      "typeConstraints": {"T": ["int", "float", "string", "bytes"]},
      "inputs": [{"name": "left", "type": "T"}, {"name": "right", "type": "T"}],
      "outputs": [{"name": "less", "type": "bool"}]
    }
  }
}"#;
        let parsed = parse(text);
        assert!(parsed.issues.is_empty(), "{:?}", parsed.issues);
        let add = parsed
            .nodes
            .iter()
            .find(|node| node.name == "add_local_alias")
            .unwrap();
        assert_eq!(add.kind, NodeKind::Primitive);
        assert!(add.issues.is_empty(), "{:?}", add.issues);
        assert_eq!(add.intrinsic.as_deref(), Some("int.add"));
        assert_eq!(add.script, None);
        assert_eq!(add.language, None);
        assert!(!add.abstract_node);
        let less = parsed
            .nodes
            .iter()
            .find(|node| node.name == "less")
            .unwrap();
        assert_eq!(less.type_params, vec!["T"]);
        assert_eq!(
            less.type_constraints
                .get("T")
                .map(|values| values.iter().map(String::as_str).collect::<Vec<_>>()),
            Some(vec!["int", "float", "string", "bytes"])
        );

        let valid_add = json!({
            "kind": "primitive",
            "intrinsic": "int.add",
            "exec": {"in": 0, "out": 0},
            "inputs": [{"name": "x", "type": "int"}, {"name": "y", "type": "int"}],
            "outputs": [{"name": "sum", "type": "int"}]
        });
        let mut wrong_exec = valid_add.clone();
        wrong_exec["exec"] = json!({"in": 1, "out": 1});
        let mut wrong_name = valid_add.clone();
        wrong_name["inputs"][0]["name"] = json!("left");
        let mut wrong_type = valid_add.clone();
        wrong_type["inputs"][0]["type"] = json!("float");
        let mut wrong_order = valid_add.clone();
        wrong_order["inputs"] = json!([
            {"name": "y", "type": "int"},
            {"name": "x", "type": "int"}
        ]);
        let mut extra_output = valid_add.clone();
        extra_output["outputs"] = json!([
            {"name": "sum", "type": "int"},
            {"name": "extra", "type": "int"}
        ]);
        let mut with_error = valid_add.clone();
        with_error["error"] = json!({"name": "error", "type": "Error"});
        let mut missing_intrinsic = valid_add.clone();
        missing_intrinsic
            .as_object_mut()
            .unwrap()
            .remove("intrinsic");
        let mut bad_format = valid_add.clone();
        bad_format["intrinsic"] = json!("Int.Add");
        let mut unknown_intrinsic = valid_add.clone();
        unknown_intrinsic["intrinsic"] = json!("int.fly");
        let mut generic_without_params = json!({
            "kind": "primitive",
            "intrinsic": "list.length",
            "exec": {"in": 0, "out": 0},
            "typeParams": [],
            "inputs": [{"name": "list", "type": "list<int>"}],
            "outputs": [{"name": "length", "type": "int"}]
        });
        let _ = &mut generic_without_params;
        let mut constraints_mismatch = json!({
            "kind": "primitive",
            "intrinsic": "less",
            "exec": {"in": 0, "out": 0},
            "typeParams": ["T"],
            "typeConstraints": {"T": ["int", "float"]},
            "inputs": [
                {"name": "left", "type": "T"},
                {"name": "right", "type": "T"}
            ],
            "outputs": [{"name": "less", "type": "bool"}]
        });
        let _ = &mut constraints_mismatch;
        let mut with_language = valid_add.clone();
        with_language["language"] = json!("python");
        let mut with_script = valid_add.clone();
        with_script["script"] = json!("lib.py");
        let mut with_abstract = valid_add.clone();
        with_abstract["abstract"] = json!(true);
        let mut with_default = valid_add.clone();
        with_default["inputs"][0]["default"] = json!(1);
        let mut with_mock = valid_add.clone();
        with_mock["outputs"][0]["mock"] = json!(1);
        let mut with_partial = valid_add.clone();
        with_partial["partial"] = json!(true);
        let mut with_effects = valid_add.clone();
        with_effects["effects"] = json!(["fs.read"]);

        let failure_cases: Vec<(Value, &[&str])> = vec![
            (wrong_exec, &["contract mismatch", "exec expected"]),
            (wrong_name, &["contract mismatch", "inputs[0].name"]),
            (wrong_type, &["contract mismatch", "inputs[0].type"]),
            (wrong_order, &["contract mismatch", "inputs[0].name"]),
            (extra_output, &["contract mismatch", "outputs"]),
            (with_error, &["error pin"]),
            (missing_intrinsic, &["missing required field", "intrinsic"]),
            (bad_format, &["intrinsic", "dot-namespaced"]),
            (unknown_intrinsic, &["unknown intrinsic", "int.fly"]),
            (generic_without_params, &["contract mismatch", "typeParams"]),
            (
                constraints_mismatch,
                &["contract mismatch", "typeConstraints"],
            ),
            (with_language, &["not allowed on primitive", "language"]),
            (with_script, &["not allowed on primitive", "script"]),
            (with_abstract, &["not allowed on primitive", "abstract"]),
            (with_default, &["defaults or mocks"]),
            (with_mock, &["mocks are only allowed on abstract nodes"]),
            (with_partial, &["unknown field", "partial"]),
            (with_effects, &["effects", "pure nodes"]),
        ];
        for (entry, needles) in failure_cases {
            let document = json!({"nodes": {"bad_primitive": entry}}).to_string();
            let parsed = parse(&document);
            let text = issue_messages(&parsed);
            for needle in needles {
                assert!(text.contains(needle), "expected {needle:?} in {text:?}");
            }
        }
    }

    #[test]
    fn node_metadata_effects_invocation_type_params_and_value_classes() {
        let text = r#"{
  "version": 1,
  "types": {
    "Point": {"kind": "record", "fields": [{"name": "x", "type": "int"}]},
    "Score": {"kind": "alias", "type": "int"}
  },
  "nodes": {
    "work": {
      "language": "python",
      "languageVersion": "3.14",
      "script": "lib.py",
      "exec": {"in": 1, "out": 1},
      "typeParams": ["T"],
      "effects": ["fs.read", "time"],
      "invocation": "persistent",
      "inputs": [
        {"name": "x", "type": "T", "valueClass": "immutable"},
        {"name": "point", "type": "Point", "valueClass": "immutable"},
        {"name": "score", "type": "Score", "valueClass": "copy"},
        {"name": "flag", "type": "bool", "valueClass": "copy"},
        {"name": "text", "type": "string", "valueClass": "immutable"}
      ],
      "outputs": [
        {"name": "result", "type": "list<T>", "valueClass": "immutable"}
      ],
      "error": {"name": "error", "type": "Error"}
    },
    "legacy_error": {
      "language": "python",
      "languageVersion": "3.14",
      "script": "lib.py",
      "exec": {"in": 1, "out": 1},
      "inputs": [],
      "outputs": [],
      "error": {"name": "error", "type": "string"}
    }
  }
}"#;
        let parsed = parse(text);
        assert!(parsed.issues.is_empty(), "{:?}", parsed.issues);
        let work = parsed.nodes.iter().find(|n| n.name == "work").unwrap();
        assert!(work.issues.is_empty(), "{:?}", work.issues);
        assert_eq!(work.type_params, vec!["T"]);
        assert_eq!(work.effects, vec!["fs.read", "time"]);
        assert_eq!(work.invocation, NodeInvocation::Persistent);
        assert_eq!(work.inputs[0].value_class.as_deref(), Some("immutable"));
        assert_eq!(work.inputs[2].value_class.as_deref(), Some("copy"));
        assert_eq!(work.outputs[0].value_class.as_deref(), Some("immutable"));
        assert_eq!(work.error.as_ref().unwrap().data_type, "Error");
        let legacy = parsed
            .nodes
            .iter()
            .find(|n| n.name == "legacy_error")
            .unwrap();
        assert_eq!(legacy.error.as_ref().unwrap().data_type, "string");

        let failures: Vec<(Value, &[&str])> = vec![
            (
                json!({"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":0,"out":0},"effects":["time"],"inputs":[],"outputs":[]}}}),
                &["pure nodes", "effects"],
            ),
            (
                json!({"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":0,"out":0},"effects":["fs..read"],"inputs":[],"outputs":[]}}}),
                &["effects", "fs..read"],
            ),
            (
                json!({"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":0,"out":0},"effects":["FS.Read"],"inputs":[],"outputs":[]}}}),
                &["effects", "FS.Read"],
            ),
            (
                json!({"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":0,"out":0},"effects":["time","time"],"inputs":[],"outputs":[]}}}),
                &["effects", "repeats"],
            ),
            (
                json!({"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":1,"out":1},"invocation":"sometimes","inputs":[],"outputs":[]}}}),
                &["invocation", "sometimes"],
            ),
            (
                json!({"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":0,"out":0},"invocation":"persistent","inputs":[],"outputs":[]}}}),
                &["persistent", "exec interface"],
            ),
            (
                json!({"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":0,"out":0},"inputs":[{"name":"x","type":"bool","valueClass":"linear"}],"outputs":[]}}}),
                &["valueClass", "bool", "copy"],
            ),
            (
                json!({"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":0,"out":0},"inputs":[{"name":"x","type":"string","valueClass":"copy"}],"outputs":[]}}}),
                &["valueClass", "string", "immutable"],
            ),
            (
                json!({"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":0,"out":0},"inputs":[{"name":"x","type":"bool","valueClass":"cheap"}],"outputs":[]}}}),
                &["valueClass", "cheap"],
            ),
            (
                json!({"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":0,"out":0},"typeParams":["T"],"inputs":[{"name":"x","type":"T","valueClass":"linear"}],"outputs":[]}}}),
                &["valueClass", "linear"],
            ),
            (
                json!({"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":0,"out":0},"inputs":[{"name":"x","type":"int","valueClass":"copy"},{"name":"x","type":"int"}],"outputs":[]}}}),
                &["duplicate pin name"],
            ),
            (
                json!({"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":1,"out":1},"inputs":[],"outputs":[],"error":{"name":"error","type":"int"}}}}),
                &["error", "Error"],
            ),
            (
                json!({"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":0,"out":0},"typeParams":["T","T"],"inputs":[],"outputs":[]}}}),
                &["typeParams", "T"],
            ),
            (
                json!({"types":{"Point":{"kind":"record","fields":[]}},"nodes":{"use":{"language":"python","languageVersion":"3.14","script":"lib.py","exec":{"in":0,"out":0},"typeParams":["Point"],"inputs":[],"outputs":[]}}}),
                &["typeParams", "Point", "conflicts"],
            ),
        ];
        for (document, needles) in failures {
            let parsed = parse(&document.to_string());
            let text = issue_messages(&parsed);
            for needle in needles {
                assert!(text.contains(needle), "expected {needle:?} in {text:?}");
            }
        }

        let bad_nominal = json!({
            "types": {"Point": {"kind": "record", "fields": [{"name": "x", "type": "int"}]}},
            "nodes": {"use": {"language": "python", "languageVersion": "3.14", "script": "lib.py",
                "exec": {"in": 0, "out": 0},
                "inputs": [{"name": "p", "type": "Point", "valueClass": "copy"}], "outputs": []}}
        });
        let parsed = parse(&bad_nominal.to_string());
        let text = issue_messages(&parsed);
        assert!(text.contains("Point"), "{text}");
        assert!(text.contains("immutable"), "{text}");

        let bad_resource = parse(
            r#"{"nodes":{"wrapper":{"kind":"graph","graph":"inner.excalidraw","exec":{"in":1,"out":1},"inputs":[{"name":"q","type":"queue","valueClass":"linear"}],"outputs":[]}}}"#,
        );
        let text = issue_messages(&bad_resource);
        assert!(text.contains("queue"), "{text}");
        assert!(text.contains("shared"), "{text}");
    }

    #[test]
    fn fragments_reject_top_level_types() {
        let entries = file_entries(&["frag.saber", "lib.py"]);
        let text = r#"{
  "version": 1,
  "types": {"Point": {"kind": "record", "fields": []}},
  "nodes": {
    "frag": {
      "language": "python",
      "languageVersion": "3.14",
      "script": "lib.py",
      "exec": {"in": 0, "out": 0},
      "inputs": [],
      "outputs": []
    }
  }
}"#;
        let parsed = parse_catalog_document("frag.saber", text, &entries);
        let messages = parsed
            .issues
            .iter()
            .map(|issue| issue.message.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            messages.contains("fragment cannot declare top-level types"),
            "{messages}"
        );
        assert_eq!(parsed.nodes.len(), 1);
    }

    #[test]
    fn catalog_writers_preserve_schema_v1_fields() {
        use crate::scaffold::update_catalog_json;
        let existing = r#"{
  "version": 1,
  "extensions": {"x-keep": {"nested": [1, 2, 3]}},
  "types": {
    "Point": {"kind": "record", "fields": [{"name": "x", "type": "int"}]}
  },
  "nodes": {
    "primitive_alias": {
      "kind": "primitive",
      "intrinsic": "int.add",
      "exec": {"in": 0, "out": 0},
      "inputs": [{"name": "x", "type": "int"}, {"name": "y", "type": "int"}],
      "outputs": [{"name": "sum", "type": "int"}]
    },
    "work": {
      "kind": "script",
      "language": "python",
      "languageVersion": "3.14",
      "script": "lib.py",
      "exec": {"in": 1, "out": 1},
      "typeParams": ["T"],
      "effects": ["fs.read"],
      "invocation": "persistent",
      "inputs": [{"name": "x", "type": "Point", "valueClass": "immutable"}],
      "outputs": [{"name": "result", "type": "T", "valueClass": "immutable"}],
      "error": {"name": "error", "type": "Error", "valueClass": "immutable"}
    }
  }
}"#;
        let new_metadata = json!({
            "kind": "script",
            "language": "python",
            "languageVersion": "3.14",
            "script": "lib.py",
            "exec": {"in": 0, "out": 0},
            "inputs": [],
            "outputs": []
        });
        let updated = update_catalog_json(Some(existing), "added", &new_metadata).unwrap();
        let parsed: Value = serde_json::from_str(&updated).unwrap();
        assert_eq!(parsed["version"], 1);
        assert_eq!(parsed["extensions"]["x-keep"]["nested"][2], 3);
        assert_eq!(parsed["types"]["Point"]["kind"], "record");
        assert_eq!(parsed["nodes"]["primitive_alias"]["intrinsic"], "int.add");
        assert_eq!(parsed["nodes"]["work"]["typeParams"][0], "T");
        assert_eq!(parsed["nodes"]["work"]["effects"][0], "fs.read");
        assert_eq!(parsed["nodes"]["work"]["invocation"], "persistent");
        assert_eq!(
            parsed["nodes"]["work"]["inputs"][0]["valueClass"],
            "immutable"
        );
        assert_eq!(parsed["nodes"]["work"]["error"]["type"], "Error");
        assert!(parsed["nodes"]["added"].is_object());

        let fresh = update_catalog_json(None, "fresh", &new_metadata).unwrap();
        let fresh: Value = serde_json::from_str(&fresh).unwrap();
        assert_eq!(fresh["version"], 1);

        let renamed =
            crate::abstract_node::rename_catalog_node_entry(existing, "work", "work2").unwrap();
        let renamed: Value = serde_json::from_str(&renamed).unwrap();
        assert_eq!(renamed["version"], 1);
        assert!(renamed["types"]["Point"].is_object());
        assert_eq!(renamed["extensions"]["x-keep"]["nested"][0], 1);
        assert_eq!(
            renamed["nodes"]["work2"]["inputs"][0]["valueClass"],
            "immutable"
        );
        assert_eq!(renamed["nodes"]["work2"]["effects"][0], "fs.read");

        let removed =
            crate::abstract_node::remove_catalog_node_entry(existing, "primitive_alias").unwrap();
        let removed: Value = serde_json::from_str(&removed).unwrap();
        assert_eq!(removed["version"], 1);
        assert!(removed["types"]["Point"].is_object());
        assert_eq!(removed["extensions"]["x-keep"]["nested"][0], 1);
        assert!(removed["nodes"].get("primitive_alias").is_none());
    }

    #[test]
    fn node_contract_and_abstract_edits_preserve_value_class_and_v1_metadata() {
        use crate::model::ProjectModel;
        use crate::node_contract::{
            NodeContractEditInput, update_existing_node_contract, validate_node_contract_edit,
        };
        use crate::scaffold::PinInput;

        let project = ProjectModel {
            root: "/project".into(),
            entries: vec![
                FileEntry {
                    relative_path: "scripts".into(),
                    name: "scripts".into(),
                    kind: FileKind::Dir,
                },
                FileEntry {
                    relative_path: "lib.py".into(),
                    name: "lib.py".into(),
                    kind: FileKind::File,
                },
            ],
            ..ProjectModel::default()
        };
        let catalog = r#"{
  "version": 1,
  "extensions": {"x-keep": true},
  "types": {"Point": {"kind": "record", "fields": [{"name": "x", "type": "int"}]}},
  "nodes": {
    "work": {
      "kind": "script",
      "language": "python",
      "languageVersion": "3.14",
      "script": "lib.py",
      "exec": {"in": 1, "out": 1},
      "typeParams": ["T"],
      "effects": ["fs.read"],
      "invocation": "persistent",
      "inputs": [{"name": "point", "type": "Point", "default": {"x": 1}, "valueClass": "immutable"}],
      "outputs": [{"name": "result", "type": "T", "valueClass": "immutable"}],
      "error": {"name": "error", "type": "Error", "valueClass": "immutable"}
    }
  }
}"#;
        let parsed = parse(catalog);
        assert!(parsed.issues.is_empty(), "{:?}", parsed.issues);
        let definition = parsed.nodes[0].clone();
        let input = NodeContractEditInput {
            language: "python".into(),
            language_version: "3.14".into(),
            script_file: "lib.py".into(),
            comment: "edited".into(),
            exec_in: 1,
            exec_out: 1,
            inputs: vec![PinInput {
                name: "point".into(),
                data_type: "Point".into(),
                mock: None,
            }],
            outputs: vec![PinInput {
                name: "result".into(),
                data_type: "T".into(),
                mock: None,
            }],
            error_enabled: true,
            error_name: "error".into(),
            error_type: "Error".into(),
        };
        assert!(validate_node_contract_edit(&project, &definition, &input).is_empty());
        let updated = update_existing_node_contract(catalog, &definition, &input).unwrap();
        let value: Value = serde_json::from_str(&updated).unwrap();
        assert_eq!(value["version"], 1);
        assert!(value["types"]["Point"].is_object());
        assert_eq!(value["extensions"]["x-keep"], true);
        let work = &value["nodes"]["work"];
        assert_eq!(work["typeParams"][0], "T");
        assert_eq!(work["effects"][0], "fs.read");
        assert_eq!(work["invocation"], "persistent");
        assert_eq!(work["inputs"][0]["valueClass"], "immutable");
        assert_eq!(work["inputs"][0]["default"]["x"], 1);
        assert_eq!(work["outputs"][0]["valueClass"], "immutable");
        assert_eq!(work["error"]["type"], "Error");
        assert_eq!(work["error"]["valueClass"], "immutable");

        let existing_entry = &value["nodes"]["work"];
        let contract = crate::abstract_node::contract_from_definition(&definition);
        let metadata = crate::abstract_node::apply_contract_to_metadata(
            existing_entry,
            &definition,
            &contract,
        )
        .unwrap();
        let metadata_value = serde_json::to_value(&metadata).unwrap();
        assert_eq!(metadata_value["inputs"][0]["valueClass"], "immutable");
        assert_eq!(metadata_value["outputs"][0]["valueClass"], "immutable");
        assert_eq!(metadata_value["error"]["valueClass"], "immutable");
        assert_eq!(metadata_value["effects"][0], "fs.read");
        assert_eq!(metadata_value["invocation"], "persistent");
    }

    #[test]
    fn embedded_intrinsics_match_compiler_catalog() {
        let schema = crate::schema::intrinsics();
        let ids: Vec<&str> = schema.all().iter().map(|s| s.intrinsic.as_str()).collect();
        assert_eq!(ids.len(), 40);
        assert_eq!(ids.first(), Some(&"bool.not"));
        assert_eq!(ids.last(), Some(&"less"));
        let add = schema.get("int.add").unwrap();
        assert!(add.partial);
        assert_eq!(add.exec.inputs, 0);
        assert_eq!(add.inputs.len(), 2);
        assert_eq!(add.outputs[0].name, "sum");
        let less = schema.get("less").unwrap();
        assert_eq!(less.type_params, vec!["T"]);
        assert_eq!(
            less.type_constraints["T"],
            ["int", "float", "string", "bytes"]
        );
        assert!(schema.get("list.concat").is_none());
    }
}
