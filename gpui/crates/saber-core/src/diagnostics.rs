//! Diagnostic element resolution mirrored from `src/lib/canvas/diagnostics.ts`.

use crate::canvas::{CanvasDiagnostic, CanvasGraph};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiagnosticTarget {
    Node(String),
    Wire(String),
}

pub fn resolve_diagnostic_target(
    graph: &CanvasGraph,
    diagnostic: &CanvasDiagnostic,
) -> Option<DiagnosticTarget> {
    let element_id = diagnostic.element_id.as_deref()?;
    for node in &graph.nodes {
        if node.id == element_id || node.pins.iter().any(|pin| pin.id == element_id) {
            return Some(DiagnosticTarget::Node(node.id.clone()));
        }
    }
    if graph.wires.iter().any(|wire| wire.id == element_id) {
        return Some(DiagnosticTarget::Wire(element_id.to_string()));
    }
    None
}
