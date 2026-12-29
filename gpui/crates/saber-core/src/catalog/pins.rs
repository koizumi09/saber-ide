//! Exec, pin, default/mock, and error-pin parsing for `.saber` nodes.
//!
//! Performs structural pin validation plus canonical coercion checks for
//! primitive types. Nominal/generic defaults and mocks are preserved for IDE
//! editing and left to the compiler for full validation.

use crate::model::{EmitsOn, ExecSpec, IssueSeverity, NodeIssue, PinSpec};
use serde_json::Value;
use std::collections::HashSet;

use super::metadata::{parse_value_class_value, validate_pin_value_class};
use super::nominal::{CType, CatalogTypeRegistry, parse_ctype};
use super::{add_issue, as_string};

/// Normalize an error pin type. Error pins always carry the structured `Error`
/// prelude value; legacy `"string"` declarations still load and normalize to
/// `"Error"`. Any other type is rejected.
pub fn normalize_error_pin_type(type_name: &str) -> Result<String, String> {
    match type_name.trim() {
        "Error" | "string" => Ok("Error".to_string()),
        "" => Err("error pin type is required".into()),
        other => Err(format!(
            "error pins must use structured 'Error' (legacy 'string' is still accepted), got '{other}'"
        )),
    }
}

fn non_negative_int(value: Option<&Value>) -> Option<usize> {
    value
        .and_then(Value::as_u64)
        .and_then(|value| usize::try_from(value).ok())
}

pub(super) fn parse_exec(raw: Option<&Value>, issues: &mut Vec<NodeIssue>) -> ExecSpec {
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
        CType::Queue(_) | CType::Nominal { .. } | CType::Dynamic => false,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn parse_pins(
    raw: Option<&Value>,
    field: &str,
    issues: &mut Vec<NodeIssue>,
    allow_defaults: bool,
    allow_mocks: bool,
    exec: &ExecSpec,
    exec_out_names: &[String],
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
                && key != "emitsOn"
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
        if let Some(raw_emits) = obj.get("emitsOn") {
            if allow_defaults {
                add_issue(
                    issues,
                    IssueSeverity::Error,
                    "invalid-emits-on",
                    format!("{context}.emitsOn: emitsOn is only allowed on output pins"),
                );
            } else {
                match raw_emits {
                    Value::String(name_text) => {
                        let trimmed = name_text.trim();
                        if trimmed.is_empty() {
                            add_issue(
                                issues,
                                IssueSeverity::Error,
                                "invalid-emits-on",
                                format!("{context}.emitsOn must not be empty"),
                            );
                        } else if exec_out_names.iter().any(|item| item == trimmed) {
                            pin.emits_on = Some(EmitsOn::Name(trimmed.to_string()));
                        } else if exec_out_names.is_empty() {
                            add_issue(
                                issues,
                                IssueSeverity::Error,
                                "invalid-emits-on",
                                format!(
                                    "{context}.emitsOn: '{trimmed}' requires an execOut name array on the node"
                                ),
                            );
                        } else {
                            add_issue(
                                issues,
                                IssueSeverity::Error,
                                "invalid-emits-on",
                                format!(
                                    "{context}.emitsOn: unknown execOut name '{trimmed}' (declared: {})",
                                    exec_out_names.join(", ")
                                ),
                            );
                        }
                    }
                    Value::Number(number) => {
                        let index = number.as_u64().and_then(|v| usize::try_from(v).ok());
                        match index {
                            Some(index) if index < exec.exec_out => {
                                pin.emits_on = Some(EmitsOn::Index(index));
                            }
                            Some(index) => add_issue(
                                issues,
                                IssueSeverity::Error,
                                "invalid-emits-on",
                                format!(
                                    "{context}.emitsOn: exec output index {index} is out of range (node declares {} exec output(s))",
                                    exec.exec_out
                                ),
                            ),
                            None => add_issue(
                                issues,
                                IssueSeverity::Error,
                                "invalid-emits-on",
                                format!(
                                    "{context}.emitsOn must be an execOut name or exec output index"
                                ),
                            ),
                        }
                    }
                    _ => add_issue(
                        issues,
                        IssueSeverity::Error,
                        "invalid-emits-on",
                        format!("{context}.emitsOn must be an execOut name or exec output index"),
                    ),
                }
            }
        }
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
                .is_some_and(|parsed| matches!(parsed, CType::Dynamic))
            {
                add_issue(
                    issues,
                    IssueSeverity::Error,
                    "invalid-default",
                    format!("{context}.default: dynamic pins cannot have default values"),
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
                .is_some_and(|parsed| matches!(parsed, CType::Dynamic))
            {
                add_issue(
                    issues,
                    IssueSeverity::Error,
                    "invalid-mock",
                    format!("{context}.mock: dynamic pins cannot have mock values"),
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

pub(super) fn parse_error_spec(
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
    let normalized_type = match normalize_error_pin_type(&data_type) {
        Ok(normalized) => normalized,
        Err(_) => {
            add_issue(
                issues,
                IssueSeverity::Error,
                "invalid-error-type",
                format!(
                    "error.type: error pins must use structured 'Error' (legacy 'string' is still accepted), got '{data_type}'"
                ),
            );
            data_type.trim().to_string()
        }
    };
    let value_class = match parse_value_class_value(obj.get("valueClass"), "error") {
        Ok(value_class) => {
            if let Ok(parsed) = parse_ctype(&normalized_type, type_params, registry)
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
    let mut pin = PinSpec::new(&name, &normalized_type);
    pin.value_class = value_class;
    Some(pin)
}
