//! Node metadata and value-class parsing for `.saber` schema v1.
//!
//! Covers `typeParams`, `effects`, `invocation`, `typeConstraints`, and
//! `valueClass` validation. These checks are intentionally lightweight and
//! local to the IDE; the Saber compiler still performs authoritative
//! validation when a project is checked or run.

use crate::model::{ExecSpec, NodeInvocation, NominalTypeDecl};
use crate::schema::{is_reserved_type_name, type_system};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};

use super::nominal::{CType, CatalogTypeRegistry, parse_ctype};
use super::{is_effect_label, is_identifier};

const TYPE_PARAM_RESERVED_HINT: &str = "cannot shadow a canonical/prelude type";
const VALUE_CLASS_NAMES: &[&str] = &["copy", "immutable", "shared", "affine", "linear"];

/// Value-class selector order used by authoring UIs: `None` is the explicit
/// `Auto` entry (omit `valueClass`), followed by the frozen classes.
pub const VALUE_CLASS_OPTIONS: &[Option<&str>] = &[
    None,
    Some("copy"),
    Some("immutable"),
    Some("shared"),
    Some("affine"),
    Some("linear"),
];

/// Cycle through the value-class selector order. `current` is `None` for
/// `Auto` or an explicit class; `backwards` reverses the direction.
pub fn cycle_value_class(current: Option<&str>, backwards: bool) -> Option<&'static str> {
    let index = VALUE_CLASS_OPTIONS
        .iter()
        .position(|option| *option == current)
        .unwrap_or(0);
    let next = if backwards {
        (index + VALUE_CLASS_OPTIONS.len() - 1) % VALUE_CLASS_OPTIONS.len()
    } else {
        (index + 1) % VALUE_CLASS_OPTIONS.len()
    };
    VALUE_CLASS_OPTIONS[next]
}

/// Validate one effect label: dot-separated lowercase identifier segments
/// (e.g. `fs.read`, `time`, `random`).
pub fn validate_effect_label(label: &str) -> Result<(), String> {
    if is_effect_label(label) {
        Ok(())
    } else {
        Err(format!(
            "effect label '{label}' must be dot-separated lowercase identifier segments (e.g. 'fs.read')"
        ))
    }
}

/// Validate and normalize an effects list. Labels keep their order; duplicates
/// are rejected to mirror `.saber` catalog parsing.
pub fn normalize_effects(effects: &[String]) -> Result<Vec<String>, String> {
    let mut normalized = Vec::with_capacity(effects.len());
    let mut seen = HashSet::new();
    for (index, label) in effects.iter().enumerate() {
        validate_effect_label(label).map_err(|error| format!("effects[{index}]: {error}"))?;
        if !seen.insert(label.clone()) {
            return Err(format!("effects repeats label '{label}'"));
        }
        normalized.push(label.clone());
    }
    Ok(normalized)
}

/// Normalize effects for an exec contract; pure nodes (`exec 0/0`) must not
/// declare any effects.
pub fn normalize_effects_for_exec(
    exec: ExecSpec,
    effects: &[String],
) -> Result<Vec<String>, String> {
    let normalized = normalize_effects(effects)?;
    if exec.exec_in == 0 && exec.exec_out == 0 && !normalized.is_empty() {
        return Err("pure nodes (exec 0/0) must not declare effects".into());
    }
    Ok(normalized)
}

/// Parse a textual invocation value (`stateless` or `persistent`).
pub fn parse_invocation(text: &str) -> Result<NodeInvocation, String> {
    match text {
        "stateless" => Ok(NodeInvocation::Stateless),
        "persistent" => Ok(NodeInvocation::Persistent),
        _ => Err(format!(
            "invocation must be 'stateless' or 'persistent', got '{text}'"
        )),
    }
}

/// Normalize an optional invocation field; absent defaults to stateless.
pub fn normalize_invocation(raw: Option<&str>) -> Result<NodeInvocation, String> {
    match raw {
        None => Ok(NodeInvocation::Stateless),
        Some(text) => parse_invocation(text),
    }
}

/// Validate an invocation choice against a node's kind, abstract modifier, and
/// exec contract. Persistent invocation is script-only, cannot be abstract,
/// and requires `exec { in: 1, out: 1 }`.
pub fn validate_invocation_for_node(
    invocation: NodeInvocation,
    kind: crate::model::NodeKind,
    is_abstract: bool,
    exec: ExecSpec,
) -> Result<(), String> {
    if invocation == NodeInvocation::Stateless {
        return Ok(());
    }
    if kind != crate::model::NodeKind::Script {
        return Err("persistent invocation is supported only for script nodes".into());
    }
    if is_abstract {
        return Err("persistent invocation is not allowed on abstract nodes".into());
    }
    if exec.exec_in != 1 || exec.exec_out != 1 {
        return Err(format!(
            "persistent invocation requires an exec interface of exec {{in: 1, out: 1}} (got {}/{})",
            exec.exec_in, exec.exec_out
        ));
    }
    Ok(())
}

/// Validate a value-class vocabulary name (`copy`, `immutable`, `shared`,
/// `affine`, `linear`).
pub fn validate_value_class_name(class: &str) -> Result<(), String> {
    if VALUE_CLASS_NAMES.contains(&class) {
        Ok(())
    } else {
        Err(format!(
            "valueClass must be one of copy, immutable, shared, affine, linear; got '{class}'"
        ))
    }
}

/// Validate that `class` is an allowed value class for `type_name` given the
/// node's type parameters and catalog nominal declarations.
pub fn validate_pin_value_class_for_type(
    type_name: &str,
    class: &str,
    type_params: &[String],
    types: &[NominalTypeDecl],
) -> Result<(), String> {
    validate_value_class_name(class)?;
    let registry = CatalogTypeRegistry::from_declarations(types);
    let parsed = parse_ctype(type_name.trim(), type_params, &registry)
        .map_err(|message| format!("invalid type '{type_name}': {message}"))?;
    validate_pin_value_class(
        &Some(class.to_string()),
        &parsed,
        &registry,
        type_params,
        "pin",
    )
}

pub(super) fn parse_type_params_value(
    raw: Option<&Value>,
    context: &str,
) -> Result<Vec<String>, String> {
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

pub(super) fn parse_effects_value(
    raw: Option<&Value>,
    context: &str,
) -> Result<Vec<String>, String> {
    let Some(raw) = raw else {
        return Ok(Vec::new());
    };
    let Some(items) = raw.as_array() else {
        return Err(format!("{context}.effects must be an array"));
    };
    let mut labels = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let Some(text) = item.as_str() else {
            return Err(format!(
                "{context}.effects[{index}] must be a non-empty string"
            ));
        };
        labels.push(text.to_string());
    }
    normalize_effects(&labels).map_err(|error| format!("{context}.{error}"))
}

pub(super) fn parse_invocation_value(
    raw: Option<&Value>,
    context: &str,
    exec: ExecSpec,
    kind: crate::model::NodeKind,
    is_abstract: bool,
) -> Result<NodeInvocation, String> {
    let invocation = match raw {
        None => NodeInvocation::Stateless,
        Some(Value::String(text)) => normalize_invocation(Some(text.as_str()))
            .map_err(|error| format!("{context}.{error}"))?,
        Some(_) => {
            return Err(format!(
                "{context}.invocation must be 'stateless' or 'persistent'"
            ));
        }
    };
    validate_invocation_for_node(invocation, kind, is_abstract, exec)
        .map_err(|error| format!("{context}.invocation: {error}"))?;
    Ok(invocation)
}

pub(super) fn parse_type_constraints_value(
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
            if parsed == CType::Dynamic {
                return Err(format!(
                    "{context}.typeConstraints.{param}[{index}]: dynamic pins are not allowed in type constraints"
                ));
            }
            normalized.push(parsed.format());
        }
        constraints.insert(param.clone(), normalized);
    }
    Ok(constraints)
}

pub(super) fn parse_value_class_value(
    raw: Option<&Value>,
    context: &str,
) -> Result<Option<String>, String> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    let Some(text) = raw.as_str() else {
        return Err(format!("{context}.valueClass must be a string"));
    };
    validate_value_class_name(text).map_err(|error| format!("{context}.{error}"))?;
    Ok(Some(text.to_string()))
}

pub(super) fn validate_pin_value_class(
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
    if matches!(parsed_type, CType::Dynamic) {
        return Err(format!(
            "{context}.valueClass: dynamic pins have fixed valueClass 'immutable' and cannot declare valueClass '{text}'"
        ));
    }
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
