//! Pure canvas node configuration/pin editing operations mirrored from
//! `CanvasInner.svelte` helpers (`updateLiteralValue`, `updateEventNode`,
//! `syncVariableNodeCanvas`, dynamic exec pins, start/return/break_tuple pins).

use crate::canvas::{
    CanvasNode, CanvasNodeKind, CanvasPin, MAX_VARIABLE_EXEC_PINS, MIN_VARIABLE_EXEC_PINS, PinKind,
    PinSide, dynamic_exec_side_for_builtin, expected_pins_for_definition, measure_node,
};
use crate::literals::infer_literal_type;
use crate::model::{GraphSignalDef, GraphVariableDef, NodeDefinition, NodeKind};

/// Synchronize a canvas node instance with an updated project definition:
/// refresh its kind/definition and rebuild its pins while preserving ids for
/// matching pins so existing wires survive unchanged pins. Returns whether the
/// node changed and the ids of pins that were removed.
pub fn sync_node_from_definition(
    node: &mut CanvasNode,
    definition: &NodeDefinition,
    mut make_id: impl FnMut(&str) -> String,
) -> (bool, Vec<String>) {
    let before = node.clone();
    node.kind = match definition.kind {
        NodeKind::Script => CanvasNodeKind::Script,
        NodeKind::Graph => CanvasNodeKind::Graph,
        NodeKind::Primitive | NodeKind::Builtin => CanvasNodeKind::Builtin,
    };
    node.definition = Some(definition.clone());
    let expected = expected_pins_for_definition(definition);
    let existing = node.pins.clone();
    let mut used: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut pins = Vec::with_capacity(expected.len());
    for pin in expected {
        let same_kind = |candidate: &&CanvasPin| {
            !used.contains(&candidate.id)
                && candidate.kind == pin.kind
                && candidate.side == pin.side
                && candidate.is_error == pin.is_error
        };
        let matched = existing
            .iter()
            .filter(same_kind)
            .find(|candidate| match (&candidate.label, &pin.label) {
                (Some(left), Some(right)) => left.trim() == right.trim(),
                (None, None) => true,
                _ => false,
            })
            .or_else(|| {
                existing
                    .iter()
                    .filter(same_kind)
                    .find(|candidate| candidate.ordinal == pin.ordinal)
            })
            .or_else(|| existing.iter().find(same_kind))
            .cloned();
        let id = if let Some(matched) = matched {
            used.insert(matched.id.clone());
            matched.id
        } else {
            make_id("pin")
        };
        pins.push(CanvasPin {
            id,
            kind: pin.kind,
            side: pin.side,
            label: pin.label,
            data_type: pin.data_type,
            is_error: pin.is_error,
            ordinal: pin.ordinal,
        });
    }
    let new_ids: std::collections::HashSet<&str> = pins.iter().map(|pin| pin.id.as_str()).collect();
    let removed: Vec<String> = existing
        .iter()
        .filter(|pin| !new_ids.contains(pin.id.as_str()))
        .map(|pin| pin.id.clone())
        .collect();
    node.pins = pins;
    sync_node_layout(node);
    let changed = node.kind != before.kind
        || node.pins != before.pins
        || node.width != before.width
        || node.height != before.height;
    (changed, removed)
}

pub fn sync_node_layout(node: &mut CanvasNode) {
    let (width, height) = measure_node(&node.pins);
    node.width = width;
    node.height = height;
}

pub fn update_literal_value(node: &mut CanvasNode, value: &str) -> bool {
    if node.title != "literal" {
        return false;
    }
    let before = node.clone();
    let literal_type = infer_literal_type(value);
    node.literal_value = Some(value.to_string());
    for pin in &mut node.pins {
        if pin.kind == PinKind::Data && pin.side == PinSide::Output {
            pin.data_type = Some(literal_type.clone());
        }
    }
    sync_node_layout(node);
    *node != before
}

pub fn set_event_name(node: &mut CanvasNode, value: &str) -> bool {
    if node.title != "emit" && node.title != "listen" {
        return false;
    }
    if node.event_name.as_deref() == Some(value) {
        return false;
    }
    node.event_name = Some(value.to_string());
    true
}

/// Mirrors `updateEventNode` signal selection: picking a declared signal sets
/// both `signal_id` and `event_name`, clearing it resets to legacy event names.
pub fn select_event_signal(node: &mut CanvasNode, signal: Option<&GraphSignalDef>) -> bool {
    if node.title != "emit" && node.title != "listen" {
        return false;
    }
    let (signal_id, event_name) = match signal {
        Some(signal) => (Some(signal.id.clone()), signal.name.clone()),
        None => (None, String::new()),
    };
    if node.signal_id == signal_id && node.event_name.as_deref() == Some(event_name.as_str()) {
        return false;
    }
    node.signal_id = signal_id;
    node.event_name = Some(event_name);
    true
}

pub fn set_event_mode(node: &mut CanvasNode, mode: crate::canvas::EventMode) -> bool {
    if node.title != "emit" || node.event_mode == Some(mode) {
        return false;
    }
    node.event_mode = Some(mode);
    true
}

/// Rebuild an `emit` or `listen` node's data pins from a declared signal's
/// outputs (or the generic legacy `payload: Value` pin when `signal` is `None`).
/// Existing pins with matching output names keep their ids; returns whether the
/// node changed and the list of removed data pin ids so callers can prune wires.
pub fn sync_event_node(
    node: &mut CanvasNode,
    signal: Option<&GraphSignalDef>,
    mut make_id: impl FnMut(&str) -> String,
) -> (bool, Vec<String>) {
    if node.title != "emit" && node.title != "listen" {
        return (false, Vec::new());
    }
    let before = node.clone();
    let legacy;
    let outputs = match signal {
        Some(signal) => signal.outputs.as_slice(),
        None => {
            legacy = GraphSignalDef::legacy("");
            legacy.outputs.as_slice()
        }
    };
    let side = if node.title == "emit" {
        PinSide::Input
    } else {
        PinSide::Output
    };
    let existing_data: Vec<CanvasPin> = node
        .pins
        .iter()
        .filter(|pin| pin.kind == PinKind::Data && pin.side == side)
        .cloned()
        .collect();
    let mut used_existing: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut pins: Vec<CanvasPin> = node
        .pins
        .iter()
        .filter(|pin| pin.kind == PinKind::Exec)
        .cloned()
        .collect();
    for (index, output) in outputs.iter().enumerate() {
        let name = output.name.trim().to_string();
        let data_type = output.data_type.trim().to_string();
        let matched = existing_data
            .iter()
            .find(|pin| {
                !used_existing.contains(&pin.id)
                    && pin
                        .label
                        .as_deref()
                        .map(str::trim)
                        .is_some_and(|label| label == name)
            })
            .or_else(|| {
                existing_data.get(index).filter(|pin| {
                    !used_existing.contains(&pin.id)
                        && !existing_data.iter().any(|other| {
                            !used_existing.contains(&other.id)
                                && other
                                    .label
                                    .as_deref()
                                    .map(str::trim)
                                    .is_some_and(|label| label == name)
                        })
                })
            })
            .cloned();
        let pin_id = if let Some(matched) = &matched {
            used_existing.insert(matched.id.clone());
            matched.id.clone()
        } else {
            make_id("pin")
        };
        pins.push(CanvasPin {
            id: pin_id,
            kind: PinKind::Data,
            side,
            label: Some(name),
            data_type: Some(data_type),
            is_error: false,
            ordinal: index,
        });
    }
    let new_ids: std::collections::HashSet<&str> = pins.iter().map(|pin| pin.id.as_str()).collect();
    let removed: Vec<String> = node
        .pins
        .iter()
        .filter(|pin| pin.kind == PinKind::Data && !new_ids.contains(pin.id.as_str()))
        .map(|pin| pin.id.clone())
        .collect();
    node.pins = pins;
    sync_node_layout(node);
    (*node != before, removed)
}

pub fn sync_variable_node(
    node: &mut CanvasNode,
    variable_name: &str,
    variables: &[GraphVariableDef],
    mut make_id: impl FnMut(&str) -> String,
) -> bool {
    if node.title != "var" && node.title != "var_set" {
        return false;
    }
    let before = node.clone();
    let trimmed_name = variable_name.trim();
    let variable = variables.iter().find(|item| item.name == trimmed_name);
    let data_type = variable
        .map(|item| item.data_type.clone())
        .unwrap_or_else(|| {
            if node.title == "var" {
                "queue".into()
            } else {
                "Value".into()
            }
        });
    let pin_label = if trimmed_name.is_empty() {
        "value".to_string()
    } else {
        trimmed_name.to_string()
    };

    let output_existing = node
        .pins
        .iter()
        .find(|pin| pin.kind == PinKind::Data && pin.side == PinSide::Output)
        .map(|pin| pin.id.clone());
    let output_pin_id = output_existing.unwrap_or_else(|| make_id("pin"));

    let input_pin_id = if node.title == "var_set" {
        let existing = node
            .pins
            .iter()
            .find(|pin| pin.kind == PinKind::Data && pin.side == PinSide::Input)
            .map(|pin| pin.id.clone());
        Some(existing.unwrap_or_else(|| make_id("pin")))
    } else {
        None
    };

    for pin in &mut node.pins {
        if pin.kind != PinKind::Data {
            continue;
        }
        if pin.side == PinSide::Output && pin.id == output_pin_id {
            pin.label = Some(pin_label.clone());
            pin.data_type = Some(data_type.clone());
        }
        if input_pin_id.as_deref() == Some(pin.id.as_str()) && pin.side == PinSide::Input {
            pin.label = Some(pin_label.clone());
            pin.data_type = Some(data_type.clone());
        }
    }
    if !node.pins.iter().any(|pin| {
        pin.id == output_pin_id && pin.kind == PinKind::Data && pin.side == PinSide::Output
    }) {
        node.pins.push(CanvasPin {
            id: output_pin_id,
            kind: PinKind::Data,
            side: PinSide::Output,
            label: Some(pin_label.clone()),
            data_type: Some(data_type.clone()),
            is_error: false,
            ordinal: next_ordinal(
                node.pins
                    .iter()
                    .filter(|pin| pin.kind == PinKind::Data && pin.side == PinSide::Output),
            ),
        });
    }
    if let Some(input_pin_id) = input_pin_id
        && !node.pins.iter().any(|pin| {
            pin.id == input_pin_id && pin.kind == PinKind::Data && pin.side == PinSide::Input
        })
    {
        node.pins.push(CanvasPin {
            id: input_pin_id,
            kind: PinKind::Data,
            side: PinSide::Input,
            label: Some(pin_label.clone()),
            data_type: Some(data_type.clone()),
            is_error: false,
            ordinal: next_ordinal(
                node.pins
                    .iter()
                    .filter(|pin| pin.kind == PinKind::Data && pin.side == PinSide::Input),
            ),
        });
    }
    node.variable_name = Some(trimmed_name.to_string());
    sync_node_layout(node);
    *node != before
}

pub fn next_ordinal<'a>(pins: impl Iterator<Item = &'a CanvasPin>) -> usize {
    pins.map(|pin| pin.ordinal + 1).max().unwrap_or(0)
}

pub fn add_exec_pin(
    node: &mut CanvasNode,
    side: PinSide,
    mut make_id: impl FnMut(&str) -> String,
) -> Result<bool, String> {
    if dynamic_exec_side_for_builtin(&node.title) != Some(side) {
        return Ok(false);
    }
    let side_pins: Vec<&CanvasPin> = node
        .pins
        .iter()
        .filter(|pin| pin.kind == PinKind::Exec && pin.side == side)
        .collect();
    if side_pins.len() >= MAX_VARIABLE_EXEC_PINS {
        return Err(format!("Maximum {MAX_VARIABLE_EXEC_PINS} exec pins"));
    }
    let ordinal = next_ordinal(side_pins.into_iter());
    node.pins.push(CanvasPin {
        id: make_id("pin"),
        kind: PinKind::Exec,
        side,
        label: None,
        data_type: None,
        is_error: false,
        ordinal,
    });
    sync_node_layout(node);
    Ok(true)
}

pub fn remove_exec_pin(node: &mut CanvasNode, pin_id: &str) -> Result<bool, String> {
    let Some(target) = node.pins.iter().find(|pin| pin.id == pin_id).cloned() else {
        return Ok(false);
    };
    if target.kind != PinKind::Exec {
        return Ok(false);
    }
    let side_count = node
        .pins
        .iter()
        .filter(|pin| pin.kind == PinKind::Exec && pin.side == target.side)
        .count();
    if side_count <= MIN_VARIABLE_EXEC_PINS {
        return Err(format!(
            "At least {MIN_VARIABLE_EXEC_PINS} exec pins are required"
        ));
    }
    let mut remaining: Vec<CanvasPin> = node
        .pins
        .iter()
        .filter(|pin| pin.kind == PinKind::Exec && pin.side == target.side && pin.id != pin_id)
        .cloned()
        .collect();
    remaining.sort_by_key(|pin| pin.ordinal);
    let ordinals: std::collections::HashMap<String, usize> = remaining
        .into_iter()
        .enumerate()
        .map(|(ordinal, pin)| (pin.id, ordinal))
        .collect();
    node.pins.retain(|pin| pin.id != pin_id);
    for pin in &mut node.pins {
        if let Some(ordinal) = ordinals.get(&pin.id) {
            pin.ordinal = *ordinal;
        }
    }
    sync_node_layout(node);
    Ok(true)
}

pub fn next_break_tuple_label(outputs: &[&CanvasPin]) -> String {
    let used: std::collections::HashSet<String> = outputs
        .iter()
        .map(|pin| pin.label.as_deref().unwrap_or("").trim().to_string())
        .filter(|label| !label.is_empty())
        .collect();
    let mut index = 0usize;
    loop {
        let label = format!("item{index}");
        if !used.contains(&label) {
            return label;
        }
        index += 1;
    }
}

pub fn add_break_tuple_output(
    node: &mut CanvasNode,
    mut make_id: impl FnMut(&str) -> String,
) -> bool {
    if node.title != "break_tuple" {
        return false;
    }
    let outputs: Vec<&CanvasPin> = node
        .pins
        .iter()
        .filter(|pin| pin.kind == PinKind::Data && pin.side == PinSide::Output)
        .collect();
    let label = next_break_tuple_label(&outputs);
    let ordinal = next_ordinal(outputs.into_iter());
    node.pins.push(CanvasPin {
        id: make_id("pin"),
        kind: PinKind::Data,
        side: PinSide::Output,
        label: Some(label),
        data_type: Some("Value".into()),
        is_error: false,
        ordinal,
    });
    sync_node_layout(node);
    true
}

/// Removes a pin (with its original ordinal) and syncs node layout.
/// Returns false when the pin was not found.
pub fn remove_pin(node: &mut CanvasNode, pin_id: &str) -> bool {
    let before = node.pins.len();
    node.pins.retain(|pin| pin.id != pin_id);
    if node.pins.len() == before {
        return false;
    }
    sync_node_layout(node);
    true
}

/// Remove a break_tuple output while reindexing remaining data outputs. Refuses
/// to remove the last output pin.
pub fn remove_break_tuple_output(node: &mut CanvasNode, pin_id: &str) -> bool {
    if node.title != "break_tuple" {
        return false;
    }
    let output_count = node
        .pins
        .iter()
        .filter(|pin| pin.kind == PinKind::Data && pin.side == PinSide::Output)
        .count();
    if output_count <= 1 {
        return false;
    }
    let mut ordinal = 0usize;
    let mut removed = false;
    let mut next = Vec::with_capacity(node.pins.len());
    for pin in &node.pins {
        if pin.id == pin_id && pin.kind == PinKind::Data && pin.side == PinSide::Output {
            removed = true;
            continue;
        }
        let mut pin = pin.clone();
        if pin.kind == PinKind::Data && pin.side == PinSide::Output {
            pin.ordinal = ordinal;
            ordinal += 1;
        }
        next.push(pin);
    }
    if !removed {
        return false;
    }
    node.pins = next;
    sync_node_layout(node);
    true
}

pub fn set_pin_label(node: &mut CanvasNode, pin_id: &str, label: &str) -> bool {
    let before = node.clone();
    for pin in &mut node.pins {
        if pin.id == pin_id {
            pin.label = Some(label.to_string());
        }
    }
    if *node == before {
        return false;
    }
    sync_node_layout(node);
    true
}

pub fn set_pin_type(node: &mut CanvasNode, pin_id: &str, data_type: &str) -> bool {
    let before = node.clone();
    for pin in &mut node.pins {
        if pin.id == pin_id {
            pin.data_type = Some(data_type.to_string());
        }
    }
    if *node == before {
        return false;
    }
    sync_node_layout(node);
    true
}

pub fn add_start_input(node: &mut CanvasNode, mut make_id: impl FnMut(&str) -> String) -> bool {
    if node.title != "start" {
        return false;
    }
    let outputs: Vec<&CanvasPin> = node
        .pins
        .iter()
        .filter(|pin| pin.kind == PinKind::Data && pin.side == PinSide::Output)
        .collect();
    let names: std::collections::HashSet<String> = outputs
        .iter()
        .map(|pin| pin.label.as_deref().unwrap_or("").trim().to_string())
        .collect();
    let mut suffix = 1usize;
    while names.contains(&format!("input{suffix}")) {
        suffix += 1;
    }
    let ordinal = next_ordinal(outputs.into_iter());
    node.pins.push(CanvasPin {
        id: make_id("pin"),
        kind: PinKind::Data,
        side: PinSide::Output,
        label: Some(format!("input{suffix}")),
        data_type: Some("string".into()),
        is_error: false,
        ordinal,
    });
    sync_node_layout(node);
    true
}

pub fn add_return_output(node: &mut CanvasNode, mut make_id: impl FnMut(&str) -> String) -> bool {
    if node.title != "return" {
        return false;
    }
    let inputs: Vec<&CanvasPin> = node
        .pins
        .iter()
        .filter(|pin| pin.kind == PinKind::Data && pin.side == PinSide::Input)
        .collect();
    let names: std::collections::HashSet<String> = inputs
        .iter()
        .map(|pin| pin.label.as_deref().unwrap_or("").trim().to_string())
        .collect();
    let mut suffix = 1usize;
    while names.contains(&format!("output{suffix}")) {
        suffix += 1;
    }
    let ordinal = next_ordinal(inputs.into_iter());
    node.pins.push(CanvasPin {
        id: make_id("pin"),
        kind: PinKind::Data,
        side: PinSide::Input,
        label: Some(format!("output{suffix}")),
        data_type: Some("string".into()),
        is_error: false,
        ordinal,
    });
    sync_node_layout(node);
    true
}

fn is_callable_node(node: &CanvasNode) -> bool {
    node.definition
        .as_ref()
        .is_some_and(|definition| definition.kind != NodeKind::Builtin)
        && node.kind != CanvasNodeKind::Builtin
}

/// Mirrors `updateNodeConfigFields` callable reference behavior. Returns
/// `(changed, removed_pin_ids)` so the caller can drop wires referencing any
/// removed callable_ref output pin.
pub fn sync_callable_reference(
    node: &mut CanvasNode,
    expose_reference: bool,
    mut make_id: impl FnMut(&str) -> String,
) -> (bool, Vec<String>) {
    if !is_callable_node(node) {
        return (false, Vec::new());
    }
    let before = node.clone();
    let callable_frozen = node.callable_frozen.unwrap_or(true);
    let ref_pin_id = node
        .pins
        .iter()
        .find(|pin| {
            pin.kind == PinKind::Data
                && pin.side == PinSide::Output
                && pin.label.as_deref() == Some("callable_ref")
        })
        .map(|pin| pin.id.clone());
    let mut removed = Vec::new();
    if expose_reference {
        if ref_pin_id.is_none() {
            let ordinal = next_ordinal(
                node.pins
                    .iter()
                    .filter(|pin| pin.kind == PinKind::Data && pin.side == PinSide::Output),
            );
            node.pins.push(CanvasPin {
                id: make_id("pin"),
                kind: PinKind::Data,
                side: PinSide::Output,
                label: Some("callable_ref".into()),
                data_type: Some("callable".into()),
                is_error: false,
                ordinal,
            });
        }
    } else if let Some(pin_id) = ref_pin_id {
        node.pins.retain(|pin| pin.id != pin_id);
        removed.push(pin_id);
    }
    node.expose_reference = Some(expose_reference);
    node.callable_frozen = Some(callable_frozen);
    sync_node_layout(node);
    (*node != before, removed)
}

pub fn set_callable_frozen(node: &mut CanvasNode, frozen: bool) -> bool {
    if !is_callable_node(node) || node.callable_frozen == Some(frozen) {
        return false;
    }
    node.callable_frozen = Some(frozen);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::create_node_from_definition;
    use crate::catalog;
    use crate::model::NodeDefinition;

    fn builtin(name: &str) -> CanvasNode {
        let def = catalog::builtin_nodes()
            .into_iter()
            .find(|def| def.name == name)
            .unwrap();
        let mut counter = 0usize;
        create_node_from_definition(&def, 0.0, 0.0, |prefix| {
            counter += 1;
            format!("{prefix}-x{counter}")
        })
    }

    fn pin<'a>(node: &'a CanvasNode, label: &str) -> &'a CanvasPin {
        node.pins
            .iter()
            .find(|pin| pin.label.as_deref() == Some(label))
            .unwrap()
    }

    #[test]
    fn literal_updates_value_and_output_type() {
        let mut node = builtin("literal");
        assert!(update_literal_value(&mut node, "42"));
        assert_eq!(node.literal_value.as_deref(), Some("42"));
        assert_eq!(pin(&node, "value").data_type.as_deref(), Some("int"));
        assert!(!update_literal_value(&mut node, "42"));
        assert!(update_literal_value(&mut node, "[1, 2]"));
        assert_eq!(pin(&node, "value").data_type.as_deref(), Some("list"));
    }

    #[test]
    fn event_configuration_tracks_signal_and_mode() {
        let mut emit = builtin("emit");
        let signal = GraphSignalDef {
            id: "sig-1".into(),
            name: "tick".into(),
            outputs: vec![],
            passthrough: false,
        };
        assert!(set_event_name(&mut emit, "tick"));
        assert_eq!(emit.event_name.as_deref(), Some("tick"));
        assert!(select_event_signal(&mut emit, Some(&signal)));
        assert_eq!(emit.signal_id.as_deref(), Some("sig-1"));
        assert_eq!(emit.event_name.as_deref(), Some("tick"));
        assert!(select_event_signal(&mut emit, None));
        assert_eq!(emit.signal_id, None);
        assert_eq!(emit.event_name.as_deref(), Some(""));
        assert!(set_event_mode(
            &mut emit,
            crate::canvas::EventMode::Parallel
        ));
        assert!(!set_event_mode(
            &mut emit,
            crate::canvas::EventMode::Parallel
        ));
        let mut listen = builtin("listen");
        assert!(!set_event_mode(
            &mut listen,
            crate::canvas::EventMode::Parallel
        ));
    }

    #[test]
    fn variable_sync_updates_pins_and_adds_missing_pins() {
        let mut node = builtin("var_set");
        let variables = vec![GraphVariableDef {
            id: Some("v1".into()),
            name: "count".into(),
            data_type: "int".into(),
            scope: None,
            language: None,
            declared_type: None,
            kind: None,
            capacity: None,
            on_full: None,
            initial_value: None,
        }];
        assert!(sync_variable_node(
            &mut node,
            " count ",
            &variables,
            |prefix| { format!("{prefix}-new") }
        ));
        assert_eq!(node.variable_name.as_deref(), Some("count"));
        assert_eq!(
            node.pins
                .iter()
                .find(|pin| pin.kind == PinKind::Data && pin.side == PinSide::Input)
                .unwrap()
                .data_type
                .as_deref(),
            Some("int")
        );
        assert_eq!(
            node.pins
                .iter()
                .find(|pin| pin.kind == PinKind::Data && pin.side == PinSide::Output)
                .unwrap()
                .label
                .as_deref(),
            Some("count")
        );
        // Missing variable uses fallback types.
        let mut var = builtin("var");
        assert!(sync_variable_node(&mut var, "missing", &[], |prefix| {
            format!("{prefix}-new")
        }));
        assert_eq!(pin(&var, "missing").data_type.as_deref(), Some("queue"));
    }

    #[test]
    fn exec_pin_add_and_remove_respect_bounds() {
        let mut fork = builtin("fork");
        for pin_number in 1..=(MAX_VARIABLE_EXEC_PINS - 2) {
            assert_eq!(
                add_exec_pin(&mut fork, PinSide::Output, |_| format!("p{pin_number}")),
                Ok(true)
            );
        }
        assert!(add_exec_pin(&mut fork, PinSide::Output, |_| "extra".into()).is_err());
        assert_eq!(
            add_exec_pin(&mut fork, PinSide::Input, |_| "x".into()),
            Ok(false)
        );
        let exec_outputs: Vec<String> = fork
            .pins
            .iter()
            .filter(|pin| pin.kind == PinKind::Exec && pin.side == PinSide::Output)
            .map(|pin| pin.id.clone())
            .collect();
        for pin_id in &exec_outputs[2..] {
            assert_eq!(remove_exec_pin(&mut fork, pin_id), Ok(true));
        }
        assert!(remove_exec_pin(&mut fork, &exec_outputs[0]).is_err());
        let remaining: Vec<usize> = fork
            .pins
            .iter()
            .filter(|pin| pin.kind == PinKind::Exec && pin.side == PinSide::Output)
            .map(|pin| pin.ordinal)
            .collect();
        assert_eq!(remaining, vec![0, 1]);
    }

    #[test]
    fn start_return_and_break_tuple_pins_edit() {
        let mut start = builtin("start");
        let mut counter = 0usize;
        assert!(add_start_input(&mut start, |_| {
            counter += 1;
            format!("p{counter}")
        }));
        assert!(add_start_input(&mut start, |_| {
            counter += 1;
            format!("p{counter}")
        }));
        assert_eq!(pin(&start, "input2").id, "p2");
        assert!(set_pin_label(&mut start, "p2", "seed"));
        assert_eq!(pin(&start, "seed").id, "p2");
        assert!(set_pin_type(&mut start, "p2", "int"));
        assert_eq!(pin(&start, "seed").data_type.as_deref(), Some("int"));

        let mut ret = builtin("return");
        assert!(add_return_output(&mut ret, |_| "r1".into()));
        assert!(set_pin_label(&mut ret, "r1", "answer"));
        assert_eq!(pin(&ret, "answer").side, PinSide::Input);

        let mut break_tuple = builtin("break_tuple");
        assert_eq!(next_break_tuple_label(&[]), "item0");
        assert!(add_break_tuple_output(&mut break_tuple, |_| "b1".into()));
        assert_eq!(pin(&break_tuple, "item2").id, "b1");
        let outputs: Vec<String> = break_tuple
            .pins
            .iter()
            .filter(|pin| pin.kind == PinKind::Data && pin.side == PinSide::Output)
            .map(|pin| pin.id.clone())
            .collect();
        assert_eq!(outputs.len(), 3);
        assert!(remove_break_tuple_output(&mut break_tuple, &outputs[1]));
        let outputs_after: Vec<&str> = break_tuple
            .pins
            .iter()
            .filter(|pin| pin.kind == PinKind::Data && pin.side == PinSide::Output)
            .map(|pin| pin.label.as_deref().unwrap())
            .collect();
        assert_eq!(outputs_after, vec!["item0", "item2"]);
        assert!(remove_break_tuple_output(&mut break_tuple, &outputs[0]));
        assert!(!remove_break_tuple_output(&mut break_tuple, &outputs[2]));
    }

    #[test]
    fn callable_reference_adds_and_removes_ref_pin() {
        let def = NodeDefinition::builtin("worker", 1, 1)
            .with_inputs(&[("x", "int")])
            .with_outputs(&[("y", "int")]);
        let mut def = def;
        def.kind = NodeKind::Script;
        let mut counter = 0usize;
        let mut node = create_node_from_definition(&def, 0.0, 0.0, |prefix| {
            counter += 1;
            format!("{prefix}-x{counter}")
        });
        let (changed, removed) = sync_callable_reference(&mut node, true, |_| "ref-pin".into());
        assert!(changed && removed.is_empty());
        assert!(
            node.pins
                .iter()
                .any(|pin| pin.label.as_deref() == Some("callable_ref"))
        );
        assert_eq!(node.callable_frozen, Some(true));
        let (changed, removed) = sync_callable_reference(&mut node, false, |_| "unused".into());
        assert!(changed);
        assert_eq!(removed, vec!["ref-pin"]);
        assert!(
            !node
                .pins
                .iter()
                .any(|pin| pin.label.as_deref() == Some("callable_ref"))
        );
        assert!(set_callable_frozen(&mut node, false));
        assert_eq!(node.callable_frozen, Some(false));
        let mut builtin_node = builtin("branch");
        assert_eq!(
            sync_callable_reference(&mut builtin_node, true, |_| "x".into()),
            (false, Vec::new())
        );
    }

    #[test]
    fn sync_event_node_rebuilds_signal_pins_and_preserves_matching_ids() {
        let builtins = crate::catalog::builtin_nodes();
        let emit_def = builtins.iter().find(|node| node.name == "emit").unwrap();
        let listen_def = builtins.iter().find(|node| node.name == "listen").unwrap();
        let mut emit = crate::canvas::create_node_from_definition(emit_def, 0.0, 0.0, |prefix| {
            format!("{prefix}-1")
        });
        let mut listen =
            crate::canvas::create_node_from_definition(listen_def, 100.0, 0.0, |prefix| {
                format!("{prefix}-2")
            });
        let signal = GraphSignalDef {
            id: "sig-order".into(),
            name: "order".into(),
            outputs: vec![
                crate::model::SignalOutputDef {
                    name: "x".into(),
                    data_type: "int".into(),
                },
                crate::model::SignalOutputDef {
                    name: "label".into(),
                    data_type: "string".into(),
                },
            ],
            passthrough: false,
        };
        let (emit_changed, removed) =
            sync_event_node(&mut emit, Some(&signal), |prefix| format!("{prefix}-new"));
        assert!(emit_changed);
        assert!(removed.is_empty());
        let emit_data: Vec<_> = emit
            .pins
            .iter()
            .filter(|pin| pin.kind == PinKind::Data && pin.side == PinSide::Input)
            .collect();
        assert_eq!(emit_data.len(), 2);
        assert_eq!(emit_data[0].label.as_deref(), Some("x"));
        assert_eq!(emit_data[0].data_type.as_deref(), Some("int"));
        assert_eq!(emit_data[1].label.as_deref(), Some("label"));
        assert_eq!(emit_data[1].data_type.as_deref(), Some("string"));
        assert_eq!(
            emit.pins
                .iter()
                .filter(|pin| pin.kind == PinKind::Exec)
                .count(),
            2
        );
        let (listen_changed, _) =
            sync_event_node(&mut listen, Some(&signal), |prefix| format!("{prefix}-new"));
        assert!(listen_changed);
        let listen_data: Vec<_> = listen
            .pins
            .iter()
            .filter(|pin| pin.kind == PinKind::Data && pin.side == PinSide::Output)
            .collect();
        assert_eq!(listen_data.len(), 2);
        assert_eq!(listen_data[0].label.as_deref(), Some("x"));
        let x_pin_id = listen_data[0].id.clone();
        let label_pin_id = listen_data[1].id.clone();

        // Renaming/removing outputs keeps matching pins and reports removed ids.
        let updated = GraphSignalDef {
            id: "sig-order".into(),
            name: "order".into(),
            outputs: vec![
                crate::model::SignalOutputDef {
                    name: "x".into(),
                    data_type: "int".into(),
                },
                crate::model::SignalOutputDef {
                    name: "note".into(),
                    data_type: "string".into(),
                },
            ],
            passthrough: false,
        };
        let (changed, removed) = sync_event_node(&mut listen, Some(&updated), |prefix| {
            format!("{prefix}-new")
        });
        assert!(changed);
        assert!(removed.is_empty());
        assert_eq!(
            listen
                .pins
                .iter()
                .filter(|pin| pin.kind == PinKind::Data && pin.side == PinSide::Output)
                .count(),
            2
        );
        let x_after = listen
            .pins
            .iter()
            .find(|pin| pin.label.as_deref() == Some("x"))
            .unwrap();
        assert_eq!(x_after.id, x_pin_id);
        let note_after = listen
            .pins
            .iter()
            .find(|pin| pin.label.as_deref() == Some("note"))
            .unwrap();
        assert_eq!(note_after.id, label_pin_id);

        // Removing an output reports its pin id so callers can prune wires.
        let reduced = GraphSignalDef {
            id: "sig-order".into(),
            name: "order".into(),
            outputs: vec![crate::model::SignalOutputDef {
                name: "x".into(),
                data_type: "int".into(),
            }],
            passthrough: false,
        };
        let (changed, removed) = sync_event_node(&mut listen, Some(&reduced), |prefix| {
            format!("{prefix}-new")
        });
        assert!(changed);
        assert_eq!(removed, vec![label_pin_id]);

        // Legacy binding restores a single generic payload pin.
        let (changed, removed) =
            sync_event_node(&mut emit, None, |prefix| format!("{prefix}-legacy"));
        assert!(changed);
        assert_eq!(removed.len(), 1);
        let emit_data: Vec<_> = emit
            .pins
            .iter()
            .filter(|pin| pin.kind == PinKind::Data)
            .collect();
        assert_eq!(emit_data.len(), 1);
        assert_eq!(emit_data[0].label.as_deref(), Some("payload"));
        assert_eq!(emit_data[0].data_type.as_deref(), Some("Value"));
    }
}
