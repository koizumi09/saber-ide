//! `.tests` sidecar parsing mirrored from `src/lib/testsFile.ts`.

use crate::model::{
    CatalogIssue, ErrorExpectation, IssueSeverity, NodeDefinition, NodeIssue, NodeTestSuite,
    RaiseExpectation, Severity, TestCase,
};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

pub const TESTS_FILE: &str = ".tests";

const CASE_KEYS: &[&str] = &["name", "inputs", "outputs", "raises", "error"];

fn add_file_issue(
    issues: &mut Vec<CatalogIssue>,
    tests_path: &str,
    directory: &str,
    message: String,
) {
    issues.push(CatalogIssue {
        catalog_path: tests_path.into(),
        directory: directory.into(),
        message,
        severity: Severity::Error,
    });
}

fn add_suite_issue(issues: &mut Vec<NodeIssue>, code: &str, message: String) {
    issues.push(NodeIssue {
        code: code.into(),
        message,
        severity: IssueSeverity::Error,
    });
}

fn as_non_empty_string(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .filter(|text| !text.trim().is_empty())
        .map(str::to_string)
}

fn parse_value_map(
    raw: Option<&Value>,
    context: &str,
    issues: &mut Vec<NodeIssue>,
) -> Option<Map<String, Value>> {
    let Some(obj) = raw.and_then(Value::as_object) else {
        add_suite_issue(
            issues,
            "invalid-test-input",
            format!("{context} must be an object"),
        );
        return None;
    };
    Some(obj.clone())
}

fn parse_raise(
    raw: Option<&Value>,
    context: &str,
    issues: &mut Vec<NodeIssue>,
) -> Option<RaiseExpectation> {
    let Some(raw) = raw else {
        add_suite_issue(
            issues,
            "invalid-test-raise",
            format!("{context} must be a string or object"),
        );
        return None;
    };
    if let Some(text) = raw.as_str() {
        let Some(raise_type) = as_non_empty_string(Some(raw)) else {
            add_suite_issue(
                issues,
                "invalid-test-raise",
                format!("{context} must be a non-empty string"),
            );
            return None;
        };
        let _ = text;
        return Some(RaiseExpectation {
            raise_type: Some(raise_type),
            message_contains: None,
        });
    }
    let Some(obj) = raw.as_object() else {
        add_suite_issue(
            issues,
            "invalid-test-raise",
            format!("{context} must be a string or object"),
        );
        return None;
    };
    for key in obj.keys() {
        if key != "type" && key != "messageContains" {
            add_suite_issue(
                issues,
                "unknown-fields",
                format!("{context} has unknown field '{key}'"),
            );
        }
    }
    let mut raise_type = None;
    let mut message_contains = None;
    if let Some(value) = obj.get("type").filter(|value| !value.is_null()) {
        raise_type = as_non_empty_string(Some(value));
        if raise_type.is_none() {
            add_suite_issue(
                issues,
                "invalid-test-raise",
                format!("{context}.type must be a non-empty string"),
            );
        }
    }
    if let Some(value) = obj.get("messageContains").filter(|value| !value.is_null()) {
        message_contains = as_non_empty_string(Some(value));
        if message_contains.is_none() {
            add_suite_issue(
                issues,
                "invalid-test-raise",
                format!("{context}.messageContains must be a non-empty string"),
            );
        }
    }
    if raise_type.is_none() && message_contains.is_none() {
        add_suite_issue(
            issues,
            "invalid-test-raise",
            format!("{context} must specify 'type' and/or 'messageContains'"),
        );
        return None;
    }
    Some(RaiseExpectation {
        raise_type,
        message_contains,
    })
}

fn parse_error_expectation(
    raw: Option<&Value>,
    context: &str,
    issues: &mut Vec<NodeIssue>,
) -> Option<ErrorExpectation> {
    let Some(raw) = raw else {
        add_suite_issue(
            issues,
            "invalid-test-error",
            format!("{context} must be a string or object"),
        );
        return None;
    };
    if raw.is_string() {
        let Some(message_contains) = as_non_empty_string(Some(raw)) else {
            add_suite_issue(
                issues,
                "invalid-test-error",
                format!("{context} must be a non-empty string"),
            );
            return None;
        };
        return Some(ErrorExpectation {
            message_contains: Some(message_contains),
        });
    }
    let Some(obj) = raw.as_object() else {
        add_suite_issue(
            issues,
            "invalid-test-error",
            format!("{context} must be a string or object"),
        );
        return None;
    };
    for key in obj.keys() {
        if key != "messageContains" {
            add_suite_issue(
                issues,
                "unknown-fields",
                format!("{context} has unknown field '{key}'"),
            );
        }
    }
    match obj.get("messageContains") {
        None | Some(Value::Null) => Some(ErrorExpectation {
            message_contains: None,
        }),
        Some(value) => {
            let Some(message_contains) = as_non_empty_string(Some(value)) else {
                add_suite_issue(
                    issues,
                    "invalid-test-error",
                    format!("{context}.messageContains must be a non-empty string"),
                );
                return None;
            };
            Some(ErrorExpectation {
                message_contains: Some(message_contains),
            })
        }
    }
}

pub fn parse_test_case(
    raw: &Value,
    context: &str,
    index: usize,
    issues: &mut Vec<NodeIssue>,
) -> Option<TestCase> {
    let Some(obj) = raw.as_object() else {
        add_suite_issue(
            issues,
            "invalid-test-case",
            format!("{context} must be an object"),
        );
        return None;
    };
    for key in obj.keys() {
        if !CASE_KEYS.contains(&key.as_str()) {
            add_suite_issue(
                issues,
                "unknown-fields",
                format!("{context} has unknown field '{key}'"),
            );
        }
    }
    let mut name = format!("Case {}", index + 1);
    if let Some(value) = obj.get("name").filter(|value| !value.is_null()) {
        if let Some(parsed) = as_non_empty_string(Some(value)) {
            name = parsed;
        } else {
            add_suite_issue(
                issues,
                "invalid-test-name",
                format!("{context}.name must be a non-empty string"),
            );
        }
    }
    if !obj.contains_key("inputs") {
        add_suite_issue(
            issues,
            "missing-fields",
            format!("{context}.inputs is required"),
        );
        return None;
    }
    let inputs = parse_value_map(obj.get("inputs"), &format!("{context}.inputs"), issues)?;
    let kinds: Vec<&str> = ["outputs", "raises", "error"]
        .into_iter()
        .filter(|key| obj.contains_key(*key))
        .collect();
    if kinds.len() != 1 {
        add_suite_issue(
            issues,
            "invalid-test-expectation",
            format!("{context} must have exactly one of 'outputs', 'raises', or 'error'"),
        );
        return None;
    }
    let mut test_case = TestCase {
        name,
        inputs,
        outputs: None,
        raises: None,
        error: None,
    };
    if let Some(outputs_raw) = obj.get("outputs") {
        let outputs = parse_value_map(Some(outputs_raw), &format!("{context}.outputs"), issues)?;
        test_case.outputs = Some(outputs);
    } else if let Some(raises_raw) = obj.get("raises") {
        test_case.raises = Some(parse_raise(
            Some(raises_raw),
            &format!("{context}.raises"),
            issues,
        )?);
    } else {
        test_case.error = Some(parse_error_expectation(
            obj.get("error"),
            &format!("{context}.error"),
            issues,
        )?);
    }
    Some(test_case)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TestsDocumentParse {
    pub cases_by_node: HashMap<String, Vec<TestCase>>,
    pub issues: Vec<NodeIssue>,
}

pub fn parse_tests_document(raw_text: &str) -> TestsDocumentParse {
    let mut issues = Vec::new();
    let data: Value = match serde_json::from_str(raw_text) {
        Ok(data) => data,
        Err(error) => {
            add_suite_issue(
                &mut issues,
                "invalid-json",
                format!("invalid JSON: {error}"),
            );
            return TestsDocumentParse::default();
        }
    };
    let Some(top) = data.as_object() else {
        add_suite_issue(
            &mut issues,
            "invalid-tests",
            "tests must be a JSON object".into(),
        );
        return TestsDocumentParse::default();
    };
    for key in top.keys() {
        if key != "nodes" {
            add_suite_issue(
                &mut issues,
                "unknown-fields",
                format!("tests has unknown field '{key}'"),
            );
        }
    }
    let Some(raw_nodes) = top.get("nodes").and_then(Value::as_object) else {
        add_suite_issue(
            &mut issues,
            "invalid-tests",
            "tests.nodes must be an object".into(),
        );
        return TestsDocumentParse::default();
    };
    let mut cases_by_node = HashMap::new();
    for (node_name, raw_cases) in raw_nodes {
        if node_name.trim().is_empty() {
            add_suite_issue(
                &mut issues,
                "invalid-node-name",
                "node names in tests.nodes must be non-empty".into(),
            );
            continue;
        }
        let Some(raw_cases) = raw_cases.as_array() else {
            add_suite_issue(
                &mut issues,
                "invalid-tests",
                format!("nodes.{node_name} must be an array of test cases"),
            );
            continue;
        };
        let mut cases = Vec::new();
        let mut seen_names = HashSet::new();
        for (index, raw_case) in raw_cases.iter().enumerate() {
            let Some(parsed) = parse_test_case(
                raw_case,
                &format!("nodes.{node_name}[{index}]"),
                index,
                &mut issues,
            ) else {
                continue;
            };
            if !seen_names.insert(parsed.name.clone()) {
                add_suite_issue(
                    &mut issues,
                    "duplicate-test-name",
                    format!(
                        "nodes.{node_name} has duplicate case name '{}'",
                        parsed.name
                    ),
                );
                continue;
            }
            cases.push(parsed);
        }
        cases_by_node.insert(node_name.clone(), cases);
    }
    TestsDocumentParse {
        cases_by_node,
        issues,
    }
}

pub fn validate_test_case_pins(
    test_case: &TestCase,
    definition: &NodeDefinition,
    suite_issues: &mut Vec<NodeIssue>,
) {
    let input_names: Vec<&str> = definition
        .inputs
        .iter()
        .map(|pin| pin.name.as_str())
        .collect();
    let output_names: Vec<&str> = definition
        .outputs
        .iter()
        .map(|pin| pin.name.as_str())
        .collect();
    let context = format!("case '{}'", test_case.name);
    let mut unknown_inputs: Vec<&str> = test_case
        .inputs
        .keys()
        .map(String::as_str)
        .filter(|name| !input_names.contains(name))
        .collect();
    unknown_inputs.sort_unstable();
    if !unknown_inputs.is_empty() {
        add_suite_issue(
            suite_issues,
            "unknown-test-input",
            format!(
                "{context} has unknown input(s): {}",
                unknown_inputs.join(", ")
            ),
        );
    }
    let missing_inputs: Vec<&str> = input_names
        .iter()
        .copied()
        .filter(|name| !test_case.inputs.contains_key(*name))
        .collect();
    if !missing_inputs.is_empty() {
        add_suite_issue(
            suite_issues,
            "missing-test-input",
            format!(
                "{context} is missing input(s): {}",
                missing_inputs.join(", ")
            ),
        );
    }
    if let Some(outputs) = &test_case.outputs {
        let mut unknown_outputs: Vec<&str> = outputs
            .keys()
            .map(String::as_str)
            .filter(|name| !output_names.contains(name))
            .collect();
        unknown_outputs.sort_unstable();
        if !unknown_outputs.is_empty() {
            add_suite_issue(
                suite_issues,
                "unknown-test-output",
                format!(
                    "{context} has unknown output(s): {}",
                    unknown_outputs.join(", ")
                ),
            );
        }
        let missing_outputs: Vec<&str> = output_names
            .iter()
            .copied()
            .filter(|name| !outputs.contains_key(*name))
            .collect();
        if !missing_outputs.is_empty() {
            add_suite_issue(
                suite_issues,
                "missing-test-output",
                format!(
                    "{context} is missing output(s): {}",
                    missing_outputs.join(", ")
                ),
            );
        }
    }
    if test_case.error.is_some() && definition.error.is_none() {
        add_suite_issue(
            suite_issues,
            "test-error-without-error-pin",
            format!(
                "{context} expects an error-pin failure, but the node declares no error output"
            ),
        );
    }
}

pub fn sibling_catalog_path(tests_path: &str) -> String {
    match tests_path.rfind('/') {
        Some(index) => format!("{}/.saber", &tests_path[..index]),
        None => ".saber".into(),
    }
}

pub fn tests_path_for_catalog(catalog_path: &str) -> String {
    match catalog_path.rfind('/') {
        Some(index) => format!("{}/{}", &catalog_path[..index], TESTS_FILE),
        None => TESTS_FILE.into(),
    }
}

pub fn index_test_suites(
    tests_path: &str,
    directory: &str,
    raw_text: &str,
    catalog_nodes: &[NodeDefinition],
    file_issues: &mut Vec<CatalogIssue>,
) -> Vec<NodeTestSuite> {
    let parsed = parse_tests_document(raw_text);
    for issue in &parsed.issues {
        add_file_issue(
            file_issues,
            tests_path,
            directory,
            format!("{}: {}", issue.code, issue.message),
        );
    }
    let node_map: HashMap<&str, &NodeDefinition> = catalog_nodes
        .iter()
        .map(|node| (node.name.as_str(), node))
        .collect();
    let mut suites = Vec::new();
    for (node_name, cases) in &parsed.cases_by_node {
        let mut issues = Vec::new();
        if let Some(definition) = node_map.get(node_name.as_str()) {
            for test_case in cases {
                validate_test_case_pins(test_case, definition, &mut issues);
            }
        } else {
            let message = format!(
                "tests reference unknown node '{node_name}' (not defined in the sibling .saber catalog)"
            );
            add_file_issue(file_issues, tests_path, directory, message.clone());
            add_suite_issue(&mut issues, "unknown-test-node", message);
        }
        suites.push(NodeTestSuite {
            catalog_path: sibling_catalog_path(tests_path),
            tests_path: tests_path.into(),
            directory: directory.into(),
            node_name: node_name.clone(),
            cases: cases.clone(),
            issues,
        });
    }
    suites
}

fn clean_raise(raises: &RaiseExpectation) -> Value {
    let raise_type = raises.raise_type.as_deref().unwrap_or("").trim();
    let message = raises.message_contains.as_deref().unwrap_or("").trim();
    if raise_type.is_empty() && message.is_empty() {
        return json!("");
    }
    if message.is_empty() {
        return json!(raise_type);
    }
    let mut obj = Map::new();
    if !raise_type.is_empty() {
        obj.insert("type".into(), json!(raise_type));
    }
    if !message.is_empty() {
        obj.insert("messageContains".into(), json!(message));
    }
    Value::Object(obj)
}

fn clean_error(error: &ErrorExpectation) -> Value {
    let message = error.message_contains.as_deref().unwrap_or("").trim();
    if message.is_empty() {
        json!({})
    } else {
        json!({ "messageContains": message })
    }
}

pub fn clean_test_case(test_case: &TestCase) -> Value {
    let mut obj = Map::new();
    obj.insert("name".into(), json!(test_case.name));
    obj.insert("inputs".into(), Value::Object(test_case.inputs.clone()));
    if let Some(outputs) = &test_case.outputs {
        obj.insert("outputs".into(), Value::Object(outputs.clone()));
    } else if let Some(raises) = &test_case.raises {
        obj.insert("raises".into(), clean_raise(raises));
    } else if let Some(error) = &test_case.error {
        obj.insert("error".into(), clean_error(error));
    }
    Value::Object(obj)
}

fn parse_existing_document(existing_text: Option<&str>) -> Result<Map<String, Value>, String> {
    let mut document = Map::new();
    document.insert("nodes".into(), json!({}));
    let Some(existing_text) = existing_text.filter(|text| !text.trim().is_empty()) else {
        return Ok(document);
    };
    let parsed: Value = serde_json::from_str(existing_text)
        .map_err(|error| format!("Existing .tests is not valid JSON: {error}"))?;
    let Some(obj) = parsed.as_object() else {
        return Err("Existing .tests must be a JSON object.".into());
    };
    Ok(obj.clone())
}

pub fn update_tests_json(
    existing_text: Option<&str>,
    node_name: &str,
    cases: &[TestCase],
) -> Result<String, String> {
    let mut document = parse_existing_document(existing_text)?;
    let mut nodes = document
        .get("nodes")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    if cases.is_empty() {
        nodes.remove(node_name);
    } else {
        nodes.insert(
            node_name.into(),
            Value::Array(cases.iter().map(clean_test_case).collect()),
        );
    }
    document.insert("nodes".into(), Value::Object(nodes));
    Ok(format!(
        "{}\n",
        serde_json::to_string_pretty(&Value::Object(document)).unwrap_or_default()
    ))
}

/// Remove a node key from `.tests`, returning the updated document and
/// whether no node keys remain. Returns `Ok(None)` when the key is absent.
pub fn remove_tests_node_entry(
    existing_text: &str,
    node_name: &str,
) -> Result<Option<(String, bool)>, String> {
    let mut document = parse_existing_document(Some(existing_text))?;
    let Some(nodes) = document.get("nodes").and_then(Value::as_object) else {
        return Ok(None);
    };
    if !nodes.contains_key(node_name) {
        return Ok(None);
    }
    let mut updated_nodes = nodes.clone();
    updated_nodes.remove(node_name);
    let empty = updated_nodes.is_empty();
    document.insert("nodes".into(), Value::Object(updated_nodes));
    Ok(Some((
        format!(
            "{}\n",
            serde_json::to_string_pretty(&Value::Object(document)).unwrap_or_default()
        ),
        empty,
    )))
}

pub fn ensure_tests_node_entry(
    existing_text: Option<&str>,
    node_name: &str,
) -> Result<String, String> {
    let mut document = parse_existing_document(existing_text)?;
    let mut nodes = match document.get("nodes") {
        None => Map::new(),
        Some(Value::Object(nodes)) => nodes.clone(),
        Some(_) => return Err("Existing .tests nodes must be an object.".into()),
    };
    nodes
        .entry(node_name.to_string())
        .or_insert_with(|| json!([]));
    document.insert("nodes".into(), Value::Object(nodes));
    Ok(format!(
        "{}\n",
        serde_json::to_string_pretty(&Value::Object(document)).unwrap_or_default()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ExecSpec, NodeKind, PinSpec};

    fn definition() -> NodeDefinition {
        NodeDefinition {
            name: "increment".into(),
            display_name: None,
            function: None,
            kind: NodeKind::Script,
            abstract_node: false,
            comment: None,
            language: Some("python".into()),
            language_version: Some("3.14".into()),
            script: Some("scripts/math.py".into()),
            files: Vec::new(),
            graph: None,
            exec: ExecSpec {
                exec_in: 1,
                exec_out: 1,
            },
            inputs: vec![PinSpec::new("x", "int")],
            outputs: vec![PinSpec::new("result", "int")],
            error: None,
            intrinsic: None,
            type_params: Vec::new(),
            effects: Vec::new(),
            exec_in_names: Vec::new(),
            exec_out_names: Vec::new(),
            type_constraints: std::collections::BTreeMap::new(),
            types: Vec::new(),
            catalog_path: Some(".saber".into()),
            fragment_path: None,
            directory: String::new(),
            issues: Vec::new(),
        }
    }

    #[test]
    fn parses_and_validates_tests_document() {
        let raw = r#"{
          "nodes": {
            "increment": [
              {"name": "adds one", "inputs": {"x": 1}, "outputs": {"result": 2}},
              {"inputs": {"y": 1}, "raises": "ValueError"}
            ]
          }
        }"#;
        let parsed = parse_tests_document(raw);
        assert_eq!(parsed.cases_by_node.len(), 1);
        assert_eq!(parsed.cases_by_node["increment"].len(), 2);
        let mut issues = Vec::new();
        validate_test_case_pins(
            &parsed.cases_by_node["increment"][1],
            &definition(),
            &mut issues,
        );
        let codes: Vec<&str> = issues.iter().map(|i| i.code.as_str()).collect();
        assert!(codes.contains(&"unknown-test-input"));
        assert!(codes.contains(&"missing-test-input"));
    }

    #[test]
    fn indexes_suites_and_reports_file_issues() {
        let raw = r#"{"nodes":{"increment":[{"name":"ok","inputs":{"x":1},"outputs":{"result":2}}],"missing":[]}}"#;
        let mut file_issues = Vec::new();
        let suites = index_test_suites(".tests", "", raw, &[definition()], &mut file_issues);
        assert_eq!(suites.len(), 2);
        assert_eq!(file_issues.len(), 1);
        assert!(
            suites
                .iter()
                .find(|suite| suite.node_name == "increment")
                .unwrap()
                .issues
                .is_empty()
        );
        assert_eq!(
            suites
                .iter()
                .find(|suite| suite.node_name == "missing")
                .unwrap()
                .issues[0]
                .code,
            "unknown-test-node"
        );
    }

    #[test]
    fn updates_existing_tests_json() {
        let parsed = parse_tests_document(
            r#"{"nodes":{"increment":[{"name":"ok","inputs":{"x":1},"outputs":{"result":2}}]}}"#,
        );
        let updated =
            update_tests_json(None, "increment", &parsed.cases_by_node["increment"]).unwrap();
        let reparsed = parse_tests_document(&updated);
        assert_eq!(reparsed.cases_by_node["increment"][0].name, "ok");
        let ensured = ensure_tests_node_entry(Some(&updated), "other").unwrap();
        assert!(ensured.contains("\"other\""));
    }
}
