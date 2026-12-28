//! Node metadata and value-class parsing for `.saber` schema v1.
//!
//! Covers `typeParams`, `effects`, `invocation`, `typeConstraints`, and
//! `valueClass` validation. These checks are intentionally lightweight and
//! local to the IDE; the Saber compiler still performs authoritative
//! validation when a project is checked or run.

use crate::model::{ExecSpec, NodeInvocation};
use crate::schema::{is_reserved_type_name, type_system};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};

use super::nominal::{CType, CatalogTypeRegistry, parse_ctype};
use super::{is_effect_label, is_identifier};

const TYPE_PARAM_RESERVED_HINT: &str = "cannot shadow a canonical/prelude type";
const VALUE_CLASS_NAMES: &[&str] = &["copy", "immutable", "shared", "affine", "linear"];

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

pub(super) fn parse_invocation_value(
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
    if VALUE_CLASS_NAMES.contains(&text) {
        Ok(Some(text.to_string()))
    } else {
        Err(format!(
            "{context}.valueClass must be one of copy, immutable, shared, affine, linear; got '{text}'"
        ))
    }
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
