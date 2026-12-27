//! Project catalog loading and `.saber` parsing, mirrored from `src/lib/catalog.ts`.
//!
//! Validation coverage starts with the structural checks needed by the canvas
//! importer; compile checks and full type-system validation land with the
//! editor host integration.

use crate::model::NodeTestSuite;
use crate::model::{
    CatalogIssue, ExecSpec, FileEntry, FileKind, IssueSeverity, NodeDefinition, NodeIssue,
    NodeKind, PinSpec, ProjectModel, Severity, WorkspaceFiles,
};
use crate::tests_file::{TESTS_FILE, index_test_suites, sibling_catalog_path};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

pub const SABER_FILE: &str = ".saber";

const SCRIPT_REQUIRED: &[&str] = &[
    "language",
    "languageVersion",
    "script",
    "exec",
    "inputs",
    "outputs",
];
const SCRIPT_ALLOWED: &[&str] = &[
    "language",
    "languageVersion",
    "script",
    "exec",
    "inputs",
    "outputs",
    "error",
    "kind",
    "files",
    "abstract",
    "comment",
];
const GRAPH_REQUIRED: &[&str] = &["kind", "graph", "exec", "inputs", "outputs"];
const GRAPH_ALLOWED: &[&str] = &[
    "kind", "graph", "exec", "inputs", "outputs", "error", "abstract", "comment",
];
const RESERVED_NAMES: &[&str] = &[
    "start",
    "branch",
    "return",
    "literal",
    "fork",
    "join",
    "sequence",
    "emit",
    "listen",
    "var",
    "var_set",
    "queue_add",
    "queue_pop",
    "queue_close",
    "queue_wait",
    "activation",
    "callable_runner",
    "await",
    "break_tuple",
];

pub fn builtin_nodes() -> Vec<NodeDefinition> {
    vec![
        NodeDefinition::builtin("start", 0, 1),
        NodeDefinition::builtin("branch", 1, 2).with_inputs(&[("condition", "bool")]),
        NodeDefinition::builtin("return", 1, 0),
        NodeDefinition::builtin("literal", 0, 0).with_outputs(&[("value", "string")]),
        NodeDefinition::builtin("fork", 1, 2),
        NodeDefinition::builtin("join", 2, 1),
        NodeDefinition::builtin("sequence", 1, 2),
        NodeDefinition::builtin("emit", 1, 1).with_inputs(&[("payload", "Value")]),
        NodeDefinition::builtin("listen", 0, 1).with_outputs(&[("payload", "Value")]),
        NodeDefinition::builtin("var", 0, 0).with_outputs(&[("value", "queue")]),
        NodeDefinition::builtin("var_set", 1, 1)
            .with_inputs(&[("value", "Value")])
            .with_outputs(&[("value", "Value")]),
        NodeDefinition::builtin("queue_add", 1, 1)
            .with_inputs(&[("queue", "queue"), ("callable", "callable")])
            .with_outputs(&[("job", "job")])
            .with_error("error", "string"),
        NodeDefinition::builtin("queue_pop", 1, 1)
            .with_inputs(&[("queue", "queue")])
            .with_outputs(&[("callable", "callable")])
            .with_error("error", "string"),
        NodeDefinition::builtin("queue_close", 1, 1).with_inputs(&[("queue", "queue")]),
        NodeDefinition::builtin("queue_wait", 1, 1)
            .with_inputs(&[("queue", "queue")])
            .with_outputs(&[("state", "string"), ("length", "int"), ("revision", "int")]),
        NodeDefinition::builtin("activation", 1, 3)
            .with_inputs(&[("queue", "queue")])
            .with_outputs(&[("state", "string"), ("length", "int"), ("revision", "int")]),
        NodeDefinition::builtin("callable_runner", 1, 1).with_inputs(&[("callable", "callable")]),
        NodeDefinition::builtin("await", 1, 2)
            .with_inputs(&[("job", "job")])
            .with_outputs(&[("result", "Value"), ("error", "string")]),
        NodeDefinition::builtin("break_tuple", 0, 0)
            .with_inputs(&[("tuple", "Value")])
            .with_outputs(&[("item0", "Value"), ("item1", "Value")]),
    ]
}

pub fn normalize_relative_path(input: &str) -> String {
    let normalized = input.replace('\\', "/");
    let mut parts: Vec<&str> = Vec::new();
    for part in normalized.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            if parts.last().is_some_and(|last| *last != "..") {
                parts.pop();
            } else {
                parts.push(part);
            }
        } else {
            parts.push(part);
        }
    }
    parts.join("/")
}

pub fn is_absolute_path(value: &str) -> bool {
    value.starts_with('/')
        || (value.len() >= 3
            && value.as_bytes()[0].is_ascii_alphabetic()
            && value.as_bytes()[1] == b':'
            && matches!(value.as_bytes()[2], b'/' | b'\\'))
}

pub fn parent_directory(relative_path: &str) -> String {
    let normalized = normalize_relative_path(relative_path);
    match normalized.rfind('/') {
        Some(index) => normalized[..index].to_string(),
        None => String::new(),
    }
}

pub fn basename(relative_path: &str) -> String {
    let normalized = normalize_relative_path(relative_path);
    match normalized.rfind('/') {
        Some(index) => normalized[index + 1..].to_string(),
        None => normalized,
    }
}

pub fn resolve_relative(directory: &str, relative: &str) -> String {
    if directory.is_empty() {
        normalize_relative_path(relative)
    } else {
        normalize_relative_path(&format!("{directory}/{relative}"))
    }
}

pub fn escapes_root(relative_path: &str) -> bool {
    relative_path == ".." || relative_path.starts_with("../")
}

fn as_string(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .filter(|text| !text.trim().is_empty())
        .map(str::to_string)
}

fn add_issue(issues: &mut Vec<NodeIssue>, severity: IssueSeverity, code: &str, message: String) {
    issues.push(NodeIssue {
        code: code.into(),
        message,
        severity,
    });
}

fn check_keys(
    obj: &serde_json::Map<String, Value>,
    required: &[&str],
    allowed: &[&str],
    issues: &mut Vec<NodeIssue>,
) {
    let missing: Vec<&str> = required
        .iter()
        .copied()
        .filter(|key| !obj.contains_key(*key))
        .collect();
    if !missing.is_empty() {
        add_issue(
            issues,
            IssueSeverity::Error,
            "missing-fields",
            format!("missing required field(s): {}", missing.join(", ")),
        );
    }
    let mut unknown: Vec<&str> = obj
        .keys()
        .map(String::as_str)
        .filter(|key| !allowed.contains(key))
        .collect();
    unknown.sort_unstable();
    if !unknown.is_empty() {
        add_issue(
            issues,
            IssueSeverity::Error,
            "unknown-fields",
            format!("unknown field(s): {}", unknown.join(", ")),
        );
    }
}

fn non_negative_int(value: Option<&Value>) -> Option<usize> {
    value
        .and_then(Value::as_u64)
        .and_then(|value| usize::try_from(value).ok())
}

fn parse_exec(raw: Option<&Value>, issues: &mut Vec<NodeIssue>) -> ExecSpec {
    let Some(obj) = raw.and_then(Value::as_object) else {
        add_issue(
            issues,
            IssueSeverity::Error,
            "invalid-exec",
            "exec must be an object".into(),
        );
        return ExecSpec::default();
    };
    for key in obj.keys() {
        if key != "in" && key != "out" {
            add_issue(
                issues,
                IssueSeverity::Error,
                "unknown-fields",
                format!("exec has unknown field '{key}'"),
            );
        }
    }
    let exec_in = match non_negative_int(obj.get("in")) {
        Some(value) => value,
        None => {
            add_issue(
                issues,
                IssueSeverity::Error,
                "invalid-exec",
                "exec.in must be a non-negative integer".into(),
            );
            0
        }
    };
    let exec_out = match non_negative_int(obj.get("out")) {
        Some(value) => value,
        None => {
            add_issue(
                issues,
                IssueSeverity::Error,
                "invalid-exec",
                "exec.out must be a non-negative integer".into(),
            );
            0
        }
    };
    ExecSpec { exec_in, exec_out }
}

fn parse_pins(
    raw: Option<&Value>,
    field: &str,
    issues: &mut Vec<NodeIssue>,
    allow_defaults: bool,
    allow_mocks: bool,
) -> Vec<PinSpec> {
    let Some(items) = raw.and_then(Value::as_array) else {
        add_issue(
            issues,
            IssueSeverity::Error,
            "invalid-pins",
            format!("{field} must be an array"),
        );
        return Vec::new();
    };
    let mut pins = Vec::new();
    let mut seen = HashSet::new();
    for (index, value) in items.iter().enumerate() {
        let context = format!("{field}[{index}]");
        let Some(obj) = value.as_object() else {
            add_issue(
                issues,
                IssueSeverity::Error,
                "invalid-pin",
                format!("{context} must be an object"),
            );
            continue;
        };
        for key in obj.keys() {
            if key != "name" && key != "type" && key != "default" && key != "mock" {
                add_issue(
                    issues,
                    IssueSeverity::Error,
                    "unknown-fields",
                    format!("{context} has unknown field '{key}'"),
                );
            }
        }
        let name = as_string(obj.get("name"));
        let data_type = as_string(obj.get("type"));
        if name.is_none() {
            add_issue(
                issues,
                IssueSeverity::Error,
                "invalid-pin",
                format!("{context}.name must be a non-empty string"),
            );
        }
        if data_type.is_none() {
            add_issue(
                issues,
                IssueSeverity::Error,
                "invalid-pin",
                format!("{context}.type must be a non-empty string"),
            );
        }
        let (Some(name), Some(data_type)) = (name, data_type) else {
            continue;
        };
        if !seen.insert(name.clone()) {
            add_issue(
                issues,
                IssueSeverity::Error,
                "duplicate-pin",
                format!("{field} has duplicate pin name '{name}'"),
            );
        }
        let mut pin = PinSpec::new(&name, &data_type);
        if let Some(default) = obj.get("default") {
            if !allow_defaults {
                add_issue(
                    issues,
                    IssueSeverity::Error,
                    "default-not-allowed",
                    format!("{context}.default: defaults are only allowed on input pins"),
                );
            } else {
                // Canonical value coercion is ported with the shared type-system
                // module; preserve the literal for now.
                pin.has_default = Some(true);
                pin.default = Some(default.clone());
            }
        }
        if let Some(mock) = obj.get("mock") {
            if allow_defaults {
                add_issue(
                    issues,
                    IssueSeverity::Error,
                    "mock-not-allowed",
                    format!("{context}.mock: mocks are only allowed on output pins"),
                );
            } else if !allow_mocks {
                add_issue(
                    issues,
                    IssueSeverity::Error,
                    "mock-not-allowed",
                    format!("{context}.mock: mocks are only allowed on abstract nodes"),
                );
            } else {
                match crate::graph_vars::parse_canonical_value_type(&data_type) {
                    Ok(canonical) => {
                        if let Err(error) =
                            crate::graph_vars::coerce_value_for_type(mock, &canonical)
                        {
                            add_issue(
                                issues,
                                IssueSeverity::Error,
                                "invalid-mock",
                                format!("{context}.mock: {error}"),
                            );
                        } else {
                            pin.mock = Some(mock.clone());
                        }
                    }
                    Err(error) => add_issue(
                        issues,
                        IssueSeverity::Error,
                        "invalid-mock-type",
                        format!("{context}.mock: output type cannot be mocked: {error}"),
                    ),
                }
            }
        }
        pins.push(pin);
    }
    pins
}

fn parse_error_spec(
    raw: Option<&Value>,
    issues: &mut Vec<NodeIssue>,
    exec: &ExecSpec,
    outputs: &[PinSpec],
) -> Option<PinSpec> {
    let raw = raw?;
    if raw.is_null() {
        return None;
    }
    let Some(obj) = raw.as_object() else {
        add_issue(
            issues,
            IssueSeverity::Error,
            "invalid-error",
            "error must be an object or null".into(),
        );
        return None;
    };
    for key in obj.keys() {
        if key != "name" && key != "type" {
            add_issue(
                issues,
                IssueSeverity::Error,
                "unknown-fields",
                format!("error has unknown field '{key}'"),
            );
        }
    }
    let name = as_string(obj.get("name"));
    let data_type = as_string(obj.get("type"));
    if name.is_none() {
        add_issue(
            issues,
            IssueSeverity::Error,
            "invalid-error",
            "error.name must be a non-empty string".into(),
        );
    }
    if data_type.is_none() {
        add_issue(
            issues,
            IssueSeverity::Error,
            "invalid-error",
            "error.type must be a non-empty string".into(),
        );
    }
    let (Some(name), Some(data_type)) = (name, data_type) else {
        return None;
    };
    if outputs.iter().any(|pin| pin.name == name) {
        add_issue(
            issues,
            IssueSeverity::Error,
            "error-name-conflict",
            format!("error.name '{name}' conflicts with an output pin name"),
        );
    }
    if exec.exec_in == 0 && exec.exec_out == 0 {
        add_issue(
            issues,
            IssueSeverity::Error,
            "error-pins-require-exec",
            "error pins require at least one normal exec pin".into(),
        );
    }
    Some(PinSpec::new(&name, &data_type))
}

fn resolve_project_file(
    raw: Option<&Value>,
    field: &str,
    directory: &str,
    file_set: &HashSet<String>,
    issues: &mut Vec<NodeIssue>,
) -> Option<String> {
    let Some(value) = as_string(raw) else {
        add_issue(
            issues,
            IssueSeverity::Error,
            "invalid-path",
            format!("{field} must be a non-empty string"),
        );
        return None;
    };
    if is_absolute_path(&value) {
        add_issue(
            issues,
            IssueSeverity::Error,
            "absolute-path",
            format!("{field} must be a relative path"),
        );
        return None;
    }
    let resolved = resolve_relative(directory, &value);
    if escapes_root(&resolved) {
        add_issue(
            issues,
            IssueSeverity::Error,
            "path-escape",
            format!("{field} must stay inside the project root"),
        );
        return None;
    }
    if !file_set.contains(&resolved) {
        add_issue(
            issues,
            IssueSeverity::Error,
            "missing-file",
            format!("{field}: file not found: {resolved}"),
        );
    }
    Some(resolved)
}

fn parse_node_files(
    raw: Option<&Value>,
    directory: &str,
    existing_paths: &HashSet<String>,
    issues: &mut Vec<NodeIssue>,
) -> Vec<String> {
    let Some(raw) = raw else {
        return Vec::new();
    };
    let Some(items) = raw.as_array() else {
        add_issue(
            issues,
            IssueSeverity::Error,
            "invalid-files",
            "files must be an array of relative paths".into(),
        );
        return Vec::new();
    };
    let mut files = Vec::new();
    for (index, value) in items.iter().enumerate() {
        let context = format!("files[{index}]");
        let Some(value) = value.as_str().filter(|text| !text.trim().is_empty()) else {
            add_issue(
                issues,
                IssueSeverity::Error,
                "invalid-files",
                format!("{context} must be a non-empty string"),
            );
            continue;
        };
        if is_absolute_path(value) {
            add_issue(
                issues,
                IssueSeverity::Error,
                "absolute-path",
                format!("{context} must be a relative path"),
            );
            continue;
        }
        let resolved = resolve_relative(directory, value);
        let stays_inside = if directory.is_empty() {
            resolved != ".." && !resolved.starts_with("../")
        } else {
            resolved == directory || resolved.starts_with(&format!("{directory}/"))
        };
        if !stays_inside {
            add_issue(
                issues,
                IssueSeverity::Error,
                "path-escape",
                format!("{context}: helper path must stay inside the catalog directory"),
            );
            continue;
        }
        if !existing_paths.contains(&resolved) {
            add_issue(
                issues,
                IssueSeverity::Error,
                "missing-file",
                format!("{context}: path not found: {resolved}"),
            );
            continue;
        }
        files.push(resolved);
    }
    files
}

fn parse_node_definition(
    name: &str,
    raw_entry: &Value,
    catalog_path: &str,
    file_set: &HashSet<String>,
    existing_paths: &HashSet<String>,
) -> NodeDefinition {
    let issues = Vec::new();
    let directory = parent_directory(catalog_path);
    let mut definition = NodeDefinition {
        name: name.into(),
        kind: NodeKind::Script,
        abstract_node: false,
        comment: None,
        language: None,
        language_version: None,
        script: None,
        files: Vec::new(),
        graph: None,
        exec: ExecSpec::default(),
        inputs: Vec::new(),
        outputs: Vec::new(),
        error: None,
        catalog_path: Some(catalog_path.into()),
        fragment_path: None,
        directory,
        issues,
    };
    if name.trim().is_empty() {
        add_issue(
            &mut definition.issues,
            IssueSeverity::Error,
            "invalid-node-name",
            "node name must be non-empty".into(),
        );
    }
    if RESERVED_NAMES.contains(&name) {
        add_issue(
            &mut definition.issues,
            IssueSeverity::Error,
            "reserved-node-name",
            format!("node name '{name}' is reserved for a built-in node"),
        );
    }
    let Some(entry) = raw_entry.as_object() else {
        add_issue(
            &mut definition.issues,
            IssueSeverity::Error,
            "invalid-node",
            "node metadata must be an object".into(),
        );
        return definition;
    };
    if let Some(raw_kind) = entry.get("kind") {
        if raw_kind.is_null() {
            definition.kind = NodeKind::Script;
        } else {
            match raw_kind.as_str() {
                Some("script") => definition.kind = NodeKind::Script,
                Some("graph") => definition.kind = NodeKind::Graph,
                _ => {
                    definition.kind = NodeKind::Script;
                    add_issue(
                        &mut definition.issues,
                        IssueSeverity::Error,
                        "invalid-kind",
                        "kind must be 'script' or 'graph'".into(),
                    );
                }
            }
        }
    }
    let (required, allowed) = match definition.kind {
        NodeKind::Graph => (GRAPH_REQUIRED, GRAPH_ALLOWED),
        _ => (SCRIPT_REQUIRED, SCRIPT_ALLOWED),
    };
    check_keys(entry, required, allowed, &mut definition.issues);
    match entry.get("abstract") {
        None | Some(Value::Null) => {}
        Some(Value::Bool(value)) => definition.abstract_node = *value,
        Some(_) => add_issue(
            &mut definition.issues,
            IssueSeverity::Error,
            "invalid-abstract",
            "abstract must be a boolean".into(),
        ),
    }
    match entry.get("comment") {
        None | Some(Value::Null) => {}
        Some(Value::String(text)) => {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                definition.comment = Some(trimmed.to_string());
            }
        }
        Some(_) => add_issue(
            &mut definition.issues,
            IssueSeverity::Error,
            "invalid-comment",
            "comment must be a string".into(),
        ),
    }
    definition.exec = parse_exec(entry.get("exec"), &mut definition.issues);
    definition.inputs = parse_pins(
        entry.get("inputs"),
        "inputs",
        &mut definition.issues,
        true,
        false,
    );
    definition.outputs = parse_pins(
        entry.get("outputs"),
        "outputs",
        &mut definition.issues,
        false,
        definition.abstract_node,
    );
    definition.error = parse_error_spec(
        entry.get("error"),
        &mut definition.issues,
        &definition.exec,
        &definition.outputs,
    );

    if definition.kind == NodeKind::Script {
        definition.language = as_string(entry.get("language"));
        definition.language_version = as_string(entry.get("languageVersion"));
        match definition.language.as_deref() {
            None => add_issue(
                &mut definition.issues,
                IssueSeverity::Error,
                "invalid-language",
                "language must be a non-empty string".into(),
            ),
            Some(language) if language != "python" && language != "rust" => add_issue(
                &mut definition.issues,
                IssueSeverity::Error,
                "invalid-language",
                format!("language '{language}' is not supported (expected 'python' or 'rust')"),
            ),
            _ => {}
        }
        if definition.language_version.is_none() {
            add_issue(
                &mut definition.issues,
                IssueSeverity::Error,
                "invalid-language-version",
                "languageVersion must be a non-empty string".into(),
            );
        }
        definition.script = resolve_project_file(
            entry.get("script"),
            "script",
            &definition.directory,
            file_set,
            &mut definition.issues,
        );
        definition.files = parse_node_files(
            entry.get("files"),
            &definition.directory,
            existing_paths,
            &mut definition.issues,
        );
        return definition;
    }

    definition.graph = resolve_project_file(
        entry.get("graph"),
        "graph",
        &definition.directory,
        file_set,
        &mut definition.issues,
    );
    if let Some(graph) = &definition.graph
        && !graph.ends_with(".excalidraw")
    {
        add_issue(
            &mut definition.issues,
            IssueSeverity::Error,
            "invalid-graph-path",
            "graph must point to an .excalidraw file".into(),
        );
    }
    let exec_ok = (definition.exec.exec_in == 0 && definition.exec.exec_out == 0)
        || (definition.exec.exec_in == 1 && definition.exec.exec_out == 1);
    if !exec_ok {
        add_issue(
            &mut definition.issues,
            IssueSeverity::Error,
            "invalid-graph-exec",
            "graph nodes must have exec in/out of 0/0 (pure) or 1/1 (control)".into(),
        );
    }
    if definition.exec.exec_in == 0
        && definition.exec.exec_out == 0
        && definition.outputs.is_empty()
    {
        add_issue(
            &mut definition.issues,
            IssueSeverity::Error,
            "pure-graph-requires-output",
            "pure graph nodes require at least one output".into(),
        );
    }
    definition
}

/// Parsed contents of one `.saber` catalog or fragment document.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CatalogDocumentParse {
    pub nodes: Vec<NodeDefinition>,
    pub issues: Vec<CatalogIssue>,
}

fn parse_catalog_raw(
    path: &str,
    is_fragment: bool,
    text: &str,
    file_set: &HashSet<String>,
    existing_paths: &HashSet<String>,
) -> CatalogDocumentParse {
    let mut issues: Vec<CatalogIssue> = Vec::new();
    let mut nodes: Vec<NodeDefinition> = Vec::new();
    let directory = parent_directory(path);
    let data: Value = match serde_json::from_str(text) {
        Ok(data) => data,
        Err(error) => {
            issues.push(CatalogIssue {
                catalog_path: path.to_string(),
                directory,
                message: format!("invalid JSON: {error}"),
                severity: Severity::Error,
            });
            return CatalogDocumentParse { nodes, issues };
        }
    };
    let Some(top) = data.as_object() else {
        issues.push(CatalogIssue {
            catalog_path: path.to_string(),
            directory,
            message: "catalog must be a JSON object".into(),
            severity: Severity::Error,
        });
        return CatalogDocumentParse { nodes, issues };
    };
    for key in top.keys() {
        if key != "nodes" {
            issues.push(CatalogIssue {
                catalog_path: path.to_string(),
                directory: directory.clone(),
                message: format!("catalog has unknown field '{key}'"),
                severity: Severity::Error,
            });
        }
    }
    let Some(entries) = top.get("nodes").and_then(Value::as_object) else {
        issues.push(CatalogIssue {
            catalog_path: path.to_string(),
            directory,
            message: "catalog.nodes must be an object".into(),
            severity: Severity::Error,
        });
        return CatalogDocumentParse { nodes, issues };
    };
    if is_fragment {
        let stem = basename(path)
            .strip_suffix(".saber")
            .unwrap_or_default()
            .to_string();
        if entries.len() != 1 {
            issues.push(CatalogIssue {
                catalog_path: path.to_string(),
                directory,
                message: format!(
                    "fragment must contain exactly one node, found {}",
                    entries.len()
                ),
                severity: Severity::Error,
            });
            return CatalogDocumentParse { nodes, issues };
        }
        let (node_name, raw_entry) = entries.iter().next().expect("one entry");
        if node_name != &stem {
            issues.push(CatalogIssue {
                catalog_path: path.to_string(),
                directory,
                message: format!(
                    "fragment node name '{node_name}' must match file name '{stem}.saber'"
                ),
                severity: Severity::Error,
            });
            return CatalogDocumentParse { nodes, issues };
        }
        let mut definition =
            parse_node_definition(node_name, raw_entry, path, file_set, existing_paths);
        let sibling_catalog = if directory.is_empty() {
            SABER_FILE.to_string()
        } else {
            format!("{directory}/{SABER_FILE}")
        };
        definition.catalog_path = Some(sibling_catalog);
        definition.fragment_path = Some(path.to_string());
        nodes.push(definition);
        return CatalogDocumentParse { nodes, issues };
    }
    for (node_name, raw_entry) in entries {
        nodes.push(parse_node_definition(
            node_name,
            raw_entry,
            path,
            file_set,
            existing_paths,
        ));
    }
    CatalogDocumentParse { nodes, issues }
}

/// Parse one `.saber` catalog or fragment document against the project's file list.
///
/// Node definitions are returned in document order. No filesystem access is performed;
/// `entries` supplies the known project paths used for relative-path validation.
pub fn parse_catalog_document(
    catalog_path: &str,
    text: &str,
    entries: &[FileEntry],
) -> CatalogDocumentParse {
    let existing_paths: HashSet<String> = entries
        .iter()
        .map(|entry| entry.relative_path.clone())
        .collect();
    let file_set: HashSet<String> = entries
        .iter()
        .filter(|entry| entry.kind == FileKind::File)
        .map(|entry| entry.relative_path.clone())
        .collect();
    let file_name = basename(catalog_path);
    let is_fragment = file_name != SABER_FILE && file_name.ends_with(".saber");
    parse_catalog_raw(catalog_path, is_fragment, text, &file_set, &existing_paths)
}

/// Load the pure project model from a scanned workspace file list.
///
/// `read_text` is supplied by the host (filesystem or test fixture). Compile
/// checks and `tests` indexing are host/next-phase work and are intentionally
/// absent here.
pub fn load_project_model<F>(files: &WorkspaceFiles, read_text: F) -> ProjectModel
where
    F: Fn(&str) -> Result<String, String>,
{
    let existing_paths: HashSet<String> = files
        .entries
        .iter()
        .map(|entry| entry.relative_path.clone())
        .collect();
    let file_set: HashSet<String> = files
        .entries
        .iter()
        .filter(|entry| entry.kind == FileKind::File)
        .map(|entry| entry.relative_path.clone())
        .collect();
    let mut catalog_paths: Vec<String> = files
        .entries
        .iter()
        .filter(|entry| entry.kind == FileKind::File && entry.name == SABER_FILE)
        .map(|entry| entry.relative_path.clone())
        .collect();
    catalog_paths.sort();
    let mut fragment_paths: Vec<String> = files
        .entries
        .iter()
        .filter(|entry| {
            entry.kind == FileKind::File
                && entry.name != SABER_FILE
                && entry.name.ends_with(".saber")
                && !entry.name.starts_with('.')
        })
        .map(|entry| entry.relative_path.clone())
        .collect();
    fragment_paths.sort();

    let mut catalog_issues: Vec<CatalogIssue> = Vec::new();
    let mut nodes: Vec<NodeDefinition> = Vec::new();
    let mut sources: Vec<(String, bool)> = catalog_paths
        .iter()
        .map(|path| (path.clone(), false))
        .chain(fragment_paths.iter().map(|path| (path.clone(), true)))
        .collect();
    sources.sort_by(|a, b| a.0.cmp(&b.0));

    for (path, is_fragment) in sources {
        let directory = parent_directory(&path);
        let text = match read_text(&path) {
            Ok(text) => text,
            Err(error) => {
                catalog_issues.push(CatalogIssue {
                    catalog_path: path.clone(),
                    directory,
                    message: format!(
                        "cannot read {}: {error}",
                        if is_fragment { "fragment" } else { "catalog" }
                    ),
                    severity: Severity::Error,
                });
                continue;
            }
        };
        let parsed = parse_catalog_raw(&path, is_fragment, &text, &file_set, &existing_paths);
        catalog_issues.extend(parsed.issues);
        nodes.extend(parsed.nodes);
    }

    let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
    for (index, node) in nodes.iter().enumerate() {
        by_name.entry(node.name.clone()).or_default().push(index);
    }
    for (name, indices) in by_name {
        if indices.len() > 1 {
            let origins: Vec<String> = indices
                .iter()
                .map(|index| {
                    let node = &nodes[*index];
                    node.fragment_path
                        .clone()
                        .or_else(|| node.catalog_path.clone())
                        .unwrap_or_default()
                })
                .collect();
            for index in indices {
                add_issue(
                    &mut nodes[index].issues,
                    IssueSeverity::Error,
                    "duplicate-node",
                    format!("duplicate node '{name}' defined in: {}", origins.join(", ")),
                );
            }
        }
    }
    nodes.sort_by(|a, b| {
        a.name.cmp(&b.name).then_with(|| {
            a.catalog_path
                .as_deref()
                .unwrap_or("")
                .cmp(b.catalog_path.as_deref().unwrap_or(""))
        })
    });

    let mut tests_paths: Vec<String> = files
        .entries
        .iter()
        .filter(|entry| entry.kind == FileKind::File && entry.name == TESTS_FILE)
        .map(|entry| entry.relative_path.clone())
        .collect();
    tests_paths.sort();
    let mut test_suites: Vec<NodeTestSuite> = Vec::new();
    for tests_path in tests_paths {
        let directory = parent_directory(&tests_path);
        let catalog_path = sibling_catalog_path(&tests_path);
        let has_catalog = catalog_paths.contains(&catalog_path)
            || nodes
                .iter()
                .any(|node| node.catalog_path.as_deref() == Some(catalog_path.as_str()));
        if !has_catalog {
            catalog_issues.push(CatalogIssue {
                catalog_path: tests_path.clone(),
                directory,
                message: format!("no sibling {SABER_FILE} catalog found for {TESTS_FILE}"),
                severity: Severity::Error,
            });
            continue;
        }
        let text = match read_text(&tests_path) {
            Ok(text) => text,
            Err(error) => {
                catalog_issues.push(CatalogIssue {
                    catalog_path: tests_path.clone(),
                    directory,
                    message: format!("cannot read tests: {error}"),
                    severity: Severity::Error,
                });
                continue;
            }
        };
        let catalog_nodes: Vec<NodeDefinition> = nodes
            .iter()
            .filter(|node| node.catalog_path.as_deref() == Some(catalog_path.as_str()))
            .cloned()
            .collect();
        test_suites.extend(index_test_suites(
            &tests_path,
            &directory,
            &text,
            &catalog_nodes,
            &mut catalog_issues,
        ));
    }
    test_suites.sort_by(|a, b| {
        a.node_name
            .cmp(&b.node_name)
            .then_with(|| a.tests_path.cmp(&b.tests_path))
    });

    let graph_files = files
        .entries
        .iter()
        .filter(|entry| entry.kind == FileKind::File && entry.name.ends_with(".excalidraw"))
        .cloned()
        .collect();

    ProjectModel {
        root: files.root.clone(),
        entries: files.entries.clone(),
        nodes,
        builtins: builtin_nodes(),
        catalog_issues,
        graph_files,
        test_suites,
    }
}

/// Minimal workspace scan of a fixture/project directory for tests and the
/// current Phase 1 app spike. The host crate will own the real scanner.
pub fn scan_workspace_entries(root: &std::path::Path) -> Vec<FileEntry> {
    fn walk(root: &std::path::Path, dir: &std::path::Path, entries: &mut Vec<FileEntry>) {
        let Ok(read_dir) = std::fs::read_dir(dir) else {
            return;
        };
        let mut paths: Vec<_> = read_dir.filter_map(Result::ok).map(|e| e.path()).collect();
        paths.sort();
        for path in paths {
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if matches!(
                name,
                ".git" | ".obsidian" | ".venv" | "venv" | "__pycache__" | "node_modules"
            ) {
                continue;
            }
            let relative = path
                .strip_prefix(root)
                .ok()
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|| name.to_string());
            if path.is_dir() {
                entries.push(FileEntry {
                    relative_path: relative,
                    name: name.to_string(),
                    kind: FileKind::Dir,
                });
                walk(root, &path, entries);
            } else if path.is_file() {
                entries.push(FileEntry {
                    relative_path: relative,
                    name: name.to_string(),
                    kind: FileKind::File,
                });
            }
        }
    }
    let mut entries = Vec::new();
    walk(root, root, &mut entries);
    entries
}

/// Load a project directly from a directory on disk.
pub fn load_project_from_dir(root: &std::path::Path) -> ProjectModel {
    let files = WorkspaceFiles {
        root: root.to_string_lossy().to_string(),
        entries: scan_workspace_entries(root),
    };
    load_project_model(&files, |relative| {
        std::fs::read_to_string(root.join(relative)).map_err(|error| error.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn fixture_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../tests/fixtures/project")
    }

    #[test]
    fn loads_fixture_catalog_nodes() {
        let project = load_project_from_dir(&fixture_root());
        assert!(
            project.catalog_issues.is_empty(),
            "{:?}",
            project.catalog_issues
        );
        let names: Vec<&str> = project.nodes.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["increment", "is_negative", "is_positive", "print", "source"]
        );
        let increment = project
            .nodes
            .iter()
            .find(|node| node.name == "increment")
            .unwrap();
        assert!(increment.issues.is_empty(), "{:?}", increment.issues);
        assert_eq!(increment.exec.exec_in, 1);
        assert_eq!(increment.exec.exec_out, 1);
        assert_eq!(increment.inputs[0].name, "x");
        assert_eq!(increment.inputs[0].data_type, "int");
        assert_eq!(increment.script.as_deref(), Some("scripts/math.py"));
        assert_eq!(project.builtins.len(), 19);
    }

    #[test]
    fn loads_sibling_tests_and_reports_unknown_nodes() {
        let files = WorkspaceFiles {
            root: "/project".into(),
            entries: vec![
                FileEntry {
                    relative_path: ".saber".into(),
                    name: ".saber".into(),
                    kind: FileKind::File,
                },
                FileEntry {
                    relative_path: "scripts/math.py".into(),
                    name: "math.py".into(),
                    kind: FileKind::File,
                },
                FileEntry {
                    relative_path: ".tests".into(),
                    name: ".tests".into(),
                    kind: FileKind::File,
                },
                FileEntry {
                    relative_path: "scripts/extra.py".into(),
                    name: "extra.py".into(),
                    kind: FileKind::File,
                },
            ],
        };
        let project = load_project_model(&files, |path| {
            match path {
            ".saber" => Ok(r#"{"nodes":{"increment":{"language":"python","languageVersion":"3.14","script":"scripts/math.py","exec":{"in":1,"out":1},"inputs":[{"name":"x","type":"int"}],"outputs":[{"name":"result","type":"int"}]}}}"#.into()),
            ".tests" => Ok(r#"{"nodes":{"increment":[{"name":"adds","inputs":{"x":1},"outputs":{"result":2}}],"ghost":[]}}"#.into()),
            _ => Ok(String::new()),
        }
        });
        assert_eq!(project.test_suites.len(), 2);
        let increment = project
            .test_suites
            .iter()
            .find(|suite| suite.node_name == "increment")
            .unwrap();
        assert!(increment.issues.is_empty());
        assert_eq!(increment.cases.len(), 1);
        assert_eq!(increment.catalog_path, ".saber");
        assert!(
            project
                .catalog_issues
                .iter()
                .any(|issue| issue.message.contains("unknown node 'ghost'"))
        );
    }
}

#[cfg(test)]
mod catalog_document_parse_tests {
    use super::*;

    #[test]
    fn parses_single_catalog_preserving_document_order() {
        let entries = vec![
            FileEntry {
                relative_path: "scripts/math.py".into(),
                name: "math.py".into(),
                kind: FileKind::File,
            },
            FileEntry {
                relative_path: ".saber".into(),
                name: ".saber".into(),
                kind: FileKind::File,
            },
        ];
        let raw = r#"{
  "nodes": {
    "zeta": {
      "language": "python",
      "languageVersion": "3.14",
      "script": "scripts/math.py",
      "exec": { "in": 0, "out": 0 },
      "inputs": [],
      "outputs": []
    },
    "alpha": {
      "language": "python",
      "languageVersion": "3.14",
      "script": "scripts/math.py",
      "exec": { "in": 0, "out": 0 },
      "inputs": [],
      "outputs": []
    }
  }
}"#;
        let parsed = parse_catalog_document(".saber", raw, &entries);
        assert!(parsed.issues.is_empty(), "{:?}", parsed.issues);
        let names: Vec<&str> = parsed.nodes.iter().map(|node| node.name.as_str()).collect();
        assert_eq!(names, vec!["zeta", "alpha"]);
    }
}
