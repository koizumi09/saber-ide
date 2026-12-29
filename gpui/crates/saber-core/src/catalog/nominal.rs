//! Top-level `.saber` nominal type parsing and validation.
//!
//! Handles the IDE-local canonical type expression parser (`CType`), the
//! catalog nominal registry (records, enums, aliases and their type parameters),
//! and validation of `types` declarations and script-pin resource restrictions.
//! This mirrors the compiler's schema-v1 surface for editor feedback; the
//! compiler remains authoritative for full type checking.

use crate::model::{
    CatalogIssue, EnumVariantDecl, IssueSeverity, NodeIssue, NominalTypeDecl, PinSpec, Severity,
    TypeDeclKind, TypeField,
};
use crate::schema::{is_reserved_type_name, type_system};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};

use super::metadata::parse_type_params_value;
use super::{add_issue, as_string, is_pascal_type_identifier};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CType {
    Bool,
    Int,
    Float,
    String,
    Bytes,
    Value,
    Dynamic,
    List(Box<CType>),
    Map(Box<CType>),
    Queue(Box<CType>),
    Nominal { name: String, args: Vec<CType> },
}

impl CType {
    pub(crate) fn contains_resource(&self) -> bool {
        match self {
            Self::Queue(_) => true,
            Self::List(item) | Self::Map(item) => item.contains_resource(),
            Self::Nominal { args, .. } => args.iter().any(Self::contains_resource),
            _ => false,
        }
    }

    pub(crate) fn contains_type_param(&self, type_params: &[String]) -> bool {
        match self {
            Self::Nominal { name, args } => {
                if args.is_empty() && type_params.iter().any(|param| param == name) {
                    return true;
                }
                args.iter().any(|arg| arg.contains_type_param(type_params))
            }
            Self::List(item) | Self::Map(item) | Self::Queue(item) => {
                item.contains_type_param(type_params)
            }
            _ => false,
        }
    }

    pub(crate) fn format(&self) -> String {
        match self {
            Self::Bool => "bool".into(),
            Self::Int => "int".into(),
            Self::Float => "float".into(),
            Self::String => "string".into(),
            Self::Bytes => "bytes".into(),
            Self::Value => "Value".into(),
            Self::Dynamic => "dynamic".into(),
            Self::List(item) => format!("list<{}>", item.format()),
            Self::Map(item) => format!("map<string, {}>", item.format()),
            Self::Queue(item) => format!("queue<{}>", item.format()),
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
        CType::Queue(item) => CType::Queue(Box::new(substitute_ctype(item, bindings))),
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
    registry: Option<&'a CatalogTypeRegistry>,
}

impl<'a> TypeParser<'a> {
    fn new(text: &str, params: &'a [String], registry: Option<&'a CatalogTypeRegistry>) -> Self {
        Self {
            chars: text.chars().collect(),
            pos: 0,
            params,
            registry,
        }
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
            let arg = self.parse_type_inner(depth + 1)?;
            if arg.contains_resource() {
                return Err(
                    "resource types cannot be nested in list, map, or generic arguments".into(),
                );
            }
            args.push(arg);
            match self.peek_char() {
                Some(',') => self.expect(',')?,
                Some('>') => {
                    self.expect('>')?;
                    break;
                }
                _ => {
                    return Err(format!("expected ',' or '>' at position {}", self.pos + 1));
                }
            }
        }
        Ok(args)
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
        if schema.is_dynamic_pin_type(&name) {
            if depth > 0 {
                return Err(
                    "dynamic pin type is only allowed at the top level (not nested in list, map, Result, or generic arguments)"
                        .into(),
                );
            }
            return Ok(CType::Dynamic);
        }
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
        if name == "callable" || name == "job" {
            return Err(format!(
                "resource type '{name}' was removed; queues are declared as queue<T>"
            ));
        }
        if name == "queue" || schema.is_resource(&name) {
            if self.peek_char() != Some('<') {
                return Err(format!(
                    "resource type '{name}' requires an element type: use queue<T> (bare 'queue' is no longer supported)"
                ));
            }
            self.expect('<')?;
            let element = self.parse_type_inner(depth + 1)?;
            if element.contains_resource() {
                return Err("resource types cannot be nested in queue element types".into());
            }
            self.expect('>')?;
            return Ok(CType::Queue(Box::new(element)));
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
        if let Some(registry) = self.registry {
            if let Some(arity) = registry.arity(&name) {
                return self.parse_nominal(&name, arity, depth);
            }
            return Err(format!(
                "unsupported type '{}'; supported types are {}",
                name,
                schema.supported_type_names(self.params, &registry.names())
            ));
        }
        let args = self.parse_arguments(depth)?;
        // Without catalog type declarations, accept PascalCase nominal names as
        // opaque/late-bound names; lowercase unknown names are rejected.
        if name
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_uppercase())
        {
            return Ok(CType::Nominal { name, args });
        }
        Err(format!(
            "unsupported type '{}'; supported types are bool, int, float, string, bytes, Value, Error, Result<T>, list<T>, map<string, T>, queue<T>, and nominal/type-parameter identifiers",
            name
        ))
    }
}

fn parse_ctype_with_registry(
    text: &str,
    params: &[String],
    registry: Option<&CatalogTypeRegistry>,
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

pub(crate) fn parse_ctype(
    text: &str,
    params: &[String],
    registry: &CatalogTypeRegistry,
) -> Result<CType, String> {
    parse_ctype_with_registry(text, params, Some(registry))
}

/// Context-free parse used for stubs/legacy validation: catalog nominal
/// declarations are unavailable, so PascalCase names are opaque.
pub(crate) fn parse_ctype_opaque(text: &str, params: &[String]) -> Result<CType, String> {
    parse_ctype_with_registry(text, params, None)
}

#[derive(Clone, Debug, Default)]
struct CatalogNominalEntry {
    type_params: Vec<String>,
    alias: Option<CType>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct CatalogTypeRegistry {
    entries: BTreeMap<String, CatalogNominalEntry>,
}

impl CatalogTypeRegistry {
    /// Build a lightweight registry from already-parsed catalog type declarations.
    /// Aliases are parsed best-effort against the declared placeholders; invalid
    /// alias targets keep the placeholder entry.
    pub(crate) fn from_declarations(types: &[NominalTypeDecl]) -> Self {
        let mut registry = Self::default();
        for decl in types {
            registry.register_placeholder(&decl.name, decl.type_params.clone());
        }
        for decl in types {
            if let Some(alias) = &decl.alias_type
                && let Ok(parsed) = parse_ctype(alias.trim(), &decl.type_params, &registry)
                && parsed != CType::Dynamic
            {
                registry.declare_alias(&decl.name, decl.type_params.clone(), parsed);
            }
        }
        registry
    }

    /// Expand transparent nominal aliases recursively; records, enums, and
    /// prelude types stay nominal. Cycles fall back to the nominal name.
    pub(crate) fn expand_aliases(&self, spec: &CType) -> CType {
        self.expand_aliases_inner(spec, &mut Vec::new())
    }

    fn expand_aliases_inner(&self, spec: &CType, stack: &mut Vec<String>) -> CType {
        match spec {
            CType::List(item) => CType::List(Box::new(self.expand_aliases_inner(item, stack))),
            CType::Map(item) => CType::Map(Box::new(self.expand_aliases_inner(item, stack))),
            CType::Queue(item) => CType::Queue(Box::new(self.expand_aliases_inner(item, stack))),
            CType::Nominal { name, args } => {
                let args: Vec<CType> = args
                    .iter()
                    .map(|arg| self.expand_aliases_inner(arg, stack))
                    .collect();
                if matches!(name.as_str(), "Value" | "Result" | "Error") {
                    return CType::Nominal {
                        name: name.clone(),
                        args,
                    };
                }
                let Some(entry) = self.entries.get(name) else {
                    return CType::Nominal {
                        name: name.clone(),
                        args,
                    };
                };
                let Some(alias) = &entry.alias else {
                    return CType::Nominal {
                        name: name.clone(),
                        args,
                    };
                };
                if stack.iter().any(|seen| seen == name) || entry.type_params.len() != args.len() {
                    return CType::Nominal {
                        name: name.clone(),
                        args,
                    };
                }
                let bindings: BTreeMap<String, CType> =
                    entry.type_params.iter().cloned().zip(args).collect();
                let resolved = substitute_ctype(alias, &bindings);
                stack.push(name.clone());
                let expanded = self.expand_aliases_inner(&resolved, stack);
                stack.pop();
                expanded
            }
            other => other.clone(),
        }
    }

    pub(crate) fn arity(&self, name: &str) -> Option<usize> {
        self.entries.get(name).map(|entry| entry.type_params.len())
    }

    pub(crate) fn contains(&self, name: &str) -> bool {
        self.entries.contains_key(name)
    }

    pub(crate) fn names(&self) -> Vec<String> {
        self.entries.keys().cloned().collect()
    }

    pub(crate) fn register_placeholder(&mut self, name: &str, type_params: Vec<String>) {
        self.entries.insert(
            name.to_string(),
            CatalogNominalEntry {
                type_params,
                alias: None,
            },
        );
    }

    pub(crate) fn declare_alias(&mut self, name: &str, type_params: Vec<String>, alias: CType) {
        self.entries.insert(
            name.to_string(),
            CatalogNominalEntry {
                type_params,
                alias: Some(alias),
            },
        );
    }

    pub(super) fn value_class(&self, spec: &CType) -> String {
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
            CType::Dynamic => schema
                .value_class(&schema.dynamic_pin_type)
                .unwrap_or("immutable")
                .into(),
            CType::List(_) => schema.value_class("list").unwrap_or("immutable").into(),
            CType::Map(_) => schema.value_class("map").unwrap_or("immutable").into(),
            CType::Queue(_) => schema.value_class("queue").unwrap_or("shared").into(),
        }
    }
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

pub(super) fn parse_top_level_types(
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
        let (raw_kind, model_decl) = match kind_text {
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
                (RawTypeKind::Record(fields), decl)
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
                (RawTypeKind::Enum(variants), decl)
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
                (RawTypeKind::Alias(target.clone()), decl)
            }
            other => {
                push_issue(
                    issues,
                    format!("{context}.kind must be 'record', 'enum', or 'alias', got '{other}'"),
                );
                continue;
            }
        };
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
                    if parsed == CType::Dynamic {
                        push_issue(
                            issues,
                            format!(
                                "{field_context}: dynamic type is only allowed as a top-level pin type on non-abstract Python script nodes"
                            ),
                        );
                        return None;
                    }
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
                // Invalid field types still keep the placeholder arity; the
                // value class falls back to immutable.
                for (index, field) in fields.iter().enumerate() {
                    let _ =
                        parse_type(&field.data_type, &format!("{context}.fields[{index}].type"));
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

pub(super) fn validate_dynamic_pin_policy(
    sides: &[(&str, &[PinSpec])],
    type_params: &[String],
    registry: &CatalogTypeRegistry,
    allowed: bool,
    reason: &str,
    issues: &mut Vec<NodeIssue>,
) {
    if allowed {
        return;
    }
    for (side, pins) in sides {
        for (index, pin) in pins.iter().enumerate() {
            if let Ok(parsed) = parse_ctype(&pin.data_type, type_params, registry)
                && parsed == CType::Dynamic
            {
                add_issue(
                    issues,
                    IssueSeverity::Error,
                    "dynamic-pin-not-allowed",
                    format!(
                        "{side}[{index}].type: dynamic pins are only allowed on non-abstract Python script nodes ({reason})"
                    ),
                );
            }
        }
    }
}

pub(super) fn parse_script_pin_types(
    language: Option<&str>,
    inputs: &[PinSpec],
    outputs: &[PinSpec],
    type_params: &[String],
    registry: &CatalogTypeRegistry,
    issues: &mut Vec<NodeIssue>,
) {
    for (side, pins) in [("inputs", inputs), ("outputs", outputs)] {
        for (index, pin) in pins.iter().enumerate() {
            let Ok(parsed) = parse_ctype(&pin.data_type, type_params, registry) else {
                continue;
            };
            match &parsed {
                CType::Queue(element) if side == "inputs" => {
                    let format = element.format();
                    match language {
                        Some("python") if format != "Value" => add_issue(
                            issues,
                            IssueSeverity::Error,
                            "invalid-pin",
                            format!(
                                "{side}[{index}].type: Python queue inputs must use queue<Value>, got '{}'",
                                pin.data_type
                            ),
                        ),
                        Some("python") => {}
                        Some("rust") => {
                            let schema = type_system();
                            if format == schema.dynamic_pin_type || format == "dynamic" {
                                add_issue(
                                    issues,
                                    IssueSeverity::Error,
                                    "invalid-pin",
                                    format!(
                                        "{side}[{index}].type: Rust queue element type cannot be dynamic"
                                    ),
                                );
                            }
                        }
                        Some(_) => {}
                        None => {}
                    }
                }
                _ if parsed.contains_resource() => {
                    let reason = if side == "outputs" {
                        "queue capability pins are only allowed on script node inputs"
                    } else {
                        "queue<T> capability pins are only allowed at the top level of script inputs"
                    };
                    add_issue(
                        issues,
                        IssueSeverity::Error,
                        "invalid-pin",
                        format!(
                            "{side}[{index}].type: resource type '{}' is not allowed here ({reason})",
                            pin.data_type
                        ),
                    );
                }
                _ => {}
            }
        }
    }
}
