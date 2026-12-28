//! Diagnostic element resolution mirrored from `src/lib/canvas/diagnostics.ts`.

use crate::canvas::{CanvasBlame, CanvasDiagnostic, CanvasGraph, StructuredDiagnostic};
use crate::model::Severity;
use serde_json::Value;
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiagnosticTarget {
    Node(String),
    Wire(String),
}

/// One-line structured diagnostic label: `category · code` when a category is
/// present, otherwise the diagnostic code.
pub fn format_diagnostic_code(diagnostic: &CanvasDiagnostic) -> String {
    let code = diagnostic.code.trim();
    match diagnostic
        .category()
        .map(str::trim)
        .filter(|category| !category.is_empty())
    {
        Some(category) if !code.is_empty() => format!("{category} · {code}"),
        Some(category) => category.to_string(),
        None => diagnostic.code.clone(),
    }
}

/// Compact blame label for a diagnostic (`side node/pin`).
pub fn format_diagnostic_blame(diagnostic: &CanvasDiagnostic) -> Option<String> {
    diagnostic.blame().and_then(crate::report::format_blame)
}

/// Compact details-object summary for a diagnostic (truncated).
pub fn format_diagnostic_details(diagnostic: &CanvasDiagnostic) -> Option<String> {
    diagnostic
        .details()
        .and_then(|details| crate::report::format_details_summary(details, 180))
}

/// Compact trace/stack summary for a diagnostic (newlines folded, truncated).
pub fn format_diagnostic_trace(diagnostic: &CanvasDiagnostic) -> Option<String> {
    diagnostic
        .trace()
        .map(str::trim)
        .filter(|trace| !trace.is_empty())
        .map(|trace| crate::report::truncate_summary(&trace.replace('\n', " ⏎ "), 240))
}

/// Inline detail suffix combining blame and details (no trace), suitable for a
/// compact diagnostics row.
pub fn format_diagnostic_inline_detail(diagnostic: &CanvasDiagnostic) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(blame) = format_diagnostic_blame(diagnostic) {
        parts.push(format!("blame: {blame}"));
    }
    if let Some(details) = format_diagnostic_details(diagnostic) {
        parts.push(format!("details: {details}"));
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" · "))
    }
}

/// Detail lines (blame, details, trace/stack) for a diagnostic inspector row.
pub fn format_diagnostic_detail_lines(diagnostic: &CanvasDiagnostic) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(blame) = format_diagnostic_blame(diagnostic) {
        lines.push(format!("blame: {blame}"));
    }
    if let Some(details) = diagnostic
        .details()
        .and_then(|details| crate::report::format_details_summary(details, 400))
    {
        lines.push(format!("details: {details}"));
    }
    if let Some(trace) = format_diagnostic_trace(diagnostic) {
        lines.push(format!("trace: {trace}"));
    }
    lines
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

fn resolve_node_id(graph: &CanvasGraph, raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if graph.nodes.iter().any(|node| node.id == trimmed) {
        return Some(trimmed.to_string());
    }
    let mut matches: Vec<&str> = Vec::new();
    for node in &graph.nodes {
        let title_match = node.title == trimmed;
        let name_match = node
            .definition
            .as_ref()
            .is_some_and(|definition| definition.name == trimmed);
        if (title_match || name_match) && !matches.contains(&node.id.as_str()) {
            matches.push(node.id.as_str());
        }
    }
    if matches.len() == 1 {
        return Some(matches[0].to_string());
    }
    None
}

fn resolve_node_candidate(graph: &CanvasGraph, raw: &str) -> Option<String> {
    if let Some(id) = resolve_node_id(graph, raw) {
        return Some(id);
    }
    resolve_graph_element_id(graph, raw)
}

fn resolve_pin_id(node: &crate::canvas::CanvasNode, raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(pin) = node.pins.iter().find(|pin| pin.id == trimmed) {
        return Some(pin.id.clone());
    }
    let mut matches: Vec<&str> = Vec::new();
    for pin in &node.pins {
        if pin.label.as_deref().map(str::trim) == Some(trimmed)
            && !matches.contains(&pin.id.as_str())
        {
            matches.push(pin.id.as_str());
        }
    }
    if matches.len() == 1 {
        return Some(matches[0].to_string());
    }
    None
}

/// Resolve a structured blame `{ side, node, pin? }` to a canvas target.
///
/// `blame.node` may be a canvas node id, node title, or catalog definition
/// name. When the node resolves, the target is that node (including when a pin
/// was resolved, matching how pin-level element ids are targeted). Returns
/// `None` when the blame refers to something that is not a canvas node (for
/// example an intrinsic operation such as `int.div`).
pub fn resolve_blame_target(graph: &CanvasGraph, blame: &CanvasBlame) -> Option<DiagnosticTarget> {
    let raw_node = blame.node.as_deref()?;
    let node_id = resolve_node_id(graph, raw_node)?;
    Some(DiagnosticTarget::Node(node_id))
}

/// Resolve a blame record to the canvas element id that should be highlighted:
/// the resolved pin id when possible, otherwise the resolved node id.
pub fn resolve_blame_element_id(graph: &CanvasGraph, blame: &CanvasBlame) -> Option<String> {
    let raw_node = blame.node.as_deref()?;
    let node_id = resolve_node_id(graph, raw_node)?;
    if let Some(pin_raw) = blame.pin.as_deref()
        && let Some(node) = graph.node(&node_id)
        && let Some(pin_id) = resolve_pin_id(node, pin_raw)
    {
        return Some(pin_id);
    }
    Some(node_id)
}

fn obj_string<'a>(obj: &'a serde_json::Map<String, Value>, keys: &[&str]) -> Option<&'a str> {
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

fn value_string<'a>(value: Option<&'a Value>, keys: &[&str]) -> Option<&'a str> {
    let obj = value?.as_object()?;
    obj_string(obj, keys)
}

fn structured_string<'a>(
    primary: &'a serde_json::Map<String, Value>,
    nested: Option<&'a serde_json::Map<String, Value>>,
    keys: &[&str],
) -> Option<&'a str> {
    obj_string(primary, keys).or_else(|| nested.and_then(|nested| obj_string(nested, keys)))
}

fn parse_blame(value: Option<&Value>) -> Option<CanvasBlame> {
    let obj = value?.as_object()?;
    let side = obj_string(obj, &["side", "blameSide"]).map(str::to_string);
    let node = obj_string(obj, &["node", "nodeId", "node_id", "nodeName", "node_name"])
        .map(str::to_string);
    let pin =
        obj_string(obj, &["pin", "pinId", "pin_id", "pinName", "pin_name"]).map(str::to_string);
    if side.is_none() && node.is_none() && pin.is_none() {
        return None;
    }
    Some(CanvasBlame { side, node, pin })
}

fn parse_structured_diagnostic(value: &Value) -> Option<StructuredDiagnostic> {
    let obj = value.as_object()?;
    let nested = obj.get("structured").and_then(Value::as_object);

    let category = structured_string(obj, nested, &["category"]).map(str::to_string);
    let error_type = structured_string(obj, nested, &["errorType", "error_type", "type", "kind"])
        .map(str::to_string);
    let blame = parse_blame(obj.get("blame"))
        .or_else(|| nested.and_then(|nested| parse_blame(nested.get("blame"))));
    let details = obj
        .get("details")
        .filter(|details| !details.is_null())
        .or_else(|| {
            nested.and_then(|nested| nested.get("details").filter(|details| !details.is_null()))
        })
        .cloned();
    let trace = structured_string(obj, nested, &["trace", "traceback"]).map(str::to_string);
    let stack = structured_string(obj, nested, &["stack", "stackTrace"]).map(str::to_string);

    let structured = StructuredDiagnostic {
        category,
        error_type,
        blame,
        details,
        trace,
        stack,
    };
    if structured.category.is_none()
        && structured.error_type.is_none()
        && structured.blame.is_none()
        && structured.details.is_none()
        && structured.trace.is_none()
        && structured.stack.is_none()
    {
        None
    } else {
        Some(structured)
    }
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
        && let Some(resolved) = resolve_node_candidate(graph, name)
    {
        return Some(resolved);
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
                structured: None,
            });
        }
        return None;
    };
    let message = value_string(
        Some(value),
        &["message", "msg", "description", "error", "detail"],
    )?
    .to_string();
    let nested = obj.get("structured").and_then(Value::as_object);
    let code = structured_string(
        obj,
        nested,
        &["code", "errorType", "error_type", "type", "kind"],
    )
    .unwrap_or(default_code)
    .to_string();
    let severity = parse_report_severity(
        obj.get("severity").or_else(|| obj.get("level")),
        default_severity,
    );
    let structured = parse_structured_diagnostic(value);
    let blame_element = structured
        .as_ref()
        .and_then(|structured| structured.blame.as_ref())
        .and_then(|blame| resolve_blame_element_id(graph, blame));
    let element_id = blame_element.or_else(|| report_element_id(graph, obj));
    Some(CanvasDiagnostic {
        code,
        message,
        severity,
        element_id,
        structured,
    })
}

fn diagnostic_key(diagnostic: &CanvasDiagnostic) -> String {
    serde_json::to_string(diagnostic).unwrap_or_else(|_| {
        format!(
            "{}\u{1f}{}\u{1f}{:?}\u{1f}{:?}",
            diagnostic.code, diagnostic.message, diagnostic.element_id, diagnostic.severity
        )
    })
}

fn push_unique(
    diagnostics: &mut Vec<CanvasDiagnostic>,
    seen: &mut HashSet<String>,
    diagnostic: CanvasDiagnostic,
) {
    let key = diagnostic_key(&diagnostic);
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
    seen: &mut HashSet<String>,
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
/// Element/node ids are resolved to canvas ids when possible; structured blame
/// `{ side, node, pin? }` resolves node names/ids and pin labels to the exact
/// node/pin element; anything else becomes a graph-level diagnostic.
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
            let structured = parse_structured_diagnostic(node);
            let code = value_string(Some(node), &["errorType", "error_type", "code", "phase"])
                .or_else(|| structured.as_ref().and_then(|s| s.error_type.as_deref()))
                .unwrap_or("check-failed")
                .to_string();
            let blame_element = structured
                .as_ref()
                .and_then(|structured| structured.blame.as_ref())
                .and_then(|blame| resolve_blame_element_id(graph, blame));
            let element_id = blame_element.or_else(|| report_element_id(graph, node_obj));
            push_unique(
                &mut diagnostics,
                &mut seen,
                CanvasDiagnostic {
                    code,
                    message,
                    severity: Severity::Error,
                    element_id,
                    structured,
                },
            );
        }
    }

    if let Some(error) = obj.get("error").filter(|value| !value.is_null())
        && let Some(diagnostic) =
            parse_diagnostic_object(error, graph, "check-error", Severity::Error)
    {
        let phase = error
            .get("phase")
            .and_then(Value::as_str)
            .filter(|phase| !phase.trim().is_empty());
        let mut diagnostic = diagnostic;
        if diagnostic.code == "check-error"
            && let Some(phase) = phase
        {
            diagnostic.code = format!("check-{phase}");
        }
        push_unique(&mut diagnostics, &mut seen, diagnostic);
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
    fn formats_structured_diagnostic_code_blame_details_and_trace() {
        let diagnostic = CanvasDiagnostic {
            code: "generic-constraint".into(),
            message: "type parameter T does not satisfy int".into(),
            severity: Severity::Error,
            element_id: Some("pin-a-out".into()),
            structured: Some(StructuredDiagnostic {
                category: Some("compile".into()),
                error_type: Some("TypeError".into()),
                blame: Some(CanvasBlame {
                    side: Some("target".into()),
                    node: Some("alpha".into()),
                    pin: Some("out".into()),
                }),
                details: Some(json!({ "typeParam": "T", "expected": "int" })),
                trace: Some("at generic-constraint\nsecond line".into()),
                stack: None,
            }),
        };
        assert_eq!(
            format_diagnostic_code(&diagnostic),
            "compile · generic-constraint"
        );
        assert_eq!(
            format_diagnostic_blame(&diagnostic).as_deref(),
            Some("target alpha/out")
        );
        assert_eq!(
            format_diagnostic_details(&diagnostic).as_deref(),
            Some("{\"typeParam\":\"T\",\"expected\":\"int\"}")
        );
        let inline = format_diagnostic_inline_detail(&diagnostic).expect("inline detail");
        assert!(inline.contains("blame: target alpha/out"));
        assert!(inline.contains("details: {\"typeParam\":\"T\""));
        let lines = format_diagnostic_detail_lines(&diagnostic);
        assert_eq!(lines.len(), 3);
        assert!(lines[0].starts_with("blame: target alpha/out"));
        assert!(lines[1].starts_with("details: "));
        assert!(lines[2].starts_with("trace: at generic-constraint"));

        // Unstructured diagnostics keep legacy code-only formatting.
        let legacy = CanvasDiagnostic {
            code: "unused-pin".into(),
            message: "pin not wired".into(),
            severity: Severity::Warning,
            element_id: None,
            structured: None,
        };
        assert_eq!(format_diagnostic_code(&legacy), "unused-pin");
        assert!(format_diagnostic_inline_detail(&legacy).is_none());
        assert!(format_diagnostic_detail_lines(&legacy).is_empty());

        // Huge details are truncated.
        let big = CanvasDiagnostic {
            code: "big".into(),
            message: "big details".into(),
            severity: Severity::Error,
            element_id: None,
            structured: Some(StructuredDiagnostic {
                category: Some("runtime".into()),
                details: Some(json!({ "blob": "x".repeat(2000) })),
                ..Default::default()
            }),
        };
        let details = format_diagnostic_details(&big).expect("details");
        assert!(details.chars().count() <= 180);
        assert!(details.ends_with('…'));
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

    #[test]
    fn parses_structured_diagnostics_and_resolves_pin_blame() {
        let graph = test_graph();
        let report = json!({
            "ok": false,
            "diagnostics": [
                {
                    "severity": "error",
                    "category": "compile",
                    "code": "generic-constraint",
                    "message": "type parameter T does not satisfy int",
                    "nodeName": "alpha",
                    "blame": { "side": "target", "node": "alpha", "pin": "out" },
                    "details": { "typeParam": "T", "expected": "int" },
                    "stack": "at generic-constraint"
                },
                {
                    "severity": "error",
                    "category": "boundary",
                    "code": "type.mismatch",
                    "message": "primitive contract mismatch",
                    "blame": { "side": "operation", "node": "int.div" }
                }
            ],
            "error": {
                "phase": "compile",
                "message": "bad graph",
                "category": "compile",
                "code": "generic-unresolved",
                "blame": { "side": "target", "node": "node-a", "pin": "out" },
                "details": { "symbol": "T" }
            }
        });
        let diagnostics = parse_check_report_diagnostics(&report, &graph);
        let constraint = diagnostics
            .iter()
            .find(|d| d.code == "generic-constraint")
            .expect("generic-constraint diagnostic");
        assert_eq!(constraint.element_id.as_deref(), Some("pin-a-out"));
        assert_eq!(constraint.category(), Some("compile"));
        assert_eq!(
            constraint.details().and_then(|d| d.get("typeParam")),
            Some(&json!("T"))
        );
        assert_eq!(constraint.trace(), Some("at generic-constraint"));
        let blame = constraint.blame().expect("blame");
        assert_eq!(blame.side.as_deref(), Some("target"));
        assert_eq!(blame.pin.as_deref(), Some("out"));
        assert_eq!(
            resolve_blame_target(&graph, blame),
            Some(DiagnosticTarget::Node("node-a".into()))
        );

        let contract = diagnostics
            .iter()
            .find(|d| d.code == "type.mismatch")
            .expect("primitive contract mismatch");
        assert_eq!(contract.element_id, None);
        assert_eq!(contract.category(), Some("boundary"));

        let unresolved = diagnostics
            .iter()
            .find(|d| d.code == "generic-unresolved")
            .expect("structured top-level error code kept");
        assert_eq!(unresolved.element_id.as_deref(), Some("pin-a-out"));
        assert_eq!(unresolved.category(), Some("compile"));
    }

    #[test]
    fn parses_new_compiler_diagnostic_codes_as_generic_diagnostics() {
        let graph = test_graph();
        let codes = [
            "catalog-version",
            "generic-conflict",
            "generic-constraint",
            "generic-unresolved",
            "ownership-fanout",
            "ownership-fork-capture",
            "ownership-join",
            "ownership-variable",
            "ownership-loop-carry",
            "ownership-return",
            "primitive-contract-mismatch",
        ];
        let diagnostics_json: Vec<Value> = codes
            .iter()
            .enumerate()
            .map(|(index, code)| {
                json!({
                    "severity": "error",
                    "category": "compile",
                    "code": code,
                    "message": format!("failure {code}"),
                    "nodeName": "alpha",
                    "blame": {
                        "side": "target",
                        "node": "alpha",
                        "pin": if index % 2 == 0 { json!("out") } else { Value::Null }
                    }
                })
            })
            .collect();
        let report = json!({ "ok": false, "diagnostics": diagnostics_json });
        let diagnostics = parse_check_report_diagnostics(&report, &graph);
        assert_eq!(diagnostics.len(), codes.len());
        for (index, code) in codes.iter().enumerate() {
            let diagnostic = diagnostics
                .iter()
                .find(|d| d.code == *code)
                .unwrap_or_else(|| panic!("missing diagnostic {code}"));
            assert_eq!(diagnostic.message, format!("failure {code}"));
            assert_eq!(diagnostic.category(), Some("compile"));
            let expected_id = if index % 2 == 0 {
                "pin-a-out"
            } else {
                "node-a"
            };
            assert_eq!(diagnostic.element_id.as_deref(), Some(expected_id));
        }
    }

    #[test]
    fn dedupe_key_includes_structured_fields() {
        let graph = test_graph();
        let report = json!({
            "ok": false,
            "diagnostics": [
                {
                    "code": "same",
                    "message": "same",
                    "elementId": "node-a",
                    "category": "compile"
                },
                {
                    "code": "same",
                    "message": "same",
                    "elementId": "node-a",
                    "category": "boundary"
                }
            ]
        });
        let diagnostics = parse_check_report_diagnostics(&report, &graph);
        assert_eq!(diagnostics.len(), 2);
    }
}
