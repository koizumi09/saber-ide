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

use crate::model::Severity;
use serde_json::Value;
use std::collections::HashSet;

fn resolve_graph_element_id(graph: &CanvasGraph, raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if graph
        .nodes
        .iter()
        .any(|node| node.id == trimmed || node.pins.iter().any(|pin| pin.id == trimmed))
        || graph.wires.iter().any(|wire| wire.id == trimmed)
    {
        return Some(trimmed.to_string());
    }
    None
}

fn resolve_node_candidate(graph: &CanvasGraph, raw: &str) -> Option<String> {
    if let Some(id) = resolve_graph_element_id(graph, raw) {
        return Some(id);
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let matches: Vec<&str> = graph
        .nodes
        .iter()
        .filter(|node| node.title == trimmed)
        .map(|node| node.id.as_str())
        .collect();
    if matches.len() == 1 {
        return Some(matches[0].to_string());
    }
    None
}

fn value_string<'a>(value: Option<&'a Value>, keys: &[&str]) -> Option<&'a str> {
    let obj = value?.as_object()?;
    for key in keys {
        if let Some(text) = obj.get(*key).and_then(Value::as_str) {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
    }
    None
}

fn parse_report_severity(value: Option<&Value>, default: Severity) -> Severity {
    let Some(text) = value.and_then(Value::as_str) else {
        return default;
    };
    match text.trim().to_ascii_lowercase().as_str() {
        "warning" | "warn" | "info" | "info-warning" => Severity::Warning,
        "error" | "err" | "fatal" | "failed" | "failure" => Severity::Error,
        _ => default,
    }
}

fn report_element_id(graph: &CanvasGraph, obj: &serde_json::Map<String, Value>) -> Option<String> {
    for key in [
        "elementId",
        "element_id",
        "nodeId",
        "node_id",
        "wireId",
        "edgeId",
    ] {
        if let Some(id) = obj.get(key).and_then(Value::as_str) {
            if let Some(resolved) = resolve_graph_element_id(graph, id) {
                return Some(resolved);
            }
            if let Some(resolved) = resolve_node_candidate(graph, id) {
                return Some(resolved);
            }
        }
    }
    if let Some(name) = obj
        .get("nodeName")
        .or_else(|| obj.get("node_name"))
        .and_then(Value::as_str)
    {
        if let Some(resolved) = resolve_node_candidate(graph, name) {
            return Some(resolved);
        }
    }
    None
}

fn parse_diagnostic_object(
    value: &Value,
    graph: &CanvasGraph,
    default_code: &str,
    default_severity: Severity,
) -> Option<CanvasDiagnostic> {
    let Some(obj) = value.as_object() else {
        if let Some(message) = value
            .as_str()
            .map(str::trim)
            .filter(|text| !text.is_empty())
        {
            return Some(CanvasDiagnostic {
                code: default_code.to_string(),
                message: message.to_string(),
                severity: default_severity,
                element_id: None,
            });
        }
        return None;
    };
    let message = value_string(
        Some(value),
        &["message", "msg", "description", "error", "detail"],
    )?
    .to_string();
    let code = value_string(
        Some(value),
        &["code", "errorType", "error_type", "type", "kind"],
    )
    .unwrap_or(default_code)
    .to_string();
    let severity = parse_report_severity(
        obj.get("severity").or_else(|| obj.get("level")),
        default_severity,
    );
    let element_id = report_element_id(graph, obj);
    Some(CanvasDiagnostic {
        code,
        message,
        severity,
        element_id,
    })
}

fn push_unique(
    diagnostics: &mut Vec<CanvasDiagnostic>,
    seen: &mut HashSet<(String, String, Option<String>, Severity)>,
    diagnostic: CanvasDiagnostic,
) {
    let key = (
        diagnostic.code.clone(),
        diagnostic.message.clone(),
        diagnostic.element_id.clone(),
        diagnostic.severity,
    );
    if seen.insert(key) {
        diagnostics.push(diagnostic);
    }
}

fn parse_diagnostic_list(
    raw: Option<&Value>,
    graph: &CanvasGraph,
    default_code: &str,
    default_severity: Severity,
    diagnostics: &mut Vec<CanvasDiagnostic>,
    seen: &mut HashSet<(String, String, Option<String>, Severity)>,
) {
    let Some(raw) = raw else {
        return;
    };
    match raw {
        Value::Array(items) => {
            for item in items {
                if let Some(diagnostic) =
                    parse_diagnostic_object(item, graph, default_code, default_severity)
                {
                    push_unique(diagnostics, seen, diagnostic);
                }
            }
        }
        Value::String(_) | Value::Object(_) => {
            if let Some(diagnostic) =
                parse_diagnostic_object(raw, graph, default_code, default_severity)
            {
                push_unique(diagnostics, seen, diagnostic);
            }
        }
        _ => {}
    }
}

fn node_status_is_ok(status: &str) -> bool {
    matches!(
        status.trim().to_ascii_lowercase().as_str(),
        "ok" | "compiled" | "passed" | "success" | "cached" | "up-to-date" | "up_to_date"
    )
}

/// Interpret a `saber check --json` report and merge its diagnostics into
/// canvas diagnostics. Handles structured diagnostics, explicit error/warning
/// lists, failed preflight node reports, and top-level load/compile errors.
/// Element/node ids are resolved to canvas ids when possible; anything else
/// becomes a graph-level diagnostic.
pub fn parse_check_report_diagnostics(
    report: &Value,
    graph: &CanvasGraph,
) -> Vec<CanvasDiagnostic> {
    let mut diagnostics = Vec::new();
    let mut seen = HashSet::new();
    let Some(obj) = report.as_object() else {
        if let Some(diagnostic) =
            parse_diagnostic_object(report, graph, "check-error", Severity::Error)
        {
            push_unique(&mut diagnostics, &mut seen, diagnostic);
        }
        return diagnostics;
    };

    parse_diagnostic_list(
        obj.get("diagnostics"),
        graph,
        "check",
        Severity::Error,
        &mut diagnostics,
        &mut seen,
    );
    parse_diagnostic_list(
        obj.get("errors"),
        graph,
        "check-error",
        Severity::Error,
        &mut diagnostics,
        &mut seen,
    );
    parse_diagnostic_list(
        obj.get("warnings"),
        graph,
        "check-warning",
        Severity::Warning,
        &mut diagnostics,
        &mut seen,
    );

    if let Some(Value::Array(nodes)) = obj.get("nodes") {
        for node in nodes {
            let Some(node_obj) = node.as_object() else {
                continue;
            };
            let status = node_obj
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("failed");
            if node_status_is_ok(status) {
                continue;
            }
            let node_label = node_obj
                .get("nodeName")
                .or_else(|| node_obj.get("node_name"))
                .and_then(Value::as_str)
                .unwrap_or("node");
            let message = value_string(Some(node), &["message", "error", "detail", "reason"])
                .map(str::to_string)
                .unwrap_or_else(|| format!("Node '{node_label}' failed preflight ({status})"));
            let code = value_string(Some(node), &["errorType", "error_type", "code", "phase"])
                .unwrap_or("check-failed")
                .to_string();
            let element_id = report_element_id(graph, node_obj);
            push_unique(
                &mut diagnostics,
                &mut seen,
                CanvasDiagnostic {
                    code,
                    message,
                    severity: Severity::Error,
                    element_id,
                },
            );
        }
    }

    if let Some(error) = obj.get("error").filter(|value| !value.is_null()) {
        if let Some(diagnostic) =
            parse_diagnostic_object(error, graph, "check-error", Severity::Error)
        {
            let phase = error
                .get("phase")
                .and_then(Value::as_str)
                .filter(|phase| !phase.trim().is_empty());
            let mut diagnostic = diagnostic;
            if diagnostic.code == "check-error" {
                if let Some(phase) = phase {
                    diagnostic.code = format!("check-{phase}");
                }
            }
            push_unique(&mut diagnostics, &mut seen, diagnostic);
        }
    }

    diagnostics
}

#[cfg(test)]
mod check_report_tests {
    use super::*;
    use crate::canvas::{CanvasNode, CanvasNodeKind, CanvasPin, PinKind, PinSide};
    use serde_json::json;

    fn test_graph() -> CanvasGraph {
        let mut graph = CanvasGraph::default();
        graph.nodes.push(CanvasNode {
            id: "node-a".into(),
            title: "alpha".into(),
            kind: CanvasNodeKind::Script,
            definition: None,
            pins: vec![CanvasPin {
                id: "pin-a-out".into(),
                kind: PinKind::Data,
                side: PinSide::Output,
                label: Some("out".into()),
                data_type: Some("int".into()),
                is_error: false,
                ordinal: 0,
            }],
            x: 0.0,
            y: 0.0,
            width: 200.0,
            height: 100.0,
            literal_value: None,
            event_name: None,
            signal_id: None,
            event_mode: None,
            expose_reference: None,
            callable_frozen: None,
            variable_name: None,
        });
        graph
    }

    #[test]
    fn parses_diagnostics_nodes_warnings_and_error_fallback() {
        let graph = test_graph();
        let report = json!({
            "ok": false,
            "compiled": 0,
            "failed": 1,
            "nodes": [
                { "nodeId": "node-a", "nodeName": "alpha", "status": "ok" },
                {
                    "nodeId": "node-a",
                    "nodeName": "alpha",
                    "status": "failed",
                    "errorType": "syntax-error",
                    "message": "bad syntax"
                }
            ],
            "diagnostics": [
                {
                    "severity": "warning",
                    "code": "unused-pin",
                    "message": "pin not wired",
                    "elementId": "pin-a-out"
                },
                {
                    "severity": "error",
                    "code": "missing-wire",
                    "message": "wire missing",
                    "elementId": "node-a"
                },
                {
                    "severity": "warning",
                    "code": "unused-pin",
                    "message": "pin not wired",
                    "elementId": "pin-a-out"
                },
                {
                    "severity": "error",
                    "code": "orphan",
                    "message": "element gone",
                    "elementId": "missing-id"
                }
            ],
            "error": {
                "phase": "compile",
                "message": "bad syntax",
                "nodeId": "node-a",
                "nodeName": "alpha",
                "type": "syntax-error"
            }
        });
        let diagnostics = parse_check_report_diagnostics(&report, &graph);
        assert!(diagnostics.iter().any(|d| {
            d.code == "unused-pin"
                && d.severity == Severity::Warning
                && d.element_id.as_deref() == Some("pin-a-out")
        }));
        assert!(
            diagnostics
                .iter()
                .any(|d| { d.code == "missing-wire" && d.element_id.as_deref() == Some("node-a") })
        );
        assert!(
            diagnostics
                .iter()
                .any(|d| { d.code == "orphan" && d.element_id.is_none() })
        );
        assert!(diagnostics.iter().any(|d| {
            d.code == "syntax-error"
                && d.message == "bad syntax"
                && d.element_id.as_deref() == Some("node-a")
        }));
        // duplicate entries are collapsed
        assert_eq!(
            diagnostics
                .iter()
                .filter(|d| d.code == "unused-pin")
                .count(),
            1
        );
    }

    #[test]
    fn parses_legacy_errors_and_name_fallback_for_load_failures() {
        let graph = test_graph();
        let report = json!({
            "ok": false,
            "errors": [{ "message": "catalog broken", "severity": "error" }],
            "warnings": "deprecated field"
        });
        let diagnostics = parse_check_report_diagnostics(&report, &graph);
        assert!(diagnostics.iter().any(|d| d.code == "check-error"
            && d.message == "catalog broken"
            && d.element_id.is_none()));
        assert!(diagnostics.iter().any(|d| d.code == "check-warning"
            && d.severity == Severity::Warning
            && d.message == "deprecated field"));

        let report = json!({
            "ok": false,
            "nodes": [],
            "diagnostics": [],
            "error": { "phase": "load", "message": "broken graph", "nodeName": "alpha" }
        });
        let diagnostics = parse_check_report_diagnostics(&report, &graph);
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].code, "check-load");
        assert_eq!(diagnostics[0].element_id.as_deref(), Some("node-a"));
    }
}
