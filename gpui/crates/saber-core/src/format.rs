//! Pure display formatting for node contracts, pins, and intrinsic entries.
//!
//! These helpers keep inspector, picker, and catalog-card summaries consistent
//! without depending on GPUI or other app state.

use crate::model::{NodeDefinition, NodeInvocation, NominalTypeDecl, PinSpec};
use std::collections::BTreeMap;

/// Display label for a node invocation contract; persistent nodes show a
/// session indicator.
pub fn format_invocation_label(invocation: NodeInvocation) -> &'static str {
    match invocation {
        NodeInvocation::Stateless => "stateless",
        NodeInvocation::Persistent => "persistent session",
    }
}

pub fn format_effects_line(effects: &[String]) -> String {
    if effects.is_empty() {
        "none".into()
    } else {
        effects.join(", ")
    }
}

pub fn format_type_params_line(params: &[String]) -> String {
    params.join(", ")
}

pub fn format_type_constraints_line(constraints: &BTreeMap<String, Vec<String>>) -> String {
    constraints
        .iter()
        .map(|(param, values)| format!("{param}: {}", values.join(" | ")))
        .collect::<Vec<_>>()
        .join("; ")
}

pub fn format_type_names_line(types: &[NominalTypeDecl]) -> String {
    types
        .iter()
        .map(|decl| decl.name.clone())
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn format_pin_spec_text(pins: &[PinSpec]) -> String {
    if pins.is_empty() {
        "—".into()
    } else {
        pins.iter()
            .map(|pin| format!("{}: {}", pin.name, pin.data_type))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

pub fn format_pin_spec_line(pin: &PinSpec) -> String {
    match pin
        .value_class
        .as_deref()
        .map(str::trim)
        .filter(|class| !class.is_empty())
    {
        Some(class) => format!("{}: {} · class: {class}", pin.name, pin.data_type),
        None => format!("{}: {}", pin.name, pin.data_type),
    }
}

/// Readable contract summary for a primitive catalog node.
pub fn format_primitive_contract_summary(definition: &NodeDefinition) -> String {
    let intrinsic = definition
        .intrinsic
        .as_deref()
        .map(str::trim)
        .filter(|intrinsic| !intrinsic.is_empty())
        .unwrap_or("(no intrinsic)");
    let mut parts = vec![
        format!("primitive · {intrinsic}"),
        format!(
            "exec {}/{}",
            definition.exec.exec_in, definition.exec.exec_out
        ),
        format!(
            "({}) → ({})",
            format_pin_spec_text(&definition.inputs),
            format_pin_spec_text(&definition.outputs)
        ),
    ];
    if !definition.type_params.is_empty() {
        parts.push(format!(
            "typeParams: {}",
            format_type_params_line(&definition.type_params)
        ));
    }
    if !definition.type_constraints.is_empty() {
        parts.push(format!(
            "constraints: {}",
            format_type_constraints_line(&definition.type_constraints)
        ));
    }
    if !definition.effects.is_empty() {
        parts.push(format!("effects: {}", definition.effects.join(", ")));
    }
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{NodeKind, TypeDeclKind};

    #[test]
    fn formats_contract_metadata_pins_and_primitive_summary() {
        let definition = NodeDefinition {
            invocation: NodeInvocation::Persistent,
            effects: vec!["fs.read".into(), "time".into()],
            type_params: vec!["T".into(), "U".into()],
            type_constraints: BTreeMap::from([("T".into(), vec!["int".into(), "float".into()])]),
            types: vec![
                NominalTypeDecl {
                    name: "Point".into(),
                    kind: TypeDeclKind::Record,
                    type_params: Vec::new(),
                    fields: Vec::new(),
                    variants: Vec::new(),
                    alias_type: None,
                },
                NominalTypeDecl {
                    name: "Color".into(),
                    kind: TypeDeclKind::Enum,
                    type_params: Vec::new(),
                    fields: Vec::new(),
                    variants: Vec::new(),
                    alias_type: None,
                },
            ],
            inputs: vec![PinSpec {
                value_class: Some("shared".into()),
                ..PinSpec::new("x", "int")
            }],
            outputs: vec![PinSpec {
                value_class: Some("copy".into()),
                ..PinSpec::new("out", "T")
            }],
            error: Some(PinSpec {
                value_class: Some("immutable".into()),
                ..PinSpec::new("error", "Error")
            }),
            ..NodeDefinition::builtin("node", 0, 0)
        };

        assert_eq!(
            format_invocation_label(definition.invocation),
            "persistent session"
        );
        assert_eq!(
            format_invocation_label(NodeInvocation::Stateless),
            "stateless"
        );
        assert_eq!(format_effects_line(&definition.effects), "fs.read, time");
        assert_eq!(format_effects_line(&[]), "none");
        assert_eq!(format_type_params_line(&definition.type_params), "T, U");
        assert_eq!(
            format_type_constraints_line(&definition.type_constraints),
            "T: int | float"
        );
        assert_eq!(format_type_names_line(&definition.types), "Point, Color");
        assert_eq!(
            format_pin_spec_line(&definition.inputs[0]),
            "x: int · class: shared"
        );
        assert_eq!(
            format_pin_spec_line(&PinSpec::new("plain", "bool")),
            "plain: bool"
        );
        assert_eq!(
            format_pin_spec_line(&PinSpec::new("raw", "dynamic")),
            "raw: dynamic"
        );
        assert_eq!(
            format_pin_spec_text(&[PinSpec::new("x", "dynamic"), PinSpec::new("y", "int")]),
            "x: dynamic, y: int"
        );
        assert_eq!(
            format_pin_spec_line(definition.error.as_ref().unwrap()),
            "error: Error · class: immutable"
        );

        let mut primitive = NodeDefinition::builtin("add", 0, 0);
        primitive.kind = NodeKind::Primitive;
        primitive.intrinsic = Some("int.add".into());
        primitive.inputs = vec![PinSpec::new("x", "int"), PinSpec::new("y", "int")];
        primitive.outputs = vec![PinSpec::new("sum", "int")];
        assert_eq!(
            format_primitive_contract_summary(&primitive),
            "primitive · int.add · exec 0/0 · (x: int, y: int) → (sum: int)"
        );
        primitive.type_params = vec!["T".into()];
        primitive
            .type_constraints
            .insert("T".into(), vec!["int".into()]);
        primitive.effects = vec!["time".into()];
        let summary = format_primitive_contract_summary(&primitive);
        assert!(summary.contains("typeParams: T"));
        assert!(summary.contains("constraints: T: int"));
        assert!(summary.contains("effects: time"));
    }
}
