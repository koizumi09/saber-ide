//! Embedded-intrinsic contract validation for `kind: primitive` nodes.
//!
//! Compares primitive catalog entries (exec shape, type parameters, constraints,
//! effects, and input/output pins) against the canonical specs loaded from the
//! shared `schema/intrinsics.json` by `crate::schema`. The compiler remains the
//! authority for runtime and full type-system validation.

use crate::model::{ExecSpec, IssueSeverity, NodeIssue, PinSpec};
use crate::schema::IntrinsicSpec;
use std::collections::BTreeMap;

use super::add_issue;
use super::nominal::{CatalogTypeRegistry, parse_ctype};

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
pub(super) fn validate_primitive_contract(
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
