//! Canvas graph validation mirrored from `src/lib/canvas/validation.ts`.

use crate::canvas::MIN_VARIABLE_EXEC_PINS;
use crate::canvas::{
    CanvasDiagnostic, CanvasGraph, CanvasNode, CanvasPin, PinKind, PinSide,
    dynamic_exec_side_for_builtin,
};
use crate::graph_signals::{find_signal_by_id, find_signal_by_name};
use crate::literals::infer_literal_type;
use crate::model::{GraphSignalDef, GraphVariableDef, NodeDefinition, Severity};
use crate::order::reachable_node_ids;
use std::collections::{HashMap, HashSet};

fn is_queue_type(type_name: &str) -> bool {
    let trimmed = type_name.trim();
    trimmed == "queue" || trimmed.starts_with("queue<")
}

fn is_resource_type(type_name: &str) -> bool {
    let trimmed = type_name.trim();
    is_queue_type(trimmed) || matches!(trimmed, "callable" | "job")
}

fn queue_element_type(type_name: &str) -> Option<&str> {
    let trimmed = type_name.trim();
    trimmed
        .strip_prefix("queue<")
        .and_then(|rest| rest.strip_suffix('>'))
        .map(str::trim)
}

fn is_dynamic_type(type_name: &str) -> bool {
    crate::schema::type_system().is_dynamic_pin_type(type_name.trim())
}

/// Whether a canvas node is a non-abstract Python script node, the only node
/// class that may declare `dynamic` pins.
pub(crate) fn node_allows_dynamic_pins(node: &CanvasNode) -> bool {
    node.definition.as_ref().is_some_and(|definition| {
        definition.kind == crate::model::NodeKind::Script
            && definition.language.as_deref() == Some("python")
            && !definition.abstract_node
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum WireDataTypeCheck {
    Ok,
    Mismatch {
        source_type: String,
        target_type: String,
    },
    DynamicCannotTargetResource {
        resource: String,
    },
    ResourceCannotEnterDynamic {
        resource: String,
    },
    DynamicErrorPin,
    DynamicToConcreteTarget {
        target_type: String,
    },
}

/// Mirrored compiler wire compatibility for data pins, including `dynamic`.
pub(crate) fn check_wire_data_type(
    source_type: &str,
    target_type: &str,
    source_is_error: bool,
    target_is_error: bool,
    source_allows_dynamic: bool,
    target_allows_dynamic: bool,
) -> WireDataTypeCheck {
    let source_type = source_type.trim();
    let target_type = target_type.trim();
    let source_dynamic = is_dynamic_type(source_type);
    let target_dynamic = is_dynamic_type(target_type);

    if (source_dynamic || target_dynamic) && (source_is_error || target_is_error) {
        return WireDataTypeCheck::DynamicErrorPin;
    }
    if source_dynamic && target_dynamic {
        return WireDataTypeCheck::Ok;
    }
    if target_dynamic {
        // Concrete -> dynamic: resources and error values are not allowed into
        // dynamic; concrete data (including Value) is allowed.
        if is_resource_type(source_type) {
            return WireDataTypeCheck::ResourceCannotEnterDynamic {
                resource: source_type.to_string(),
            };
        }
        if source_type == "Error" {
            return WireDataTypeCheck::DynamicErrorPin;
        }
        return WireDataTypeCheck::Ok;
    }
    if source_dynamic {
        // Dynamic -> concrete: Value is always allowed; resources/errors are
        // never allowed; other concrete data requires Python non-abstract
        // script nodes on both ends.
        if target_type == "Value" {
            return WireDataTypeCheck::Ok;
        }
        if is_resource_type(target_type) {
            return WireDataTypeCheck::DynamicCannotTargetResource {
                resource: target_type.to_string(),
            };
        }
        if target_type == "Error" {
            return WireDataTypeCheck::DynamicErrorPin;
        }
        if source_allows_dynamic && target_allows_dynamic {
            return WireDataTypeCheck::Ok;
        }
        return WireDataTypeCheck::DynamicToConcreteTarget {
            target_type: target_type.to_string(),
        };
    }
    if source_type != target_type {
        // Generic builtin type parameter placeholders (`T`) and queue element
        // matching (`queue<T>` accepts any queue<T>).
        if source_type == "T" || target_type == "T" {
            return WireDataTypeCheck::Ok;
        }
        if let (Some(source_element), Some(target_element)) = (
            queue_element_type(source_type),
            queue_element_type(target_type),
        ) {
            if source_element == "T" || target_element == "T" || source_element == target_element {
                return WireDataTypeCheck::Ok;
            }
        }
        return WireDataTypeCheck::Mismatch {
            source_type: source_type.to_string(),
            target_type: target_type.to_string(),
        };
    }
    WireDataTypeCheck::Ok
}

fn add(
    diagnostics: &mut Vec<CanvasDiagnostic>,
    severity: Severity,
    code: &str,
    message: String,
    element_id: Option<String>,
) {
    diagnostics.push(CanvasDiagnostic {
        code: code.into(),
        message,
        severity,
        element_id,
        structured: None,
    });
}

pub fn count_pins(pins: &[CanvasPin], kind: PinKind, side: PinSide) -> Vec<&CanvasPin> {
    pins.iter()
        .filter(|pin| pin.kind == kind && pin.side == side)
        .collect()
}

#[derive(Clone, Copy)]
struct Spec<'a> {
    name: &'a str,
}

fn validate_pin_labels(
    diagnostics: &mut Vec<CanvasDiagnostic>,
    node_id: &str,
    pins: &[&CanvasPin],
    specs: &[Spec],
    side_label: &str,
) {
    if specs.len() == 1 {
        if let Some(pin) = pins.first()
            && let Some(label) = pin.label.as_deref()
            && label != specs[0].name
        {
            add(
                diagnostics,
                Severity::Error,
                "data-label-mismatch",
                format!(
                    "data {side_label} pin '{}' on node '{node_id}' is labeled '{label}' but expected '{}'",
                    pin.id, specs[0].name
                ),
                Some(pin.id.clone()),
            );
        }
        return;
    }
    let expected_names: Vec<&str> = specs.iter().map(|spec| spec.name).collect();
    let mut seen = HashSet::new();
    for pin in pins {
        let Some(label) = pin.label.as_deref() else {
            add(
                diagnostics,
                Severity::Error,
                "data-pin-missing-label",
                format!(
                    "data {side_label} pin '{}' on node '{node_id}' needs a label",
                    pin.id
                ),
                Some(pin.id.clone()),
            );
            continue;
        };
        if !seen.insert(label.to_string()) {
            add(
                diagnostics,
                Severity::Error,
                "data-pin-duplicate-label",
                format!(
                    "data {side_label} pin '{}' on node '{node_id}' duplicates label '{label}'",
                    pin.id
                ),
                Some(pin.id.clone()),
            );
            continue;
        }
        if !expected_names.contains(&label) {
            add(
                diagnostics,
                Severity::Error,
                "data-pin-unknown-label",
                format!(
                    "data {side_label} pin '{}' on node '{node_id}' has unknown label '{label}'",
                    pin.id
                ),
                Some(pin.id.clone()),
            );
        }
    }
}

pub struct CanvasGraphVarsContext<'a> {
    pub variables: &'a [GraphVariableDef],
    pub loaded: bool,
    pub signals: Option<&'a [GraphSignalDef]>,
    pub signals_loaded: bool,
}

struct DefinitionCounts {
    exec_in: usize,
    exec_out: usize,
    data_in: usize,
    data_out: usize,
}

fn definition_counts(definition: &NodeDefinition) -> DefinitionCounts {
    let has_error = definition.error.is_some();
    DefinitionCounts {
        exec_in: definition.exec.exec_in,
        exec_out: definition.exec.exec_out + usize::from(has_error),
        data_in: definition.inputs.len(),
        data_out: definition.outputs.len() + usize::from(has_error),
    }
}

fn spec_names(pins: &[crate::model::PinSpec]) -> Vec<Spec<'_>> {
    pins.iter().map(|pin| Spec { name: &pin.name }).collect()
}

fn effective_spec_from_pins(pins: &[&CanvasPin]) -> Vec<(String, String)> {
    pins.iter()
        .enumerate()
        .map(|(index, pin)| {
            let name = pin
                .label
                .as_deref()
                .map(str::trim)
                .filter(|label| !label.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| {
                    if pins.len() == 1 {
                        "payload".into()
                    } else {
                        format!("value{index}")
                    }
                });
            (name, "Value".into())
        })
        .collect()
}

fn specs_from_owned(specs: &[(String, String)]) -> Vec<Spec<'_>> {
    specs.iter().map(|(name, _)| Spec { name }).collect()
}

fn queue_variable_for_pin<'a>(
    graph: &'a CanvasGraph,
    pin_info: &HashMap<&str, (&'a CanvasNode, &'a CanvasPin)>,
    incoming_by_pin: &HashMap<&str, Vec<&'a crate::canvas::CanvasWire>>,
    pin_id: &str,
    variables: &'a [GraphVariableDef],
) -> Option<&'a GraphVariableDef> {
    let mut current = pin_id;
    for _ in 0..64 {
        let (node, _) = pin_info.get(current).copied()?;
        if node.title == "var" {
            let name = node.variable_name.as_deref().unwrap_or("").trim();
            let variable = variables.iter().find(|variable| variable.name == name)?;
            return variable.is_queue().then_some(variable);
        }
        let wire = incoming_by_pin.get(current)?.first()?;
        current = wire.source_pin_id.as_str();
        let _ = graph;
    }
    None
}

pub fn validate_canvas_graph(
    graph: &CanvasGraph,
    _project: Option<&crate::model::ProjectModel>,
    _graph_path: Option<&str>,
    vars_context: Option<&CanvasGraphVarsContext>,
) -> Vec<CanvasDiagnostic> {
    let mut diagnostics = Vec::new();
    let mut pin_info: HashMap<&str, (&CanvasNode, &CanvasPin)> = HashMap::new();
    for node in &graph.nodes {
        for pin in &node.pins {
            pin_info.insert(pin.id.as_str(), (node, pin));
        }
    }

    let start_nodes: Vec<&CanvasNode> = graph
        .nodes
        .iter()
        .filter(|node| node.title == "start")
        .collect();
    if start_nodes.is_empty() {
        add(
            &mut diagnostics,
            Severity::Error,
            "start-missing",
            "graph must contain exactly one built-in node titled 'start'".into(),
            None,
        );
    } else if start_nodes.len() > 1 {
        add(
            &mut diagnostics,
            Severity::Error,
            "start-multiple",
            format!(
                "graph must contain exactly one built-in node titled 'start', found {}",
                start_nodes.len()
            ),
            None,
        );
    }

    for node in &graph.nodes {
        let mut effective_input_specs: Option<Vec<(String, String)>> = None;
        let mut effective_output_specs: Option<Vec<(String, String)>> = None;
        let Some(definition) = node.definition.as_ref() else {
            add(
                &mut diagnostics,
                Severity::Error,
                "unknown-node",
                format!(
                    "graph node '{}' references unknown catalog node '{}'",
                    node.id, node.title
                ),
                Some(node.id.clone()),
            );
            continue;
        };
        for issue in &definition.issues {
            add(
                &mut diagnostics,
                match issue.severity {
                    crate::model::IssueSeverity::Error => Severity::Error,
                    crate::model::IssueSeverity::Warning => Severity::Warning,
                },
                &issue.code,
                issue.message.clone(),
                Some(node.id.clone()),
            );
        }

        if node.title == "start" {
            let exec_ins = count_pins(&node.pins, PinKind::Exec, PinSide::Input);
            let exec_outs = count_pins(&node.pins, PinKind::Exec, PinSide::Output);
            let data_ins = count_pins(&node.pins, PinKind::Data, PinSide::Input);
            let data_outs = count_pins(&node.pins, PinKind::Data, PinSide::Output);
            if !exec_ins.is_empty() {
                add(
                    &mut diagnostics,
                    Severity::Error,
                    "start-exec-inputs-not-allowed",
                    "start node must not have exec inputs".into(),
                    Some(node.id.clone()),
                );
            }
            if exec_outs.len() != 1 {
                add(
                    &mut diagnostics,
                    Severity::Error,
                    "start-exec-output-count-mismatch",
                    format!(
                        "start node must have exactly 1 exec output, found {}",
                        exec_outs.len()
                    ),
                    Some(node.id.clone()),
                );
            }
            if !data_ins.is_empty() {
                add(
                    &mut diagnostics,
                    Severity::Error,
                    "start-data-inputs-not-allowed",
                    "start node must not have data inputs".into(),
                    Some(node.id.clone()),
                );
            }
            let mut input_names = HashSet::new();
            for pin in data_outs {
                let name = pin.label.as_deref().unwrap_or("").trim().to_string();
                let data_type = pin.data_type.as_deref().unwrap_or("").trim().to_string();
                if name.is_empty() {
                    add(
                        &mut diagnostics,
                        Severity::Error,
                        "start-input-name-missing",
                        format!("start input pin '{}' needs a name", pin.id),
                        Some(pin.id.clone()),
                    );
                } else if !input_names.insert(name.clone()) {
                    add(
                        &mut diagnostics,
                        Severity::Error,
                        "start-input-duplicate-name",
                        format!("start node '{}' has duplicate input name '{name}'", node.id),
                        Some(pin.id.clone()),
                    );
                }
                if data_type.is_empty() {
                    add(
                        &mut diagnostics,
                        Severity::Error,
                        "start-input-type-missing",
                        format!(
                            "start input '{}' needs a type",
                            if name.is_empty() { &pin.id } else { &name }
                        ),
                        Some(pin.id.clone()),
                    );
                } else if is_dynamic_type(&data_type) {
                    add(
                        &mut diagnostics,
                        Severity::Error,
                        "dynamic-pin-not-allowed",
                        format!(
                            "start input '{}' cannot use dynamic: graph start/return signatures cannot use dynamic pins",
                            if name.is_empty() { &pin.id } else { &name }
                        ),
                        Some(pin.id.clone()),
                    );
                }
            }
            continue;
        }

        if node.title == "return" {
            if count_pins(&node.pins, PinKind::Exec, PinSide::Input).len() != 1 {
                add(
                    &mut diagnostics,
                    Severity::Error,
                    "return-exec-input-count-mismatch",
                    format!("return node '{}' must have exactly 1 exec input", node.id),
                    Some(node.id.clone()),
                );
            }
            if !count_pins(&node.pins, PinKind::Exec, PinSide::Output).is_empty() {
                add(
                    &mut diagnostics,
                    Severity::Error,
                    "return-exec-outputs-not-allowed",
                    format!("return node '{}' must not have exec outputs", node.id),
                    Some(node.id.clone()),
                );
            }
            if !count_pins(&node.pins, PinKind::Data, PinSide::Output).is_empty() {
                add(
                    &mut diagnostics,
                    Severity::Error,
                    "return-data-outputs-not-allowed",
                    format!("return node '{}' must not have data outputs", node.id),
                    Some(node.id.clone()),
                );
            }
            let mut output_names = HashSet::new();
            for pin in count_pins(&node.pins, PinKind::Data, PinSide::Input) {
                let name = pin.label.as_deref().unwrap_or("").trim().to_string();
                let data_type = pin.data_type.as_deref().unwrap_or("").trim().to_string();
                if name.is_empty() {
                    add(
                        &mut diagnostics,
                        Severity::Error,
                        "return-output-name-missing",
                        format!("return output pin '{}' needs a name", pin.id),
                        Some(pin.id.clone()),
                    );
                } else if !output_names.insert(name.clone()) {
                    add(
                        &mut diagnostics,
                        Severity::Error,
                        "return-output-duplicate-name",
                        format!(
                            "return node '{}' has duplicate output name '{name}'",
                            node.id
                        ),
                        Some(pin.id.clone()),
                    );
                }
                if data_type.is_empty() {
                    add(
                        &mut diagnostics,
                        Severity::Error,
                        "return-output-type-missing",
                        format!(
                            "return output '{}' needs a type",
                            if name.is_empty() { &pin.id } else { &name }
                        ),
                        Some(pin.id.clone()),
                    );
                } else if is_dynamic_type(&data_type) {
                    add(
                        &mut diagnostics,
                        Severity::Error,
                        "dynamic-pin-not-allowed",
                        format!(
                            "return output '{}' cannot use dynamic: graph start/return signatures cannot use dynamic pins",
                            if name.is_empty() { &pin.id } else { &name }
                        ),
                        Some(pin.id.clone()),
                    );
                }
            }
            continue;
        }

        if node.title == "literal"
            && node
                .literal_value
                .as_deref()
                .is_none_or(|value| value.trim().is_empty())
        {
            add(
                &mut diagnostics,
                Severity::Error,
                "literal-value-missing",
                format!(
                    "built-in literal node '{}' needs a text value inside its rectangle",
                    node.id
                ),
                Some(node.id.clone()),
            );
        }

        if node.title == "var" || node.title == "var_set" {
            let variable_name = node.variable_name.as_deref().unwrap_or("").trim();
            if variable_name.is_empty() {
                add(
                    &mut diagnostics,
                    Severity::Error,
                    "var-name-missing",
                    format!(
                        "built-in {} node '{}' needs a graph variable reference",
                        node.title, node.id
                    ),
                    Some(node.id.clone()),
                );
            } else if let Some(context) = vars_context {
                if !context.loaded {
                    add(
                        &mut diagnostics,
                        Severity::Error,
                        "vars-missing",
                        format!(
                            "graph has {} node '{}' referencing '{variable_name}' but the .vars sidecar is missing",
                            node.title, node.id
                        ),
                        Some(node.id.clone()),
                    );
                }
                let variable = context
                    .variables
                    .iter()
                    .find(|variable| variable.name == variable_name);
                match variable {
                    None => add(
                        &mut diagnostics,
                        Severity::Error,
                        "var-unknown",
                        format!(
                            "{} node '{}' references unknown graph variable '{variable_name}'",
                            node.title, node.id
                        ),
                        Some(node.id.clone()),
                    ),
                    Some(variable)
                        if node.title == "var_set" && variable.kind.as_deref() == Some("queue") =>
                    {
                        add(
                            &mut diagnostics,
                            Severity::Error,
                            "var-type",
                            format!(
                                "var_set node '{}' cannot set queue variable '{variable_name}'; use queue nodes instead",
                                node.id
                            ),
                            Some(node.id.clone()),
                        );
                    }
                    Some(variable) if node.title == "var" => {
                        effective_output_specs = Some(vec![(
                            variable_name.to_string(),
                            variable.data_type.clone(),
                        )]);
                        if let Some(pin) =
                            count_pins(&node.pins, PinKind::Data, PinSide::Output).first()
                            && pin.data_type.as_deref() != Some(variable.data_type.as_str())
                        {
                            add(
                                &mut diagnostics,
                                Severity::Error,
                                "var-type-mismatch",
                                format!(
                                    "var node '{}' output pin type '{}' does not match variable '{variable_name}' type '{}'",
                                    node.id,
                                    pin.data_type.as_deref().unwrap_or(""),
                                    variable.data_type
                                ),
                                Some(pin.id.clone()),
                            );
                        }
                    }
                    Some(variable) => {
                        let spec = (variable_name.to_string(), variable.data_type.clone());
                        effective_input_specs = Some(vec![spec.clone()]);
                        effective_output_specs = Some(vec![spec]);
                        if let Some(pin) =
                            count_pins(&node.pins, PinKind::Data, PinSide::Input).first()
                            && pin.data_type.as_deref() != Some(variable.data_type.as_str())
                        {
                            add(
                                &mut diagnostics,
                                Severity::Error,
                                "var-type-mismatch",
                                format!(
                                    "var_set node '{}' input pin type '{}' does not match variable '{variable_name}' type '{}'",
                                    node.id,
                                    pin.data_type.as_deref().unwrap_or(""),
                                    variable.data_type
                                ),
                                Some(pin.id.clone()),
                            );
                        }
                        if let Some(pin) =
                            count_pins(&node.pins, PinKind::Data, PinSide::Output).first()
                            && pin.data_type.as_deref() != Some(variable.data_type.as_str())
                        {
                            add(
                                &mut diagnostics,
                                Severity::Error,
                                "var-type-mismatch",
                                format!(
                                    "var_set node '{}' output pin type '{}' does not match variable '{variable_name}' type '{}'",
                                    node.id,
                                    pin.data_type.as_deref().unwrap_or(""),
                                    variable.data_type
                                ),
                                Some(pin.id.clone()),
                            );
                        }
                    }
                }
            }
        }

        if node.title == "emit" || node.title == "listen" {
            let signal_id = node.signal_id.as_deref().unwrap_or("").trim();
            let event_name = node.event_name.as_deref().unwrap_or("").trim();
            if signal_id.is_empty() && event_name.is_empty() {
                add(
                    &mut diagnostics,
                    Severity::Error,
                    "event-name-missing",
                    format!(
                        "built-in event node '{}' ({}) needs a signal reference",
                        node.id, node.title
                    ),
                    Some(node.id.clone()),
                );
            }
            if let Some(signals) = vars_context.and_then(|context| context.signals) {
                let declared = if !signal_id.is_empty() {
                    find_signal_by_id(signals, Some(signal_id))
                } else {
                    find_signal_by_name(signals, Some(event_name))
                };
                if let Some(declared) = declared {
                    let specs: Vec<(String, String)> = declared
                        .outputs
                        .iter()
                        .map(|output| (output.name.clone(), output.data_type.clone()))
                        .collect();
                    if node.title == "emit" {
                        effective_input_specs = Some(specs);
                        effective_output_specs = Some(Vec::new());
                    } else {
                        effective_input_specs = Some(Vec::new());
                        effective_output_specs = Some(specs);
                    }
                } else if !signal_id.is_empty() {
                    add(
                        &mut diagnostics,
                        Severity::Warning,
                        "signal-unresolved",
                        format!(
                            "built-in event node '{}' ({}) references unresolved signal '{signal_id}'",
                            node.id, node.title
                        ),
                        Some(node.id.clone()),
                    );
                    let side = if node.title == "emit" {
                        PinSide::Input
                    } else {
                        PinSide::Output
                    };
                    let specs =
                        effective_spec_from_pins(&count_pins(&node.pins, PinKind::Data, side));
                    if node.title == "emit" {
                        effective_input_specs = Some(specs);
                        effective_output_specs = Some(Vec::new());
                    } else {
                        effective_input_specs = Some(Vec::new());
                        effective_output_specs = Some(specs);
                    }
                } else if vars_context.is_some_and(|context| context.signals_loaded)
                    && !event_name.is_empty()
                {
                    add(
                        &mut diagnostics,
                        Severity::Warning,
                        "signal-unresolved",
                        format!(
                            "built-in event node '{}' ({}) references unresolved signal '{event_name}'",
                            node.id, node.title
                        ),
                        Some(node.id.clone()),
                    );
                }
            }
        }

        let mut expected = definition_counts(definition);
        let input_specs: Vec<Spec> = match &effective_input_specs {
            Some(specs) => specs_from_owned(specs),
            None => spec_names(&definition.inputs),
        };
        let output_specs: Vec<Spec> = match &effective_output_specs {
            Some(specs) => specs_from_owned(specs),
            None => spec_names(&definition.outputs),
        };
        if let Some(specs) = &effective_input_specs {
            expected.data_in = specs.len();
        }
        if let Some(specs) = &effective_output_specs {
            expected.data_out = specs.len() + usize::from(definition.error.is_some());
        }
        let actual_exec_in = count_pins(&node.pins, PinKind::Exec, PinSide::Input);
        let actual_exec_out = count_pins(&node.pins, PinKind::Exec, PinSide::Output);
        let actual_data_in = count_pins(&node.pins, PinKind::Data, PinSide::Input);
        let actual_data_out = count_pins(&node.pins, PinKind::Data, PinSide::Output);
        if let Some(dynamic_side) = dynamic_exec_side_for_builtin(&node.title) {
            if dynamic_side == PinSide::Input {
                if actual_exec_in.len() < MIN_VARIABLE_EXEC_PINS {
                    add(
                        &mut diagnostics,
                        Severity::Error,
                        "exec-input-count-mismatch",
                        format!(
                            "node '{}' ({}) must have at least {MIN_VARIABLE_EXEC_PINS} exec input pins, found {}",
                            node.id,
                            node.title,
                            actual_exec_in.len()
                        ),
                        Some(node.id.clone()),
                    );
                }
                expected.exec_in = actual_exec_in.len();
            } else {
                if actual_exec_out.len() < MIN_VARIABLE_EXEC_PINS {
                    add(
                        &mut diagnostics,
                        Severity::Error,
                        "exec-output-count-mismatch",
                        format!(
                            "node '{}' ({}) must have at least {MIN_VARIABLE_EXEC_PINS} exec output pins, found {}",
                            node.id,
                            node.title,
                            actual_exec_out.len()
                        ),
                        Some(node.id.clone()),
                    );
                }
                expected.exec_out = actual_exec_out.len();
            }
        }
        if node.title == "break_tuple" {
            if actual_data_out.is_empty() {
                add(
                    &mut diagnostics,
                    Severity::Error,
                    "data-output-count-mismatch",
                    format!(
                        "node '{}' (break_tuple) needs at least 1 data output pin",
                        node.id
                    ),
                    Some(node.id.clone()),
                );
            }
            expected.data_out = actual_data_out.len();
        }
        if actual_exec_in.len() != expected.exec_in {
            add(
                &mut diagnostics,
                Severity::Error,
                "exec-input-count-mismatch",
                format!(
                    "node '{}' ({}) has {} exec input pin(s) but definition expects {}",
                    node.id,
                    node.title,
                    actual_exec_in.len(),
                    expected.exec_in
                ),
                Some(node.id.clone()),
            );
        }
        if actual_exec_out.len() != expected.exec_out {
            add(
                &mut diagnostics,
                Severity::Error,
                "exec-output-count-mismatch",
                format!(
                    "node '{}' ({}) has {} exec output pin(s) but definition expects {}",
                    node.id,
                    node.title,
                    actual_exec_out.len(),
                    expected.exec_out
                ),
                Some(node.id.clone()),
            );
        }
        if actual_data_in.len() != expected.data_in {
            add(
                &mut diagnostics,
                Severity::Error,
                "data-input-count-mismatch",
                format!(
                    "node '{}' ({}) has {} data input pin(s) but definition expects {}",
                    node.id,
                    node.title,
                    actual_data_in.len(),
                    expected.data_in
                ),
                Some(node.id.clone()),
            );
        }
        if actual_data_out.len() != expected.data_out {
            add(
                &mut diagnostics,
                Severity::Error,
                "data-output-count-mismatch",
                format!(
                    "node '{}' ({}) has {} data output pin(s) but definition expects {}",
                    node.id,
                    node.title,
                    actual_data_out.len(),
                    expected.data_out
                ),
                Some(node.id.clone()),
            );
        }
        validate_pin_labels(
            &mut diagnostics,
            &node.id,
            &actual_data_in,
            &input_specs,
            "input",
        );
        if node.title == "break_tuple" {
            let mut seen = HashSet::new();
            for pin in &actual_data_out {
                let label = pin.label.as_deref().unwrap_or("").trim();
                if label.is_empty() {
                    add(
                        &mut diagnostics,
                        Severity::Error,
                        "data-pin-missing-label",
                        format!("break_tuple output pin '{}' needs a label", pin.id),
                        Some(pin.id.clone()),
                    );
                } else if !seen.insert(label.to_string()) {
                    add(
                        &mut diagnostics,
                        Severity::Error,
                        "data-pin-duplicate-label",
                        format!(
                            "break_tuple output pin '{}' duplicates label '{label}'",
                            pin.id
                        ),
                        Some(pin.id.clone()),
                    );
                }
            }
        } else {
            let mut all_output_specs: Vec<Spec> = output_specs;
            if let Some(error) = &definition.error {
                all_output_specs.push(Spec { name: &error.name });
            }
            validate_pin_labels(
                &mut diagnostics,
                &node.id,
                &actual_data_out,
                &all_output_specs,
                "output",
            );
        }
    }

    let mut incoming_by_pin: HashMap<&str, Vec<&crate::canvas::CanvasWire>> = HashMap::new();
    let mut outgoing_by_pin: HashMap<&str, Vec<&crate::canvas::CanvasWire>> = HashMap::new();
    for wire in &graph.wires {
        incoming_by_pin
            .entry(wire.target_pin_id.as_str())
            .or_default()
            .push(wire);
        outgoing_by_pin
            .entry(wire.source_pin_id.as_str())
            .or_default()
            .push(wire);
    }

    let mut seen_limit_exec_pins = HashSet::new();
    let mut seen_limit_data_inputs = HashSet::new();
    let mut queue_consumers: HashMap<String, HashSet<String>> = HashMap::new();
    for wire in &graph.wires {
        let source = pin_info.get(wire.source_pin_id.as_str()).copied();
        let target = pin_info.get(wire.target_pin_id.as_str()).copied();
        let (Some((source_node, source_pin)), Some((target_node, target_pin))) = (source, target)
        else {
            add(
                &mut diagnostics,
                Severity::Warning,
                "dangling-wire",
                format!(
                    "wire '{}' references a pin that is not on the canvas",
                    wire.id
                ),
                Some(wire.id.clone()),
            );
            continue;
        };
        if source_pin.side != PinSide::Output {
            add(
                &mut diagnostics,
                Severity::Error,
                "wire-source-not-output",
                format!("wire '{}' starts at input pin '{}'", wire.id, source_pin.id),
                Some(wire.id.clone()),
            );
        }
        if target_pin.side != PinSide::Input {
            add(
                &mut diagnostics,
                Severity::Error,
                "wire-target-not-input",
                format!("wire '{}' ends at output pin '{}'", wire.id, target_pin.id),
                Some(wire.id.clone()),
            );
        }
        if source_pin.kind != target_pin.kind {
            add(
                &mut diagnostics,
                Severity::Error,
                "wire-kind-mismatch",
                format!(
                    "wire '{}' connects {:?} pin to {:?} pin",
                    wire.id, source_pin.kind, target_pin.kind
                ),
                Some(wire.id.clone()),
            );
        }
        if source_pin.kind == PinKind::Data && target_pin.kind == PinKind::Data {
            let source_type = if source_node.title == "literal" {
                infer_literal_type(source_node.literal_value.as_deref().unwrap_or(""))
            } else {
                source_pin.data_type.clone().unwrap_or_else(|| "?".into())
            };
            let target_type = if target_node.title == "literal" {
                infer_literal_type(target_node.literal_value.as_deref().unwrap_or(""))
            } else {
                target_pin.data_type.clone().unwrap_or_else(|| "?".into())
            };
            let source_allows_dynamic = node_allows_dynamic_pins(source_node);
            let target_allows_dynamic = node_allows_dynamic_pins(target_node);
            match check_wire_data_type(
                &source_type,
                &target_type,
                source_pin.is_error,
                target_pin.is_error,
                source_allows_dynamic,
                target_allows_dynamic,
            ) {
                WireDataTypeCheck::Ok => {}
                WireDataTypeCheck::Mismatch {
                    source_type,
                    target_type,
                } => add(
                    &mut diagnostics,
                    Severity::Error,
                    "data-type-mismatch",
                    format!(
                        "wire '{}' connects type {source_type} to type {target_type}",
                        wire.id
                    ),
                    Some(wire.id.clone()),
                ),
                WireDataTypeCheck::DynamicCannotTargetResource { resource } => add(
                    &mut diagnostics,
                    Severity::Error,
                    "data-type-mismatch",
                    format!(
                        "wire '{}' connects dynamic to resource type '{resource}'; dynamic cannot target resources",
                        wire.id
                    ),
                    Some(wire.id.clone()),
                ),
                WireDataTypeCheck::ResourceCannotEnterDynamic { resource } => add(
                    &mut diagnostics,
                    Severity::Error,
                    "data-type-mismatch",
                    format!(
                        "wire '{}' passes resource type '{resource}' into dynamic; resources cannot be passed to dynamic pins",
                        wire.id
                    ),
                    Some(wire.id.clone()),
                ),
                WireDataTypeCheck::DynamicErrorPin => add(
                    &mut diagnostics,
                    Severity::Error,
                    "data-type-mismatch",
                    format!(
                        "wire '{}' cannot connect an error pin with a dynamic pin",
                        wire.id
                    ),
                    Some(wire.id.clone()),
                ),
                WireDataTypeCheck::DynamicToConcreteTarget { target_type } => add(
                    &mut diagnostics,
                    Severity::Error,
                    "data-type-mismatch",
                    format!(
                        "wire '{}' connects dynamic output to concrete type '{target_type}'; dynamic output must be annotated concrete before non-Python targets",
                        wire.id
                    ),
                    Some(wire.id.clone()),
                ),
            }
            let source_is_resource = is_resource_type(&source_type);
            let target_is_resource = is_resource_type(&target_type);
            let target_is_queue = is_queue_type(&target_type);
            let source_script = source_node
                .definition
                .as_ref()
                .is_some_and(|definition| definition.kind == crate::model::NodeKind::Script);
            let target_script = target_node
                .definition
                .as_ref()
                .is_some_and(|definition| definition.kind == crate::model::NodeKind::Script);
            let mut queue_consumer: Option<(String, String)> = None;
            if (source_is_resource && source_script)
                || (target_is_resource && target_script && !target_is_queue)
            {
                add(
                    &mut diagnostics,
                    Severity::Error,
                    "resource-boundary",
                    format!(
                        "wire '{}' passes resource handle type '{}' across a script node boundary",
                        wire.id,
                        if source_is_resource {
                            source_type.clone()
                        } else {
                            target_type.clone()
                        }
                    ),
                    Some(wire.id.clone()),
                );
            }
            if target_is_queue && target_script {
                let queue_var = queue_variable_for_pin(
                    graph,
                    &pin_info,
                    &incoming_by_pin,
                    source_pin.id.as_str(),
                    vars_context.map(|context| context.variables).unwrap_or(&[]),
                );
                let target_language = target_node
                    .definition
                    .as_ref()
                    .and_then(|definition| definition.language.as_deref());
                if let Some(variable) = queue_var {
                    match variable.language.as_deref() {
                        None => add(
                            &mut diagnostics,
                            Severity::Error,
                            "queue-capability-language",
                            format!(
                                "wire '{}' passes language-neutral queue '{}' into script node '{}'; configure the queue language and use a matching script node",
                                wire.id, variable.name, target_node.id
                            ),
                            Some(wire.id.clone()),
                        ),
                        Some(queue_language) if Some(queue_language) != target_language => add(
                            &mut diagnostics,
                            Severity::Error,
                            "queue-capability-language",
                            format!(
                                "wire '{}' passes {} queue '{}' into {} script node '{}'; queue and script languages must match",
                                wire.id,
                                queue_language,
                                variable.name,
                                target_language.unwrap_or("unknown-language"),
                                target_node.id
                            ),
                            Some(wire.id.clone()),
                        ),
                        Some(_) => {
                            queue_consumer = Some((variable.name.clone(), target_node.id.clone()));
                        }
                    }
                } else {
                    let neutral = target_language.is_none();
                    add(
                        &mut diagnostics,
                        Severity::Error,
                        "queue-capability-language",
                        format!(
                            "wire '{}' passes a queue handle with no configured queue variable source into script node '{}'{}",
                            wire.id,
                            target_node.id,
                            if neutral {
                                "; script nodes require a language-matched configured queue"
                            } else {
                                ""
                            }
                        ),
                        Some(wire.id.clone()),
                    );
                }
            }
            if let Some((queue_name, consumer)) = queue_consumer {
                queue_consumers
                    .entry(queue_name)
                    .or_default()
                    .insert(consumer);
            }
        }
        if source_pin.kind == PinKind::Exec {
            let count = outgoing_by_pin
                .get(source_pin.id.as_str())
                .map(Vec::len)
                .unwrap_or(0);
            let incoming_count = incoming_by_pin
                .get(source_pin.id.as_str())
                .map(Vec::len)
                .unwrap_or(0);
            if (count > 1 || incoming_count > 1)
                && seen_limit_exec_pins.insert(source_pin.id.clone())
            {
                add(
                    &mut diagnostics,
                    Severity::Error,
                    "exec-pin-wire-limit",
                    format!(
                        "exec pin '{}' is connected to more than one wire",
                        source_pin.id
                    ),
                    Some(source_pin.id.clone()),
                );
            }
        }
        if target_pin.kind == PinKind::Data {
            let count = incoming_by_pin
                .get(target_pin.id.as_str())
                .map(Vec::len)
                .unwrap_or(0);
            if count > 1 && seen_limit_data_inputs.insert(target_pin.id.clone()) {
                add(
                    &mut diagnostics,
                    Severity::Error,
                    "data-input-multiple-wires",
                    format!(
                        "data input pin '{}' has more than one incoming wire",
                        target_pin.id
                    ),
                    Some(target_pin.id.clone()),
                );
            }
        }
    }

    for (queue_name, consumers) in queue_consumers {
        if consumers.len() > 1 {
            let mut ids: Vec<&str> = consumers.iter().map(String::as_str).collect();
            ids.sort_unstable();
            add(
                &mut diagnostics,
                Severity::Error,
                "queue-multiple-consumers",
                format!(
                    "queue '{}' is passed to multiple draining script components: {}; one consuming component per queue is supported",
                    queue_name,
                    ids.join(", ")
                ),
                None,
            );
        }
    }
    for node in &graph.nodes {
        if node.title != "add_to_queue" {
            continue;
        }
        // If a queue input connects to a known queue variable and the item
        // input is also wired, enforce the queue element type.
        let data_in: Vec<&CanvasPin> = count_pins(&node.pins, PinKind::Data, PinSide::Input);
        let queue_pin = data_in
            .iter()
            .find(|pin| pin.label.as_deref() == Some("queue"))
            .copied();
        let item_pin = data_in
            .iter()
            .find(|pin| pin.label.as_deref() == Some("item"))
            .copied();
        if let (Some(qp), Some(ip)) = (queue_pin, item_pin) {
            let queue_type = incoming_by_pin
                .get(qp.id.as_str())
                .and_then(|wires| wires.first())
                .and_then(|wire| pin_info.get(wire.source_pin_id.as_str()))
                .and_then(|(_, pin)| pin.data_type.clone());
            let item_type = incoming_by_pin
                .get(ip.id.as_str())
                .and_then(|wires| wires.first())
                .and_then(|wire| pin_info.get(wire.source_pin_id.as_str()))
                .and_then(|(_, pin)| pin.data_type.clone());
            if let (Some(queue_type), Some(item_type)) = (queue_type, item_type)
                && let Some(element) = queue_element_type(&queue_type)
                && element != "T"
                && item_type != "T"
                && element != item_type
                && element != "Value"
                && item_type != "Value"
            {
                add(
                    &mut diagnostics,
                    Severity::Error,
                    "data-type-mismatch",
                    format!(
                        "add_to_queue node '{}' enqueues item type {} into {} queue",
                        node.id, item_type, queue_type
                    ),
                    Some(ip.id.clone()),
                );
            }
        }
    }

    if start_nodes.len() == 1 {
        let reachable = reachable_node_ids(graph);
        for node in &graph.nodes {
            if !reachable.contains(&node.id) {
                add(
                    &mut diagnostics,
                    Severity::Warning,
                    "orphaned-node",
                    format!(
                        "node '{}' ({}) is not reachable from start",
                        node.id, node.title
                    ),
                    Some(node.id.clone()),
                );
            }
        }
        for wire in &graph.wires {
            if !reachable.contains(&wire.source_node_id)
                || !reachable.contains(&wire.target_node_id)
            {
                add(
                    &mut diagnostics,
                    Severity::Warning,
                    "disconnected-wire",
                    format!(
                        "wire '{}' connects to a node that is not reachable from start",
                        wire.id
                    ),
                    Some(wire.id.clone()),
                );
            }
        }
        for node in &graph.nodes {
            if !reachable.contains(&node.id) {
                continue;
            }
            for pin in &node.pins {
                if pin.side != PinSide::Input {
                    continue;
                }
                if node.title == "emit"
                    && pin.kind == PinKind::Data
                    && pin.label.as_deref() == Some("payload")
                {
                    continue;
                }
                if incoming_by_pin
                    .get(pin.id.as_str())
                    .map(Vec::len)
                    .unwrap_or(0)
                    == 0
                {
                    let description = if pin.kind == PinKind::Data {
                        format!(
                            "data input '{}'",
                            pin.label.clone().unwrap_or_else(|| pin.ordinal.to_string())
                        )
                    } else {
                        "exec input".into()
                    };
                    add(
                        &mut diagnostics,
                        Severity::Warning,
                        "unconnected-input",
                        format!(
                            "{description} pin '{}' of node '{}' ({}) has no incoming wire",
                            pin.id, node.id, node.title
                        ),
                        Some(pin.id.clone()),
                    );
                }
            }
        }
    }

    let mut deduped: HashMap<String, CanvasDiagnostic> = HashMap::new();
    for diagnostic in diagnostics {
        let key = format!(
            "{:?}|{}|{}|{}",
            diagnostic.severity,
            diagnostic.code,
            diagnostic.element_id.as_deref().unwrap_or(""),
            diagnostic.message
        );
        deduped.entry(key).or_insert(diagnostic);
    }
    deduped.into_values().collect()
}

pub struct SeverityMaps {
    pub node_severity: HashMap<String, Severity>,
    pub edge_severity: HashMap<String, Severity>,
    pub pin_severity: HashMap<String, Severity>,
}

pub fn severity_map_for_graph(
    graph: &CanvasGraph,
    diagnostics: &[CanvasDiagnostic],
) -> SeverityMaps {
    let mut maps = SeverityMaps {
        node_severity: HashMap::new(),
        edge_severity: HashMap::new(),
        pin_severity: HashMap::new(),
    };
    let mut pin_owner: HashMap<&str, &str> = HashMap::new();
    for node in &graph.nodes {
        for pin in &node.pins {
            pin_owner.insert(pin.id.as_str(), node.id.as_str());
        }
    }
    let node_ids: HashSet<&str> = graph.nodes.iter().map(|node| node.id.as_str()).collect();
    let edge_ids: HashSet<&str> = graph.wires.iter().map(|wire| wire.id.as_str()).collect();
    fn set(map: &mut HashMap<String, Severity>, key: &str, severity: Severity) {
        if map.get(key) != Some(&Severity::Error) {
            map.insert(key.to_string(), severity);
        }
    }
    for diagnostic in diagnostics {
        let Some(id) = diagnostic.element_id.as_deref() else {
            continue;
        };
        if edge_ids.contains(id) {
            set(&mut maps.edge_severity, id, diagnostic.severity);
        } else if node_ids.contains(id) {
            set(&mut maps.node_severity, id, diagnostic.severity);
        } else if let Some(owner) = pin_owner.get(id) {
            set(&mut maps.pin_severity, id, diagnostic.severity);
            set(&mut maps.node_severity, owner, diagnostic.severity);
        }
    }
    maps
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::CanvasNodeKind;
    use crate::catalog::load_project_from_dir;
    use crate::excalidraw::import_excalidraw_file;

    fn fixture_graph(name: &str) -> (CanvasGraph, crate::model::ProjectModel) {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../tests/fixtures/project");
        let project = load_project_from_dir(&root);
        let graph = import_excalidraw_file(&root.join(name), Some(&project), &[], &[])
            .unwrap()
            .graph;
        (graph, project)
    }

    #[test]
    fn reference_and_branch_fixtures_have_no_errors() {
        for name in ["reference.excalidraw", "branch.excalidraw"] {
            let (graph, project) = fixture_graph(name);
            let diagnostics = validate_canvas_graph(&graph, Some(&project), Some(name), None);
            let errors: Vec<&CanvasDiagnostic> = diagnostics
                .iter()
                .filter(|diagnostic| diagnostic.severity == Severity::Error)
                .collect();
            assert!(errors.is_empty(), "{name} errors: {errors:?}");
        }
    }

    #[test]
    fn flags_missing_start_and_unknown_node() {
        let graph = CanvasGraph::default();
        let diagnostics = validate_canvas_graph(&graph, None, None, None);
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "start-missing")
        );
    }
    fn wire_node(
        id: &str,
        language: Option<&str>,
        abstract_node: bool,
        graph_kind: bool,
        input_type: &str,
        output_type: &str,
    ) -> CanvasNode {
        let mut definition = NodeDefinition::builtin(id, 0, 0);
        definition.kind = if graph_kind {
            crate::model::NodeKind::Graph
        } else {
            crate::model::NodeKind::Script
        };
        definition.language = language.map(str::to_string);
        definition.language_version = language.map(|_| "3.14".into());
        definition.abstract_node = abstract_node;
        definition.inputs = vec![crate::model::PinSpec::new("in", input_type)];
        definition.outputs = vec![crate::model::PinSpec::new("out", output_type)];
        CanvasNode {
            id: id.into(),
            title: id.into(),
            kind: CanvasNodeKind::Script,
            definition: Some(definition),
            pins: vec![
                CanvasPin {
                    id: format!("{id}-in"),
                    kind: PinKind::Data,
                    side: PinSide::Input,
                    label: Some("in".into()),
                    data_type: Some(input_type.into()),
                    is_error: false,
                    ordinal: 0,
                },
                CanvasPin {
                    id: format!("{id}-out"),
                    kind: PinKind::Data,
                    side: PinSide::Output,
                    label: Some("out".into()),
                    data_type: Some(output_type.into()),
                    is_error: false,
                    ordinal: 0,
                },
            ],
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 80.0,
            literal_value: None,
            event_name: None,
            signal_id: None,
            event_mode: None,
            variable_name: None,
        }
    }

    fn builtin_wire_node(id: &str, input_type: &str, output_type: &str) -> CanvasNode {
        let mut definition = NodeDefinition::builtin(id, 0, 0);
        definition.inputs = vec![crate::model::PinSpec::new("in", input_type)];
        definition.outputs = vec![crate::model::PinSpec::new("out", output_type)];
        CanvasNode {
            id: id.into(),
            title: id.into(),
            kind: CanvasNodeKind::Builtin,
            definition: Some(definition),
            pins: vec![
                CanvasPin {
                    id: format!("{id}-in"),
                    kind: PinKind::Data,
                    side: PinSide::Input,
                    label: Some("in".into()),
                    data_type: Some(input_type.into()),
                    is_error: false,
                    ordinal: 0,
                },
                CanvasPin {
                    id: format!("{id}-out"),
                    kind: PinKind::Data,
                    side: PinSide::Output,
                    label: Some("out".into()),
                    data_type: Some(output_type.into()),
                    is_error: false,
                    ordinal: 0,
                },
            ],
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 80.0,
            literal_value: None,
            event_name: None,
            signal_id: None,
            event_mode: None,
            variable_name: None,
        }
    }

    fn wire_diagnostics(source: CanvasNode, target: CanvasNode) -> Vec<CanvasDiagnostic> {
        let graph = CanvasGraph {
            nodes: vec![source, target],
            wires: vec![crate::canvas::CanvasWire {
                id: "wire-1".into(),
                source_node_id: "source".into(),
                source_pin_id: "source-out".into(),
                target_node_id: "target".into(),
                target_pin_id: "target-in".into(),
                kind: PinKind::Data,
                is_error: false,
                data_type: None,
                waypoints: vec![],
                style: crate::canvas::WireStyle::Straight,
            }],
            comments: vec![],
        };
        validate_canvas_graph(&graph, None, None, None)
            .into_iter()
            .filter(|diagnostic| diagnostic.code == "data-type-mismatch")
            .collect()
    }

    fn source_node(
        language: Option<&str>,
        abstract_node: bool,
        graph_kind: bool,
        out: &str,
    ) -> CanvasNode {
        wire_node("source", language, abstract_node, graph_kind, "int", out)
    }

    fn target_node(
        language: Option<&str>,
        abstract_node: bool,
        graph_kind: bool,
        input: &str,
    ) -> CanvasNode {
        wire_node("target", language, abstract_node, graph_kind, input, "int")
    }

    #[test]
    fn dynamic_wire_compatibility_matrix() {
        // Python non-abstract dynamic -> Python non-abstract concrete.
        let diagnostics = wire_diagnostics(
            source_node(Some("python"), false, false, "dynamic"),
            target_node(Some("python"), false, false, "int"),
        );
        assert!(diagnostics.is_empty(), "{diagnostics:?}");

        // Python dynamic -> dynamic.
        let diagnostics = wire_diagnostics(
            source_node(Some("python"), false, false, "dynamic"),
            target_node(Some("python"), false, false, "dynamic"),
        );
        assert!(diagnostics.is_empty(), "{diagnostics:?}");

        // Concrete data -> Python dynamic.
        let diagnostics = wire_diagnostics(
            source_node(Some("python"), false, false, "int"),
            target_node(Some("python"), false, false, "dynamic"),
        );
        assert!(diagnostics.is_empty(), "{diagnostics:?}");

        // Value <-> dynamic in both directions.
        for (out, input) in [("Value", "dynamic"), ("dynamic", "Value")] {
            let diagnostics = wire_diagnostics(
                source_node(Some("python"), false, false, out),
                target_node(Some("python"), false, false, input),
            );
            assert!(diagnostics.is_empty(), "{diagnostics:?}");
        }

        // Python dynamic -> concrete Rust script rejected.
        let diagnostics = wire_diagnostics(
            source_node(Some("python"), false, false, "dynamic"),
            target_node(Some("rust"), false, false, "int"),
        );
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(
            diagnostics[0]
                .message
                .contains("dynamic output must be annotated concrete before non-Python targets"),
            "{diagnostics:?}"
        );

        // Python dynamic -> abstract Python concrete rejected.
        let diagnostics = wire_diagnostics(
            source_node(Some("python"), false, false, "dynamic"),
            target_node(Some("python"), true, false, "int"),
        );
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");

        // Python dynamic -> graph node input rejected.
        let diagnostics = wire_diagnostics(
            source_node(Some("python"), false, false, "dynamic"),
            target_node(None, false, true, "int"),
        );
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");

        // Python dynamic -> builtin input rejected.
        let diagnostics = wire_diagnostics(
            source_node(Some("python"), false, false, "dynamic"),
            builtin_wire_node("target", "bool", "bool"),
        );
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");

        // Python dynamic -> return input rejected.
        let mut return_node = builtin_wire_node("target", "int", "int");
        return_node.title = "return".into();
        let diagnostics = wire_diagnostics(
            source_node(Some("python"), false, false, "dynamic"),
            return_node,
        );
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");

        // Dynamic cannot target resources.
        let diagnostics = wire_diagnostics(
            source_node(Some("python"), false, false, "dynamic"),
            target_node(Some("python"), false, false, "queue<Value>"),
        );
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(
            diagnostics[0]
                .message
                .contains("dynamic cannot target resources"),
            "{diagnostics:?}"
        );

        // Resources cannot be passed into dynamic pins.
        let diagnostics = wire_diagnostics(
            builtin_wire_node("source", "int", "queue<Value>"),
            target_node(Some("python"), false, false, "dynamic"),
        );
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(
            diagnostics[0].message.contains("resource"),
            "{diagnostics:?}"
        );
    }

    #[test]
    fn graph_start_and_return_reject_dynamic_pin_types() {
        let mut start = CanvasNode {
            id: "start".into(),
            title: "start".into(),
            kind: CanvasNodeKind::Builtin,
            definition: Some(NodeDefinition::builtin("start", 0, 1)),
            pins: vec![CanvasPin {
                id: "start-out".into(),
                kind: PinKind::Data,
                side: PinSide::Output,
                label: Some("x".into()),
                data_type: Some("dynamic".into()),
                is_error: false,
                ordinal: 0,
            }],
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 80.0,
            literal_value: None,
            event_name: None,
            signal_id: None,
            event_mode: None,
            variable_name: None,
        };
        start.pins.push(CanvasPin {
            id: "start-exec".into(),
            kind: PinKind::Exec,
            side: PinSide::Output,
            label: Some("0".into()),
            data_type: None,
            is_error: false,
            ordinal: 0,
        });
        let mut return_node = builtin_wire_node("return", "dynamic", "int");
        return_node.title = "return".into();
        return_node
            .pins
            .retain(|pin| pin.side == PinSide::Input && pin.kind == PinKind::Data);
        let graph = CanvasGraph {
            nodes: vec![start, return_node],
            wires: vec![],
            comments: vec![],
        };
        let diagnostics = validate_canvas_graph(&graph, None, None, None);
        assert!(
            diagnostics
                .iter()
                .filter(|diagnostic| diagnostic.code == "dynamic-pin-not-allowed")
                .count()
                >= 2,
            "{diagnostics:?}"
        );
    }

    fn queue_var_node(id: &str, variable: &GraphVariableDef) -> CanvasNode {
        let mut definition = crate::model::NodeDefinition::builtin("var", 0, 0);
        definition.outputs = vec![crate::model::PinSpec::new("value", "queue<T>")];
        CanvasNode {
            id: id.into(),
            title: "var".into(),
            kind: CanvasNodeKind::Builtin,
            definition: Some(definition),
            pins: vec![CanvasPin {
                id: format!("{id}-out"),
                kind: PinKind::Data,
                side: PinSide::Output,
                label: Some(variable.name.clone()),
                data_type: Some(variable.data_type.clone()),
                is_error: false,
                ordinal: 0,
            }],
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 80.0,
            literal_value: None,
            event_name: None,
            signal_id: None,
            event_mode: None,
            variable_name: Some(variable.name.clone()),
        }
    }

    fn queue_script_node(id: &str, language: &str, queue_type: &str) -> CanvasNode {
        let definition = NodeDefinition {
            name: id.into(),
            language: Some(language.into()),
            language_version: Some("1.0".into()),
            script: Some("lib.py".into()),
            kind: crate::model::NodeKind::Script,
            inputs: vec![crate::model::PinSpec::new("commands", queue_type)],
            ..NodeDefinition::builtin(id, 0, 0)
        };
        CanvasNode {
            id: id.into(),
            title: id.into(),
            kind: CanvasNodeKind::Script,
            definition: Some(definition),
            pins: vec![
                CanvasPin {
                    id: format!("{id}-in"),
                    kind: PinKind::Data,
                    side: PinSide::Input,
                    label: Some("commands".into()),
                    data_type: Some(queue_type.into()),
                    is_error: false,
                    ordinal: 0,
                },
                CanvasPin {
                    id: format!("{id}-out"),
                    kind: PinKind::Data,
                    side: PinSide::Output,
                    label: Some("out".into()),
                    data_type: Some("int".into()),
                    is_error: false,
                    ordinal: 0,
                },
            ],
            x: 0.0,
            y: 0.0,
            width: 100.0,
            height: 80.0,
            literal_value: None,
            event_name: None,
            signal_id: None,
            event_mode: None,
            variable_name: None,
        }
    }

    fn queue_variable(language: Option<&str>, data_type: &str) -> GraphVariableDef {
        GraphVariableDef {
            id: Some("v-q".into()),
            name: "jobs".into(),
            data_type: data_type.into(),
            scope: language
                .map(|_| "language".into())
                .or(Some("agnostic".into())),
            language: language.map(str::to_string),
            declared_type: None,
            kind: Some("queue".into()),
            capacity: Some(64),
            on_full: Some("error".into()),
            initial_value: Some(serde_json::Value::Null),
        }
    }

    fn queue_wire_graph(
        script_language: &str,
        queue_type: &str,
    ) -> (CanvasGraph, GraphVariableDef) {
        let variable = queue_variable(Some("python"), "queue<Value>");
        let var = queue_var_node("var-q", &variable);
        let script = queue_script_node("script", script_language, queue_type);
        let graph = CanvasGraph {
            nodes: vec![var, script],
            wires: vec![crate::canvas::CanvasWire {
                id: "wire-q".into(),
                source_node_id: "var-q".into(),
                source_pin_id: "var-q-out".into(),
                target_node_id: "script".into(),
                target_pin_id: "script-in".into(),
                kind: PinKind::Data,
                is_error: false,
                data_type: Some(queue_type.into()),
                waypoints: vec![],
                style: crate::canvas::WireStyle::Straight,
            }],
            comments: vec![],
        };
        (graph, variable)
    }

    #[test]
    fn queue_capability_requires_language_match_and_one_consumer() {
        let (graph, variable) = queue_wire_graph("python", "queue<Value>");
        let context = CanvasGraphVarsContext {
            variables: std::slice::from_ref(&variable),
            loaded: true,
            signals: None,
            signals_loaded: false,
        };
        let diagnostics = validate_canvas_graph(&graph, None, None, Some(&context));
        assert!(
            !diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "queue-capability-language"
                    || diagnostic.code == "resource-boundary"),
            "{diagnostics:?}"
        );

        // Language-neutral queues stay graph-level only.
        let neutral = queue_variable(None, "queue<Value>");
        let context = CanvasGraphVarsContext {
            variables: std::slice::from_ref(&neutral),
            loaded: true,
            signals: None,
            signals_loaded: false,
        };
        let diagnostics = validate_canvas_graph(&graph, None, None, Some(&context));
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "queue-capability-language"
                    && diagnostic.message.contains("language-neutral")),
            "{diagnostics:?}"
        );

        // Mismatched configured language is rejected.
        let rust_queue = queue_variable(Some("rust"), "queue<int>");
        let (rust_graph, _) = queue_wire_graph("rust", "queue<int>");
        let context = CanvasGraphVarsContext {
            variables: std::slice::from_ref(&rust_queue),
            loaded: true,
            signals: None,
            signals_loaded: false,
        };
        let diagnostics = validate_canvas_graph(&rust_graph, None, None, Some(&context));
        assert!(
            !diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "queue-capability-language"),
            "{diagnostics:?}"
        );
        let (python_graph, _) = queue_wire_graph("python", "queue<Value>");
        let context = CanvasGraphVarsContext {
            variables: std::slice::from_ref(&rust_queue),
            loaded: true,
            signals: None,
            signals_loaded: false,
        };
        let diagnostics = validate_canvas_graph(&python_graph, None, None, Some(&context));
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "queue-capability-language"),
            "{diagnostics:?}"
        );

        // Passing the same queue handle to two draining script components is rejected.
        let variable = queue_variable(Some("python"), "queue<Value>");
        let var = queue_var_node("var-q", &variable);
        let first = queue_script_node("first", "python", "queue<Value>");
        let second = queue_script_node("second", "python", "queue<Value>");
        let graph = CanvasGraph {
            nodes: vec![var, first, second],
            wires: vec![
                crate::canvas::CanvasWire {
                    id: "wire-a".into(),
                    source_node_id: "var-q".into(),
                    source_pin_id: "var-q-out".into(),
                    target_node_id: "first".into(),
                    target_pin_id: "first-in".into(),
                    kind: PinKind::Data,
                    is_error: false,
                    data_type: Some("queue<Value>".into()),
                    waypoints: vec![],
                    style: crate::canvas::WireStyle::Straight,
                },
                crate::canvas::CanvasWire {
                    id: "wire-b".into(),
                    source_node_id: "var-q".into(),
                    source_pin_id: "var-q-out".into(),
                    target_node_id: "second".into(),
                    target_pin_id: "second-in".into(),
                    kind: PinKind::Data,
                    is_error: false,
                    data_type: Some("queue<Value>".into()),
                    waypoints: vec![],
                    style: crate::canvas::WireStyle::Straight,
                },
            ],
            comments: vec![],
        };
        let context = CanvasGraphVarsContext {
            variables: std::slice::from_ref(&variable),
            loaded: true,
            signals: None,
            signals_loaded: false,
        };
        let diagnostics = validate_canvas_graph(&graph, None, None, Some(&context));
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "queue-multiple-consumers"
                    && diagnostic.message.contains("first")
                    && diagnostic.message.contains("second")),
            "{diagnostics:?}"
        );
    }

    #[test]
    fn queue_item_wire_types_and_builtins() {
        // Queue generic matching accepts queue<T>/item T builtin pins and any queue.
        assert!(matches!(
            check_wire_data_type("queue<Value>", "queue<T>", false, false, false, false),
            WireDataTypeCheck::Ok
        ));
        assert!(matches!(
            check_wire_data_type("int", "T", false, false, false, false),
            WireDataTypeCheck::Ok
        ));
        assert!(matches!(
            check_wire_data_type("queue<int>", "queue<string>", false, false, false, false),
            WireDataTypeCheck::Mismatch { .. }
        ));

        let builtins = crate::catalog::builtin_nodes();
        let add_def = builtins
            .iter()
            .find(|node| node.name == "add_to_queue")
            .unwrap()
            .clone();
        let mut counter = 0usize;
        let mut add = crate::canvas::create_node_from_definition(&add_def, 0.0, 0.0, |prefix| {
            counter += 1;
            format!("{prefix}-add-{counter}")
        });
        add.id = "add".into();
        // Wire an int item into a queue<int> and verify no mismatch.
        let item_source = builtin_wire_node("item", "int", "int");
        let queue_source = builtin_wire_node("queue", "queue<int>", "queue<int>");
        let queue_pin = add
            .pins
            .iter()
            .find(|pin| pin.side == PinSide::Input && pin.label.as_deref() == Some("queue"))
            .unwrap()
            .id
            .clone();
        let item_pin = add
            .pins
            .iter()
            .find(|pin| pin.side == PinSide::Input && pin.label.as_deref() == Some("item"))
            .unwrap()
            .id
            .clone();
        let graph = CanvasGraph {
            nodes: vec![queue_source, item_source, add],
            wires: vec![
                crate::canvas::CanvasWire {
                    id: "wire-q".into(),
                    source_node_id: "queue".into(),
                    source_pin_id: "queue-out".into(),
                    target_node_id: "add".into(),
                    target_pin_id: queue_pin,
                    kind: PinKind::Data,
                    is_error: false,
                    data_type: Some("queue<int>".into()),
                    waypoints: vec![],
                    style: crate::canvas::WireStyle::Straight,
                },
                crate::canvas::CanvasWire {
                    id: "wire-i".into(),
                    source_node_id: "item".into(),
                    source_pin_id: "item-out".into(),
                    target_node_id: "add".into(),
                    target_pin_id: item_pin,
                    kind: PinKind::Data,
                    is_error: false,
                    data_type: Some("int".into()),
                    waypoints: vec![],
                    style: crate::canvas::WireStyle::Straight,
                },
            ],
            comments: vec![],
        };
        let diagnostics = validate_canvas_graph(&graph, None, None, None);
        assert!(
            !diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code == "data-type-mismatch"),
            "{diagnostics:?}"
        );
    }
}
