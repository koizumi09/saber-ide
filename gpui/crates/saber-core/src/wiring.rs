//! Pin lookup and wire connection validation, mirrored from
//! `src/lib/canvas/wiring.ts`.

use crate::canvas::{CanvasGraph, CanvasNode, CanvasPin, CanvasWire, PinKind, WireStyle};
use crate::literals::infer_literal_type;
use crate::validation::{WireDataTypeCheck, check_wire_data_type, node_allows_dynamic_pins};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConnectionCheck {
    pub ok: bool,
    pub reason: Option<&'static str>,
}

impl ConnectionCheck {
    fn ok() -> Self {
        Self {
            ok: true,
            reason: None,
        }
    }

    fn rejected(reason: &'static str) -> Self {
        Self {
            ok: false,
            reason: Some(reason),
        }
    }
}

pub fn find_node<'a>(graph: &'a CanvasGraph, node_id: &str) -> Option<&'a CanvasNode> {
    graph.node(node_id)
}

pub fn find_pin<'a>(
    graph: &'a CanvasGraph,
    pin_id: &str,
) -> Option<(&'a CanvasNode, &'a CanvasPin)> {
    for node in &graph.nodes {
        if let Some(pin) = node.pins.iter().find(|pin| pin.id == pin_id) {
            return Some((node, pin));
        }
    }
    None
}

pub fn incoming_wire_for_pin<'a>(graph: &'a CanvasGraph, pin_id: &str) -> Option<&'a CanvasWire> {
    graph.wires.iter().find(|wire| wire.target_pin_id == pin_id)
}

pub fn outgoing_wire_for_pin<'a>(graph: &'a CanvasGraph, pin_id: &str) -> Option<&'a CanvasWire> {
    graph.wires.iter().find(|wire| wire.source_pin_id == pin_id)
}

pub fn connection_limit_reason(
    graph: &CanvasGraph,
    source_pin: &CanvasPin,
    target_pin: &CanvasPin,
) -> Option<&'static str> {
    if target_pin.kind == PinKind::Data && incoming_wire_for_pin(graph, &target_pin.id).is_some() {
        return Some("data input is already connected");
    }
    if source_pin.kind == PinKind::Exec && outgoing_wire_for_pin(graph, &source_pin.id).is_some() {
        return Some("exec output is already connected");
    }
    None
}

pub fn validate_connection_pins(
    graph: &CanvasGraph,
    source_pin_id: &str,
    target_pin_id: &str,
) -> ConnectionCheck {
    let (Some((source_node, source_pin)), Some((target_node, target_pin))) = (
        find_pin(graph, source_pin_id),
        find_pin(graph, target_pin_id),
    ) else {
        return ConnectionCheck::rejected("pin not found");
    };
    if source_pin.side != crate::canvas::PinSide::Output {
        return ConnectionCheck::rejected("source pin must be an output");
    }
    if target_pin.side != crate::canvas::PinSide::Input {
        return ConnectionCheck::rejected("target pin must be an input");
    }
    if source_pin.kind != target_pin.kind {
        return ConnectionCheck::rejected("pin kinds do not match");
    }
    if source_pin.kind == PinKind::Data {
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
            WireDataTypeCheck::Mismatch { .. } => {
                return ConnectionCheck {
                    ok: false,
                    reason: None,
                };
            }
            WireDataTypeCheck::DynamicCannotTargetResource { .. } => {
                return ConnectionCheck::rejected("dynamic cannot target resources");
            }
            WireDataTypeCheck::ResourceCannotEnterDynamic { .. } => {
                return ConnectionCheck::rejected("resources cannot be passed to dynamic pins");
            }
            WireDataTypeCheck::DynamicErrorPin => {
                return ConnectionCheck::rejected("error pins cannot use dynamic");
            }
            WireDataTypeCheck::DynamicToConcreteTarget { .. } => {
                return ConnectionCheck::rejected(
                    "dynamic output must be annotated concrete before non-Python targets",
                );
            }
        }
    }
    if let Some(limit) = connection_limit_reason(graph, source_pin, target_pin) {
        return ConnectionCheck::rejected(limit);
    }
    ConnectionCheck::ok()
}

/// Returns `(source_pin_id, target_pin_id)` oriented output -> input.
pub fn normalize_connection(
    graph: &CanvasGraph,
    first_node_id: &str,
    first_pin_id: &str,
    second_node_id: &str,
    second_pin_id: &str,
) -> Option<(String, String)> {
    let (first_node, first) = find_pin(graph, first_pin_id)?;
    let (second_node, second) = find_pin(graph, second_pin_id)?;
    if first_node.id != first_node_id || second_node.id != second_node_id {
        return None;
    }
    if first.side == crate::canvas::PinSide::Output && second.side == crate::canvas::PinSide::Input
    {
        return Some((first.id.clone(), second.id.clone()));
    }
    if first.side == crate::canvas::PinSide::Input && second.side == crate::canvas::PinSide::Output
    {
        return Some((second.id.clone(), first.id.clone()));
    }
    None
}

pub fn build_wire(
    graph: &CanvasGraph,
    wire_id: &str,
    source_pin_id: &str,
    target_pin_id: &str,
    style: WireStyle,
) -> Option<CanvasWire> {
    let (source_node, source_pin) = find_pin(graph, source_pin_id)?;
    let (target_node, target_pin) = find_pin(graph, target_pin_id)?;
    Some(CanvasWire {
        id: wire_id.into(),
        source_node_id: source_node.id.clone(),
        source_pin_id: source_pin.id.clone(),
        target_node_id: target_node.id.clone(),
        target_pin_id: target_pin.id.clone(),
        kind: source_pin.kind,
        is_error: source_pin.is_error || target_pin.is_error,
        data_type: if source_pin.kind == PinKind::Data {
            source_pin.data_type.clone()
        } else {
            None
        },
        waypoints: Vec::new(),
        style,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WireCandidate {
    pub source_pin_id: String,
    pub target_pin_id: String,
    pub kind: PinKind,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BestEffortWireResult {
    pub wires: Vec<WireCandidate>,
    pub skipped_ambiguous: Vec<WireCandidate>,
    pub skipped_reason: Option<String>,
}

/// Best-effort pair every compatible output of `older_node_id` with inputs of
/// `latest_node_id`, skipping ambiguous one-to-many matches.
pub fn find_best_effort_wire_pairs(
    graph: &CanvasGraph,
    older_node_id: &str,
    latest_node_id: &str,
) -> BestEffortWireResult {
    let (Some(older), Some(latest)) = (
        find_node(graph, older_node_id),
        find_node(graph, latest_node_id),
    ) else {
        return BestEffortWireResult {
            skipped_reason: Some("one of the last two nodes no longer exists".into()),
            ..Default::default()
        };
    };
    let outputs: Vec<&CanvasPin> = older
        .pins
        .iter()
        .filter(|pin| pin.side == crate::canvas::PinSide::Output)
        .collect();
    let inputs: Vec<&CanvasPin> = latest
        .pins
        .iter()
        .filter(|pin| pin.side == crate::canvas::PinSide::Input)
        .collect();
    let mut candidates = Vec::new();
    for source in &outputs {
        for target in &inputs {
            if validate_connection_pins(graph, &source.id, &target.id).ok {
                candidates.push(WireCandidate {
                    source_pin_id: source.id.clone(),
                    target_pin_id: target.id.clone(),
                    kind: source.kind,
                });
            }
        }
    }
    if candidates.is_empty() {
        return BestEffortWireResult {
            skipped_reason: Some(format!(
                "no compatible output on {} can connect to an input on {}",
                older.title, latest.title
            )),
            ..Default::default()
        };
    }
    let mut source_counts: std::collections::HashMap<String, usize> =
        std::collections::HashMap::new();
    let mut target_counts: std::collections::HashMap<String, usize> =
        std::collections::HashMap::new();
    for candidate in &candidates {
        *source_counts
            .entry(candidate.source_pin_id.clone())
            .or_default() += 1;
        *target_counts
            .entry(candidate.target_pin_id.clone())
            .or_default() += 1;
    }
    let mut wires = Vec::new();
    let mut skipped_ambiguous = Vec::new();
    for candidate in candidates {
        if source_counts[&candidate.source_pin_id] == 1
            && target_counts[&candidate.target_pin_id] == 1
        {
            wires.push(candidate);
        } else {
            skipped_ambiguous.push(candidate);
        }
    }
    BestEffortWireResult {
        wires,
        skipped_ambiguous,
        skipped_reason: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::load_project_from_dir;
    use crate::excalidraw::import_excalidraw_file;

    fn fixture_graph() -> CanvasGraph {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../tests/fixtures/project");
        let project = load_project_from_dir(&root);
        import_excalidraw_file(&root.join("reference.excalidraw"), Some(&project), &[], &[])
            .unwrap()
            .graph
    }

    #[test]
    fn rejects_existing_exec_output_and_data_input() {
        let graph = fixture_graph();
        // Existing wire: pin-start-exec-out -> pin-increment-exec-in.
        let check = validate_connection_pins(&graph, "pin-start-exec-out", "pin-print-exec-in");
        assert!(!check.ok);
        assert_eq!(check.reason, Some("exec output is already connected"));
        let check = validate_connection_pins(&graph, "pin-source-value", "pin-increment-x");
        assert!(!check.ok);
    }
}
