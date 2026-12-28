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

pub(super) struct PrimitiveContractCheck<'a> {
    pub(super) node_name: &'a str,
    pub(super) intrinsic_id: &'a str,
    pub(super) exec: &'a ExecSpec,
    pub(super) inputs: &'a [PinSpec],
    pub(super) outputs: &'a [PinSpec],
    pub(super) type_params: &'a [String],
    pub(super) type_constraints: &'a BTreeMap<String, Vec<String>>,
    pub(super) effects: &'a [String],
    pub(super) registry: &'a CatalogTypeRegistry,
    pub(super) issues: &'a mut Vec<NodeIssue>,
}

impl PrimitiveContractCheck<'_> {
    fn mismatch(&self, detail: String) -> String {
        format!(
            "primitive node '{}' intrinsic '{}' contract mismatch: {detail}",
            self.node_name, self.intrinsic_id
        )
    }

    fn compare_pins(
        &mut self,
        side: &str,
        project_pins: &[PinSpec],
        canonical_pins: &[crate::schema::IntrinsicPin],
        intrinsic: &IntrinsicSpec,
    ) {
        let expected = format_intrinsic_pins(canonical_pins, intrinsic);
        let actual = match format_project_pins(project_pins, self.registry, self.type_params) {
            Ok(actual) => actual,
            Err(message) => {
                let detail = format!("{side}: {message}");
                add_issue(
                    self.issues,
                    IssueSeverity::Error,
                    "primitive-contract-mismatch",
                    self.mismatch(detail),
                );
                return;
            }
        };
        if expected.len() != actual.len() {
            let detail = format!(
                "{side} expected [{}], got [{}]",
                expected.join(", "),
                actual.join(", ")
            );
            add_issue(
                self.issues,
                IssueSeverity::Error,
                "primitive-contract-mismatch",
                self.mismatch(detail),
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
                    self.issues,
                    IssueSeverity::Error,
                    "primitive-contract-mismatch",
                    self.mismatch(detail),
                );
                return;
            }
        }
    }
}

pub(super) fn validate_primitive_contract(mut check: PrimitiveContractCheck<'_>) {
    let schema = crate::schema::intrinsics();
    let Some(canonical) = schema.get(check.intrinsic_id) else {
        let node_name = check.node_name;
        let intrinsic_id = check.intrinsic_id;
        add_issue(
            check.issues,
            IssueSeverity::Error,
            "unknown-intrinsic",
            format!("primitive node '{node_name}' references unknown intrinsic '{intrinsic_id}'"),
        );
        return;
    };
    if check.exec.exec_in != canonical.exec.inputs || check.exec.exec_out != canonical.exec.outputs
    {
        let detail = format!(
            "exec expected in={}, out={}, got in={}, out={}",
            canonical.exec.inputs, canonical.exec.outputs, check.exec.exec_in, check.exec.exec_out
        );
        add_issue(
            check.issues,
            IssueSeverity::Error,
            "primitive-contract-mismatch",
            check.mismatch(detail),
        );
    }
    if check.type_params != canonical.type_params.as_slice() {
        let detail = format!(
            "typeParams expected {:?}, got {:?}",
            canonical.type_params, check.type_params
        );
        add_issue(
            check.issues,
            IssueSeverity::Error,
            "primitive-contract-mismatch",
            check.mismatch(detail),
        );
    }
    let expected_constraints = normalize_intrinsic_constraints(canonical);
    if check.type_constraints != &expected_constraints {
        let detail = format!(
            "typeConstraints expected {:?}, got {:?}",
            expected_constraints, check.type_constraints
        );
        add_issue(
            check.issues,
            IssueSeverity::Error,
            "primitive-contract-mismatch",
            check.mismatch(detail),
        );
    }
    if check.effects != canonical.effects.as_slice() {
        let detail = format!(
            "effects expected {:?}, got {:?}",
            canonical.effects, check.effects
        );
        add_issue(
            check.issues,
            IssueSeverity::Error,
            "primitive-contract-mismatch",
            check.mismatch(detail),
        );
    }
    let inputs = check.inputs;
    let outputs = check.outputs;
    check.compare_pins("inputs", inputs, &canonical.inputs, canonical);
    check.compare_pins("outputs", outputs, &canonical.outputs, canonical);
}
