//! Per-node `.saber` definition parsing.
//!
//! Validates one catalog/fragment node entry (kind, fields, metadata, pins,
//! files, and primitive intrinsic contracts) into a `NodeDefinition`. The IDE
//! mirrors the schema-v1 structural rules; full type and runtime validation
//! stays with the Saber compiler.

use crate::model::{ExecSpec, IssueSeverity, NodeDefinition, NodeIssue, NodeKind, NominalTypeDecl};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};

use super::metadata::{parse_effects_value, parse_type_constraints_value, parse_type_params_value};
use super::nominal::{CatalogTypeRegistry, parse_script_pin_types, validate_dynamic_pin_policy};
use super::pins::{parse_error_spec, parse_exec, parse_pins};
use super::primitive::{PrimitiveContractCheck, validate_primitive_contract};
use super::{
    add_issue, as_string, check_keys, escapes_root, is_absolute_path, is_identifier,
    is_intrinsic_identifier, parent_directory, resolve_relative,
};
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
    "function",
    "displayName",
    "exec",
    "execIn",
    "execOut",
    "inputs",
    "outputs",
    "error",
    "kind",
    "files",
    "abstract",
    "comment",
    "typeParams",
    "effects",
    "typeConstraints",
];
const GRAPH_REQUIRED: &[&str] = &["kind", "graph", "exec", "inputs", "outputs"];
const GRAPH_ALLOWED: &[&str] = &[
    "kind",
    "graph",
    "displayName",
    "exec",
    "execIn",
    "execOut",
    "inputs",
    "outputs",
    "error",
    "abstract",
    "comment",
    "typeParams",
    "effects",
    "typeConstraints",
];
const PRIMITIVE_REQUIRED: &[&str] = &["kind", "intrinsic", "exec", "inputs", "outputs"];
const PRIMITIVE_ALLOWED: &[&str] = &[
    "kind",
    "intrinsic",
    "displayName",
    "exec",
    "inputs",
    "outputs",
    "error",
    "comment",
    "typeParams",
    "effects",
    "typeConstraints",
];
const PRIMITIVE_FORBIDDEN: &[&str] =
    &["language", "languageVersion", "script", "files", "abstract"];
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
    "add_to_queue",
    "close_queue",
    "break_tuple",
];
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

fn parse_exec_names(
    raw: Option<&Value>,
    field: &str,
    expected_len: usize,
    issues: &mut Vec<NodeIssue>,
) -> Vec<String> {
    let Some(raw) = raw else {
        return Vec::new();
    };
    let Some(items) = raw.as_array() else {
        add_issue(
            issues,
            IssueSeverity::Error,
            "invalid-exec-names",
            format!("{field} must be an array of exec pin names"),
        );
        return Vec::new();
    };
    if items.len() != expected_len {
        add_issue(
            issues,
            IssueSeverity::Error,
            "invalid-exec-names",
            format!(
                "{field} has {} name(s) but exec declares {expected_len} pin(s)",
                items.len()
            ),
        );
    }
    let mut names = Vec::with_capacity(items.len());
    let mut seen = HashSet::new();
    for (index, item) in items.iter().enumerate() {
        let Some(text) = item.as_str().map(str::trim).filter(|t| !t.is_empty()) else {
            add_issue(
                issues,
                IssueSeverity::Error,
                "invalid-exec-names",
                format!("{field}[{index}] must be a non-empty string"),
            );
            continue;
        };
        if !is_identifier(text) {
            add_issue(
                issues,
                IssueSeverity::Error,
                "invalid-exec-names",
                format!("{field}[{index}]: '{text}' must be a valid identifier"),
            );
            continue;
        }
        if !seen.insert(text.to_string()) {
            add_issue(
                issues,
                IssueSeverity::Error,
                "invalid-exec-names",
                format!("{field} repeats exec pin name '{text}'"),
            );
            continue;
        }
        names.push(text.to_string());
    }
    names
}

pub(super) fn parse_node_definition(
    name: &str,
    raw_entry: &Value,
    catalog_path: &str,
    file_set: &HashSet<String>,
    existing_paths: &HashSet<String>,
    registry: &CatalogTypeRegistry,
    document_types: &[NominalTypeDecl],
) -> NodeDefinition {
    let issues = Vec::new();
    let directory = parent_directory(catalog_path);
    let mut definition = NodeDefinition {
        name: name.into(),
        display_name: None,
        function: None,
        kind: NodeKind::Script,
        abstract_node: false,
        comment: None,
        language: None,
        language_version: None,
        script: None,
        files: Vec::new(),
        graph: None,
        exec: ExecSpec::default(),
        exec_in_names: Vec::new(),
        exec_out_names: Vec::new(),
        inputs: Vec::new(),
        outputs: Vec::new(),
        error: None,
        intrinsic: None,
        type_params: Vec::new(),
        effects: Vec::new(),
        type_constraints: BTreeMap::new(),
        types: document_types.to_vec(),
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
                Some("primitive") => definition.kind = NodeKind::Primitive,
                _ => {
                    definition.kind = NodeKind::Script;
                    add_issue(
                        &mut definition.issues,
                        IssueSeverity::Error,
                        "invalid-kind",
                        "kind must be 'script', 'graph', or 'primitive'".into(),
                    );
                }
            }
        }
    }
    if definition.kind == NodeKind::Primitive {
        for forbidden in PRIMITIVE_FORBIDDEN {
            if entry.contains_key(*forbidden) {
                add_issue(
                    &mut definition.issues,
                    IssueSeverity::Error,
                    "forbidden-field",
                    format!("nodes.{name}: field '{forbidden}' is not allowed on primitive nodes"),
                );
            }
        }
        let mut allowed: Vec<&str> = PRIMITIVE_ALLOWED.to_vec();
        allowed.extend_from_slice(PRIMITIVE_FORBIDDEN);
        check_keys(entry, PRIMITIVE_REQUIRED, &allowed, &mut definition.issues);
    } else {
        let (required, allowed) = match definition.kind {
            NodeKind::Graph => (GRAPH_REQUIRED, GRAPH_ALLOWED),
            _ => (SCRIPT_REQUIRED, SCRIPT_ALLOWED),
        };
        check_keys(entry, required, allowed, &mut definition.issues);
    }
    match entry.get("abstract") {
        None | Some(Value::Null) => {}
        Some(Value::Bool(value)) if definition.kind != NodeKind::Primitive => {
            definition.abstract_node = *value;
        }
        Some(Value::Bool(_)) => {}
        Some(_) => add_issue(
            &mut definition.issues,
            IssueSeverity::Error,
            "invalid-abstract",
            "abstract must be a boolean".into(),
        ),
    }
    match entry.get("displayName") {
        None | Some(Value::Null) => {}
        Some(Value::String(text)) => {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                definition.display_name = Some(trimmed.to_string());
            }
        }
        Some(_) => add_issue(
            &mut definition.issues,
            IssueSeverity::Error,
            "invalid-display-name",
            "displayName must be a string".into(),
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
    let node_context = format!("nodes.{name}");
    let type_params = match parse_type_params_value(entry.get("typeParams"), &node_context) {
        Ok(params) => {
            for param in &params {
                if registry.contains(param) {
                    add_issue(
                        &mut definition.issues,
                        IssueSeverity::Error,
                        "invalid-type-params",
                        format!(
                            "{node_context}.typeParams: type parameter '{param}' conflicts with declared nominal type '{param}'"
                        ),
                    );
                }
            }
            params
        }
        Err(message) => {
            add_issue(
                &mut definition.issues,
                IssueSeverity::Error,
                "invalid-type-params",
                message,
            );
            Vec::new()
        }
    };
    definition.type_params = type_params.clone();
    definition.exec = parse_exec(entry.get("exec"), &mut definition.issues);
    definition.exec_in_names = parse_exec_names(
        entry.get("execIn"),
        &format!("{node_context}.execIn"),
        definition.exec.exec_in,
        &mut definition.issues,
    );
    definition.exec_out_names = parse_exec_names(
        entry.get("execOut"),
        &format!("{node_context}.execOut"),
        definition.exec.exec_out,
        &mut definition.issues,
    );
    definition.type_constraints = match parse_type_constraints_value(
        entry.get("typeConstraints"),
        &node_context,
        &type_params,
        registry,
    ) {
        Ok(constraints) => constraints,
        Err(message) => {
            add_issue(
                &mut definition.issues,
                IssueSeverity::Error,
                "invalid-type-constraints",
                message,
            );
            BTreeMap::new()
        }
    };
    definition.effects = match parse_effects_value(entry.get("effects"), &node_context) {
        Ok(effects) => effects,
        Err(message) => {
            add_issue(
                &mut definition.issues,
                IssueSeverity::Error,
                "invalid-effects",
                message,
            );
            Vec::new()
        }
    };
    if definition.exec.exec_in == 0
        && definition.exec.exec_out == 0
        && !definition.effects.is_empty()
    {
        add_issue(
            &mut definition.issues,
            IssueSeverity::Error,
            "invalid-effects",
            format!("{node_context}.effects: pure nodes (exec 0/0) must not declare effects"),
        );
    }
    definition.inputs = parse_pins(
        entry.get("inputs"),
        "inputs",
        &mut definition.issues,
        true,
        false,
        &definition.exec,
        &definition.exec_out_names,
        registry,
        &type_params,
    );
    definition.outputs = parse_pins(
        entry.get("outputs"),
        "outputs",
        &mut definition.issues,
        false,
        definition.abstract_node,
        &definition.exec,
        &definition.exec_out_names,
        registry,
        &type_params,
    );
    if definition.kind == NodeKind::Primitive {
        if entry.get("error").is_some_and(|value| !value.is_null()) {
            add_issue(
                &mut definition.issues,
                IssueSeverity::Error,
                "primitive-error",
                format!(
                    "{node_context}: primitive nodes cannot declare an error pin; intrinsic contracts have no error interface"
                ),
            );
        }
        if definition
            .inputs
            .iter()
            .any(|pin| pin.has_default == Some(true))
            || definition.outputs.iter().any(|pin| pin.mock.is_some())
        {
            add_issue(
                &mut definition.issues,
                IssueSeverity::Error,
                "invalid-primitive-pins",
                format!(
                    "{node_context}: primitive pins cannot declare defaults or mocks; built-in intrinsic contracts are authoritative"
                ),
            );
        }
    } else {
        definition.error = parse_error_spec(
            entry.get("error"),
            &mut definition.issues,
            &definition.exec,
            &definition.outputs,
            registry,
            &type_params,
        );
    }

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
        match entry.get("function") {
            None | Some(Value::Null) => {}
            Some(Value::String(text)) => {
                let trimmed = text.trim();
                if trimmed.is_empty() {
                    add_issue(
                        &mut definition.issues,
                        IssueSeverity::Error,
                        "invalid-function",
                        "function must be a non-empty string".into(),
                    );
                } else if !is_identifier(trimmed) {
                    add_issue(
                        &mut definition.issues,
                        IssueSeverity::Error,
                        "invalid-function",
                        format!("function '{trimmed}' must be a valid identifier"),
                    );
                } else if crate::scaffold::is_language_keyword(
                    definition.language.as_deref().unwrap_or("python"),
                    trimmed,
                ) {
                    add_issue(
                        &mut definition.issues,
                        IssueSeverity::Error,
                        "invalid-function",
                        format!("function '{trimmed}' is a language keyword"),
                    );
                } else {
                    definition.function = Some(trimmed.to_string());
                }
            }
            Some(_) => add_issue(
                &mut definition.issues,
                IssueSeverity::Error,
                "invalid-function",
                "function must be a string".into(),
            ),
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
        let dynamic_allowed =
            definition.language.as_deref() == Some("python") && !definition.abstract_node;
        let dynamic_reason = if definition.abstract_node {
            "abstract nodes cannot use dynamic pins"
        } else if definition.language.as_deref() == Some("rust") {
            "Rust script nodes cannot use dynamic pins"
        } else {
            "only Python script nodes can use dynamic pins"
        };
        validate_dynamic_pin_policy(
            &[
                ("inputs", definition.inputs.as_slice()),
                ("outputs", definition.outputs.as_slice()),
            ],
            &definition.type_params,
            registry,
            dynamic_allowed,
            dynamic_reason,
            &mut definition.issues,
        );
        parse_script_pin_types(
            definition.language.as_deref(),
            &definition.inputs,
            &definition.outputs,
            &definition.type_params,
            registry,
            &mut definition.issues,
        );
        return definition;
    }

    if definition.kind == NodeKind::Primitive {
        if let Some(raw_intrinsic) = entry.get("intrinsic") {
            match as_string(Some(raw_intrinsic)) {
                Some(intrinsic) => {
                    if !is_intrinsic_identifier(&intrinsic) {
                        add_issue(
                            &mut definition.issues,
                            IssueSeverity::Error,
                            "invalid-intrinsic",
                            format!(
                                "{node_context}.intrinsic: '{intrinsic}' must be a dot-namespaced intrinsic identifier (e.g. 'int.add')"
                            ),
                        );
                    } else {
                        validate_primitive_contract(PrimitiveContractCheck {
                            node_name: name,
                            intrinsic_id: &intrinsic,
                            exec: &definition.exec,
                            inputs: &definition.inputs,
                            outputs: &definition.outputs,
                            type_params: &type_params,
                            type_constraints: &definition.type_constraints,
                            effects: &definition.effects,
                            registry,
                            issues: &mut definition.issues,
                        });
                    }
                    definition.intrinsic = Some(intrinsic);
                }
                None => add_issue(
                    &mut definition.issues,
                    IssueSeverity::Error,
                    "invalid-intrinsic",
                    format!("{node_context}.intrinsic must be a non-empty string"),
                ),
            }
        }
        validate_dynamic_pin_policy(
            &[
                ("inputs", definition.inputs.as_slice()),
                ("outputs", definition.outputs.as_slice()),
            ],
            &definition.type_params,
            registry,
            false,
            "primitive nodes cannot use dynamic pins",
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
    validate_dynamic_pin_policy(
        &[
            ("inputs", definition.inputs.as_slice()),
            ("outputs", definition.outputs.as_slice()),
        ],
        &definition.type_params,
        registry,
        false,
        "graph nodes cannot use dynamic pins",
        &mut definition.issues,
    );
    definition
}
