//! Graph signal sidecar parsing and serialization mirrored from
//! `src/lib/graphSignals.ts`.

use crate::model::{GraphSignalDef, SignalOutputDef};
use crate::model::{IssueSeverity, NodeIssue};
use serde_json::{Value, json};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct GraphSignalsParseResult {
    pub signals: Vec<GraphSignalDef>,
    pub issues: Vec<NodeIssue>,
    pub loaded: bool,
}

fn push_issue(issues: &mut Vec<NodeIssue>, code: &str, message: String) {
    issues.push(NodeIssue {
        code: code.into(),
        severity: IssueSeverity::Error,
        message: format!("flow.signals: {message}"),
    });
}

pub fn is_valid_signal_output_type(type_name: &str) -> bool {
    let text = type_name.trim();
    if text.is_empty() {
        return false;
    }
    if matches!(
        text,
        "bool" | "int" | "float" | "string" | "bytes" | "Value" | "queue" | "callable" | "job"
    ) {
        return true;
    }
    if let Some(inner) = text.strip_prefix("list<").and_then(|t| t.strip_suffix('>')) {
        return is_valid_signal_output_type(inner);
    }
    if let Some(inner) = text.strip_prefix("map<").and_then(|t| t.strip_suffix('>'))
        && let Some((key, value)) = inner.split_once(',')
    {
        return key.trim() == "string" && is_valid_signal_output_type(value);
    }
    false
}

pub fn parse_graph_signals_detailed(raw: Option<&str>) -> GraphSignalsParseResult {
    let Some(raw) = raw else {
        return GraphSignalsParseResult::default();
    };
    let mut issues = Vec::new();
    let parsed: Value = match serde_json::from_str(raw) {
        Ok(value) => value,
        Err(error) => {
            push_issue(
                &mut issues,
                "signals-invalid",
                format!("invalid signal declarations JSON: {error}"),
            );
            return GraphSignalsParseResult {
                signals: Vec::new(),
                issues,
                loaded: true,
            };
        }
    };
    let Some(root) = parsed.as_object() else {
        push_issue(
            &mut issues,
            "signals-invalid",
            "root must be a JSON object".into(),
        );
        return GraphSignalsParseResult {
            signals: Vec::new(),
            issues,
            loaded: true,
        };
    };
    if root.get("version").and_then(Value::as_i64).unwrap_or(1) != 1 {
        push_issue(
            &mut issues,
            "signals-version",
            format!(
                "unsupported signals version {}",
                root.get("version").cloned().unwrap_or(Value::Null)
            ),
        );
    }
    let empty_signals = Value::Array(Vec::new());
    let raw_signals = match root.get("signals") {
        None => &empty_signals,
        Some(value) if value.is_array() => value,
        Some(_) => {
            push_issue(
                &mut issues,
                "signals-invalid",
                "'signals' must be an array".into(),
            );
            return GraphSignalsParseResult {
                signals: Vec::new(),
                issues,
                loaded: true,
            };
        }
    };
    let mut signals = Vec::new();
    let mut seen_ids = std::collections::HashSet::new();
    let mut seen_names = std::collections::HashSet::new();
    for (index, item) in raw_signals.as_array().unwrap().iter().enumerate() {
        let Some(obj) = item.as_object() else {
            push_issue(
                &mut issues,
                "signals-invalid",
                format!("signals[{index}] must be an object"),
            );
            continue;
        };
        let id = obj
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        let name = obj
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        if id.is_empty() {
            push_issue(
                &mut issues,
                "signals-invalid",
                format!("signals[{index}].id must be a non-empty string"),
            );
            continue;
        }
        if name.is_empty() {
            push_issue(
                &mut issues,
                "signals-invalid",
                format!("signal '{id}' needs a non-empty name"),
            );
            continue;
        }
        if seen_ids.contains(id) || seen_names.contains(name) {
            push_issue(
                &mut issues,
                "signals-duplicate",
                format!("duplicate signal id '{id}' or name '{name}'"),
            );
            continue;
        }
        let mut passthrough = false;
        if let Some(raw_passthrough) = obj.get("passthrough") {
            if let Some(value) = raw_passthrough.as_bool() {
                passthrough = value;
            } else {
                push_issue(
                    &mut issues,
                    "signals-passthrough",
                    format!("signal '{name}' passthrough must be a boolean"),
                );
            }
        }
        let outputs: Vec<SignalOutputDef> = match obj.get("outputs") {
            None | Some(Value::Null) => vec![SignalOutputDef {
                name: "payload".into(),
                data_type: "Value".into(),
            }],
            Some(Value::Array(items)) => {
                let mut outputs = Vec::new();
                let mut seen_outputs = std::collections::HashSet::new();
                for (output_index, raw_output) in items.iter().enumerate() {
                    let Some(output_obj) = raw_output.as_object() else {
                        push_issue(
                            &mut issues,
                            "signals-invalid",
                            format!("signal '{name}' outputs[{output_index}] must be an object"),
                        );
                        continue;
                    };
                    let output_name = output_obj
                        .get("name")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .unwrap_or("");
                    let output_type = output_obj
                        .get("type")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .unwrap_or("");
                    if output_name.is_empty() {
                        push_issue(
                            &mut issues,
                            "signals-output",
                            format!(
                                "signal '{name}' outputs[{output_index}] needs a non-empty name"
                            ),
                        );
                        continue;
                    }
                    if output_type.is_empty() {
                        push_issue(
                            &mut issues,
                            "signals-output",
                            format!("signal '{name}' output '{output_name}' needs a type"),
                        );
                        continue;
                    }
                    if !is_valid_signal_output_type(output_type) {
                        push_issue(
                            &mut issues,
                            "signals-output",
                            format!(
                                "signal '{name}' output '{output_name}' has unsupported type '{output_type}'"
                            ),
                        );
                        continue;
                    }
                    if !seen_outputs.insert(output_name.to_string()) {
                        push_issue(
                            &mut issues,
                            "signals-output",
                            format!("signal '{name}' duplicates output name '{output_name}'"),
                        );
                        continue;
                    }
                    outputs.push(SignalOutputDef {
                        name: output_name.into(),
                        data_type: output_type.into(),
                    });
                }
                outputs
            }
            Some(_) => {
                push_issue(
                    &mut issues,
                    "signals-invalid",
                    format!("signal '{name}' outputs must be an array"),
                );
                continue;
            }
        };
        seen_ids.insert(id.to_string());
        seen_names.insert(name.to_string());
        signals.push(GraphSignalDef {
            id: id.into(),
            name: name.into(),
            outputs,
            passthrough,
        });
    }
    GraphSignalsParseResult {
        signals,
        issues,
        loaded: true,
    }
}

pub fn parse_graph_signals(raw: Option<&str>) -> Vec<GraphSignalDef> {
    parse_graph_signals_detailed(raw).signals
}

pub fn serialize_graph_signals(signals: &[GraphSignalDef]) -> String {
    let value = json!({
        "version": 1,
        "signals": signals.iter().map(|signal| json!({
            "id": signal.id,
            "name": signal.name,
            "passthrough": signal.passthrough,
            "outputs": signal.outputs.iter().map(|output| json!({
                "name": output.name,
                "type": output.data_type,
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    });
    format!(
        "{}\n",
        serde_json::to_string_pretty(&value).unwrap_or_default()
    )
}

pub fn find_signal_by_id<'a>(
    signals: &'a [GraphSignalDef],
    id: Option<&str>,
) -> Option<&'a GraphSignalDef> {
    let id = id.filter(|id| !id.is_empty())?;
    signals.iter().find(|signal| signal.id == id)
}

pub fn find_signal_by_name<'a>(
    signals: &'a [GraphSignalDef],
    name: Option<&str>,
) -> Option<&'a GraphSignalDef> {
    let name = name.filter(|name| !name.is_empty())?;
    signals.iter().find(|signal| signal.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_serializes_signals_fixture_shape() {
        let raw = r#"{
          "version": 1,
          "signals": [
            {"id": "sig-ping", "name": "ping", "outputs": [{"name": "x", "type": "int"}]}
          ]
        }"#;
        let parsed = parse_graph_signals_detailed(Some(raw));
        assert!(parsed.issues.is_empty(), "{:?}", parsed.issues);
        assert!(parsed.loaded);
        assert_eq!(parsed.signals.len(), 1);
        assert_eq!(parsed.signals[0].id, "sig-ping");
        assert_eq!(parsed.signals[0].outputs[0].name, "x");
        assert_eq!(parsed.signals[0].outputs[0].data_type, "int");
        let serialized = serialize_graph_signals(&parsed.signals);
        let reparsed = parse_graph_signals_detailed(Some(&serialized));
        assert_eq!(reparsed.signals, parsed.signals);
    }

    #[test]
    fn reports_duplicates_and_bad_output_type() {
        let raw = r#"{
          "version": 2,
          "signals": [
            {"id": "a", "name": "same", "outputs": [{"name": "x", "type": "bogus"}]},
            {"id": "a", "name": "same"}
          ]
        }"#;
        let parsed = parse_graph_signals_detailed(Some(raw));
        assert_eq!(parsed.signals.len(), 1);
        assert!(parsed.signals[0].outputs.is_empty());
        let codes: Vec<&str> = parsed.issues.iter().map(|i| i.code.as_str()).collect();
        assert!(codes.contains(&"signals-version"));
        assert!(codes.contains(&"signals-output"));
        assert!(codes.contains(&"signals-duplicate"));
    }

    #[test]
    fn accepts_value_output_types() {
        assert!(is_valid_signal_output_type("Value"));
        assert!(is_valid_signal_output_type("list<Value>"));
        assert!(is_valid_signal_output_type("map<string, Value>"));
        assert!(!is_valid_signal_output_type("any"));
    }

    #[test]
    fn missing_sidecar_is_unloaded() {
        let parsed = parse_graph_signals_detailed(None);
        assert!(!parsed.loaded);
        assert!(parsed.signals.is_empty());
    }
}
