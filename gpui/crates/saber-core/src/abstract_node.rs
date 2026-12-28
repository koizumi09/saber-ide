//! Abstract-node contract handling: catalog metadata updates, validation, and
//! stub regeneration for graph/Python/Rust nodes marked `"abstract": true`.

use crate::catalog::{
    is_absolute_path, normalize_error_pin_type, normalize_relative_path, resolve_relative,
    validate_invocation_for_node,
};
use crate::graph_node::{GraphNodeInput, GraphNodeMode, generate_abstract_graph_stub};
use crate::model::{ExecSpec, NodeDefinition, NodeInvocation, NodeKind};
use crate::scaffold::{
    CreateBaseNodeInput, PinInput, canonical_mock_type, generate_base_script_stub,
    is_language_keyword, is_node_identifier, parse_mock_text, resolve_abstract_mock,
    validate_mock_value, validate_pin_type_for_node_context,
};
use serde_json::{Map, Value, json};

#[derive(Clone, Debug, PartialEq)]
pub struct AbstractContract {
    pub comment: String,
    pub exec_in: u8,
    pub exec_out: u8,
    pub inputs: Vec<PinInput>,
    pub outputs: Vec<PinInput>,
    pub error_enabled: bool,
    pub error_name: String,
    pub error_type: String,
}

pub fn contract_from_definition(definition: &NodeDefinition) -> AbstractContract {
    AbstractContract {
        comment: definition.comment.clone().unwrap_or_default(),
        exec_in: definition.exec.exec_in as u8,
        exec_out: definition.exec.exec_out as u8,
        inputs: definition
            .inputs
            .iter()
            .map(|pin| PinInput {
                name: pin.name.clone(),
                data_type: pin.data_type.clone(),
                mock: None,
                value_class: pin.value_class.clone(),
            })
            .collect(),
        outputs: definition
            .outputs
            .iter()
            .map(|pin| PinInput {
                name: pin.name.clone(),
                data_type: pin.data_type.clone(),
                mock: pin.mock.clone(),
                value_class: pin.value_class.clone(),
            })
            .collect(),
        error_enabled: definition.error.is_some(),
        error_name: definition
            .error
            .as_ref()
            .map(|pin| pin.name.clone())
            .unwrap_or_else(|| "error".into()),
        error_type: definition
            .error
            .as_ref()
            .map(|pin| {
                normalize_error_pin_type(&pin.data_type).unwrap_or_else(|_| "Error".to_string())
            })
            .unwrap_or_else(|| "Error".into()),
    }
}

pub fn resolve_contract_mocks(contract: &mut AbstractContract) -> Result<(), String> {
    for pin in &mut contract.outputs {
        if pin.mock.is_none() {
            pin.mock = Some(resolve_abstract_mock(&pin.data_type, None)?);
        }
    }
    Ok(())
}

pub fn validate_abstract_contract(
    definition: &NodeDefinition,
    contract: &AbstractContract,
) -> Vec<String> {
    let mut errors = Vec::new();
    if let Err(error) = crate::catalog::validate_abstract_for_kind(definition.kind, true) {
        errors.push(error);
    }
    if contract.exec_in > 1 {
        errors.push("Exec input count must be 0 or 1.".into());
    }
    if contract.exec_out > 1 {
        errors.push("Exec output count must be 0 or 1.".into());
    }
    let exec = ExecSpec {
        exec_in: contract.exec_in as usize,
        exec_out: contract.exec_out as usize,
    };
    if let Err(error) =
        validate_invocation_for_node(definition.invocation, definition.kind, true, exec)
    {
        errors.push(format!("Invocation: {error}"));
    }
    if definition.kind == NodeKind::Graph {
        let control = contract.exec_in == 1 && contract.exec_out == 1;
        let pure = contract.exec_in == 0 && contract.exec_out == 0;
        if !control && !pure {
            errors.push("Graph nodes must have exec in/out of 0/0 (pure) or 1/1 (control).".into());
        }
        if pure && contract.outputs.is_empty() {
            errors.push("Pure graph nodes require at least one output.".into());
        }
        if contract.error_enabled && !control {
            errors.push("Error pins are only available for control graph nodes.".into());
        }
    } else {
        let label = if definition.language.as_deref() == Some("rust") {
            "Rust"
        } else {
            "Python"
        };
        let language = definition.language.as_deref().unwrap_or("python");
        let mut input_names = std::collections::HashSet::new();
        for (index, pin) in contract.inputs.iter().enumerate() {
            let prefix = format!("Input {}", index + 1);
            let name = pin.name.trim();
            if name.is_empty() {
                errors.push(format!("{prefix} name is required."));
            } else if !is_node_identifier(name) {
                errors.push(format!(
                    "{prefix} name '{name}' must be a valid {label} identifier."
                ));
            } else if is_language_keyword(language, name) {
                errors.push(format!("{prefix} name '{name}' is a {label} keyword."));
            } else if !input_names.insert(name.to_string()) {
                errors.push(format!("{prefix} name '{name}' is duplicated."));
            }
            let data_type = pin.data_type.trim();
            if data_type.is_empty() {
                errors.push(format!("{prefix} type is required."));
            } else if let Some(error) = validate_pin_type_for_node_context(
                definition.language.as_deref(),
                true,
                data_type,
                &definition.type_params,
                &definition.types,
            ) {
                errors.push(format!("{prefix} type: {error}"));
            }
        }
    }
    if definition.kind == NodeKind::Graph {
        let mut input_names = std::collections::HashSet::new();
        for (index, pin) in contract.inputs.iter().enumerate() {
            let prefix = format!("Input {}", index + 1);
            let name = pin.name.trim();
            if name.is_empty() {
                errors.push(format!("{prefix} name is required."));
            } else if !input_names.insert(name.to_string()) {
                errors.push(format!("{prefix} name '{name}' is duplicated."));
            }
            let data_type = pin.data_type.trim();
            if data_type.is_empty() {
                errors.push(format!("{prefix} type is required."));
            } else if let Some(error) = validate_pin_type_for_node_context(
                None,
                true,
                data_type,
                &definition.type_params,
                &definition.types,
            ) {
                errors.push(format!("{prefix} type: {error}"));
            }
        }
    }
    let mut output_names = std::collections::HashSet::new();
    for (index, pin) in contract.outputs.iter().enumerate() {
        let prefix = format!("Output {}", index + 1);
        let name = pin.name.trim();
        if name.is_empty() {
            errors.push(format!("{prefix} name is required."));
        } else if !output_names.insert(name.to_string()) {
            errors.push(format!("{prefix} name '{name}' is duplicated."));
        }
        let data_type = pin.data_type.trim();
        if data_type.is_empty() {
            errors.push(format!("{prefix} type is required."));
        } else if let Some(error) = validate_pin_type_for_node_context(
            definition.language.as_deref(),
            true,
            data_type,
            &definition.type_params,
            &definition.types,
        ) {
            errors.push(format!("{prefix} type: {error}"));
        }
        if let Some(mock) = pin.mock.as_ref() {
            if data_type.is_empty() {
                errors.push(format!("{prefix}: mock requires a type."));
            } else if let Err(error) = validate_mock_value(data_type, mock) {
                errors.push(format!("{prefix}: {error}"));
            }
        } else if !data_type.is_empty() {
            if let Err(error) = canonical_mock_type(data_type) {
                errors.push(format!("{prefix} needs a mock value: {error}"));
            } else if let Err(error) = resolve_abstract_mock(data_type, None) {
                errors.push(format!("{prefix} needs a mock value: {error}"));
            }
        }
    }
    if contract.error_enabled {
        if contract.error_name.trim().is_empty() {
            errors.push("Error pin name is required.".into());
        }
        if contract.error_type.trim().is_empty() {
            errors.push("Error pin type is required.".into());
        } else if let Err(message) = normalize_error_pin_type(&contract.error_type) {
            errors.push(format!("Error pin type: {message}"));
        }
        if !contract.error_name.trim().is_empty()
            && output_names.contains(contract.error_name.trim())
        {
            errors.push(format!(
                "Error pin name '{}' conflicts with an output pin name.",
                contract.error_name.trim()
            ));
        }
        if definition.kind != NodeKind::Graph && contract.exec_in == 0 && contract.exec_out == 0 {
            errors.push("Error pins require at least one normal exec pin.".into());
        }
    }
    errors
}

fn pin_metadata(pin: &PinInput, include_mock: bool, existing_pin: Option<&Value>) -> Value {
    let mut object = Map::new();
    object.insert("name".into(), json!(pin.name.trim()));
    object.insert("type".into(), json!(pin.data_type.trim()));
    if include_mock && let Some(mock) = &pin.mock {
        object.insert("mock".into(), mock.clone());
    }
    if let Some(value_class) = existing_pin
        .and_then(Value::as_object)
        .and_then(|pin| pin.get("valueClass"))
    {
        object.insert("valueClass".into(), value_class.clone());
    }
    Value::Object(object)
}

fn existing_pin<'a>(existing: &'a Map<String, Value>, side: &str, name: &str) -> Option<&'a Value> {
    existing
        .get(side)
        .and_then(Value::as_array)
        .and_then(|pins| {
            pins.iter()
                .find(|pin| pin.get("name").and_then(Value::as_str) == Some(name.trim()))
        })
}

/// Apply an abstract contract to an existing `.saber` node entry, preserving
/// implementation-specific metadata (kind, language, script/graph paths, files).
pub fn apply_contract_to_metadata(
    existing_metadata: &Value,
    definition: &NodeDefinition,
    contract: &AbstractContract,
) -> Result<Value, String> {
    let Some(existing) = existing_metadata.as_object() else {
        return Err("Existing catalog node entry must be an object.".into());
    };
    let mut metadata = existing.clone();
    metadata.insert("abstract".into(), json!(true));
    let comment = contract.comment.trim();
    if comment.is_empty() {
        metadata.remove("comment");
    } else {
        metadata.insert("comment".into(), json!(comment));
    }
    metadata.insert(
        "exec".into(),
        json!({ "in": contract.exec_in, "out": contract.exec_out }),
    );
    metadata.insert(
        "inputs".into(),
        Value::Array(
            contract
                .inputs
                .iter()
                .map(|pin| pin_metadata(pin, false, existing_pin(existing, "inputs", &pin.name)))
                .collect(),
        ),
    );
    metadata.insert(
        "outputs".into(),
        Value::Array(
            contract
                .outputs
                .iter()
                .map(|pin| pin_metadata(pin, true, existing_pin(existing, "outputs", &pin.name)))
                .collect(),
        ),
    );
    if contract.error_enabled
        && (definition.kind != NodeKind::Graph || (contract.exec_in == 1 && contract.exec_out == 1))
    {
        let error_type = normalize_error_pin_type(&contract.error_type)
            .map_err(|error| format!("Error pin type: {error}"))?;
        let mut error = Map::new();
        error.insert("name".into(), json!(contract.error_name.trim()));
        error.insert("type".into(), json!(error_type));
        if let Some(value_class) = existing
            .get("error")
            .and_then(|error| error.get("valueClass"))
        {
            error.insert("valueClass".into(), value_class.clone());
        }
        metadata.insert("error".into(), Value::Object(error));
    } else {
        metadata.remove("error");
    }
    Ok(Value::Object(metadata))
}

/// Replace an existing node entry in catalog JSON text.
pub fn update_catalog_node_entry(
    existing_text: &str,
    node_name: &str,
    metadata: &Value,
) -> Result<String, String> {
    let parsed: Value = serde_json::from_str(existing_text)
        .map_err(|error| format!("Existing catalog is not valid JSON: {error}"))?;
    let Some(catalog) = parsed.as_object() else {
        return Err("Existing catalog must be a JSON object.".into());
    };
    let Some(nodes) = catalog.get("nodes").and_then(Value::as_object) else {
        return Err("Existing catalog.nodes must be an object.".into());
    };
    if !nodes.contains_key(node_name) {
        return Err(format!("Node '{node_name}' was not found in the catalog."));
    }
    let mut updated = catalog.clone();
    let mut updated_nodes = nodes.clone();
    updated_nodes.insert(node_name.to_string(), metadata.clone());
    updated.insert("nodes".into(), Value::Object(updated_nodes));
    Ok(format!(
        "{}\n",
        serde_json::to_string_pretty(&Value::Object(updated)).unwrap_or_default()
    ))
}

/// Rename a node entry key in catalog JSON text, preserving its metadata.
pub fn rename_catalog_node_entry(
    existing_text: &str,
    old_name: &str,
    new_name: &str,
) -> Result<String, String> {
    let new_name = new_name.trim();
    if new_name.is_empty() {
        return Err("Node name is required.".into());
    }
    if old_name == new_name {
        return Ok(existing_text.to_string());
    }
    let parsed: Value = serde_json::from_str(existing_text)
        .map_err(|error| format!("Existing catalog is not valid JSON: {error}"))?;
    let Some(catalog) = parsed.as_object() else {
        return Err("Existing catalog must be a JSON object.".into());
    };
    let Some(nodes) = catalog.get("nodes").and_then(Value::as_object) else {
        return Err("Existing catalog.nodes must be an object.".into());
    };
    let Some(metadata) = nodes.get(old_name) else {
        return Err(format!("Node '{old_name}' was not found in the catalog."));
    };
    if nodes.contains_key(new_name) {
        return Err(format!(
            "A node named '{new_name}' already exists in the catalog."
        ));
    }
    let mut updated = catalog.clone();
    // Rebuild the nodes map in document order so a rename keeps the node's
    // position instead of moving the renamed key to the end.
    let mut updated_nodes = Map::new();
    for (key, value) in nodes {
        if key == old_name {
            updated_nodes.insert(new_name.to_string(), metadata.clone());
        } else {
            updated_nodes.insert(key.clone(), value.clone());
        }
    }
    updated.insert("nodes".into(), Value::Object(updated_nodes));
    Ok(format!(
        "{}\n",
        serde_json::to_string_pretty(&Value::Object(updated)).unwrap_or_default()
    ))
}

/// Set or clear the abstract tag on an existing catalog node entry.
pub fn set_abstract_flag_in_metadata(existing_metadata: &Value, abstract_node: bool) -> Value {
    let mut metadata = existing_metadata.as_object().cloned().unwrap_or_default();
    if abstract_node {
        metadata.insert("abstract".into(), json!(true));
    } else {
        metadata.remove("abstract");
    }
    Value::Object(metadata)
}

pub fn contract_pin_input_from_text(
    name: &str,
    data_type: &str,
    mock_text: &str,
) -> Result<PinInput, String> {
    Ok(PinInput {
        name: name.trim().to_string(),
        data_type: data_type.trim().to_string(),
        mock: parse_mock_text(mock_text)?,
        value_class: None,
    })
}

/// Default generated implementation files for the abstract node's current
/// contract, used both for regeneration and for detecting unmodified stubs.
pub fn default_abstract_stub_files(
    definition: &NodeDefinition,
) -> Result<Vec<(String, String)>, String> {
    let contract = contract_from_definition(definition);
    regenerate_abstract_stub_files(definition, &contract)
}

/// Remove a node entry from catalog JSON text, preserving remaining order.
pub fn remove_catalog_node_entry(existing_text: &str, node_name: &str) -> Result<String, String> {
    let parsed: Value = serde_json::from_str(existing_text)
        .map_err(|error| format!("Existing catalog is not valid JSON: {error}"))?;
    let Some(catalog) = parsed.as_object() else {
        return Err("Existing catalog must be a JSON object.".into());
    };
    let Some(nodes) = catalog.get("nodes").and_then(Value::as_object) else {
        return Err("Existing catalog.nodes must be an object.".into());
    };
    if !nodes.contains_key(node_name) {
        return Err(format!("Node '{node_name}' was not found in the catalog."));
    }
    let mut updated = catalog.clone();
    let mut updated_nodes = nodes.clone();
    updated_nodes.remove(node_name);
    updated.insert("nodes".into(), Value::Object(updated_nodes));
    Ok(format!(
        "{}\n",
        serde_json::to_string_pretty(&Value::Object(updated)).unwrap_or_default()
    ))
}

/// Build the replacement file contents for an abstract node stub.
/// Returns `(relative_path, content)` pairs. Existing script/graph implementation
/// files are rewritten from the contract.
pub fn regenerate_abstract_stub_files(
    definition: &NodeDefinition,
    contract: &AbstractContract,
) -> Result<Vec<(String, String)>, String> {
    if matches!(definition.kind, NodeKind::Primitive | NodeKind::Builtin) {
        return Err(format!(
            "Node '{}' has a fixed contract and cannot be converted to an abstract node.",
            definition.name
        ));
    }
    let mut contract = contract.clone();
    resolve_contract_mocks(&mut contract)?;
    if definition.kind == NodeKind::Graph {
        let graph_path = definition
            .graph
            .clone()
            .ok_or_else(|| format!("graph node '{}' has no graph file", definition.name))?;
        let mode = match (contract.exec_in, contract.exec_out) {
            (1, 1) => GraphNodeMode::Control,
            (0, 0) => GraphNodeMode::Pure,
            _ => {
                return Err(
                    "Graph nodes must have exec in/out of 0/0 (pure) or 1/1 (control).".into(),
                );
            }
        };
        let input = GraphNodeInput {
            name: definition.name.clone(),
            mode,
            inputs: contract.inputs.clone(),
            outputs: contract.outputs.clone(),
            error_enabled: contract.error_enabled && mode == GraphNodeMode::Control,
            error_name: contract.error_name.clone(),
            error_type: contract.error_type.clone(),
            is_abstract: true,
            comment: contract.comment.clone(),
        };
        let (graph_content, vars_content) = generate_abstract_graph_stub(&graph_path, &input)?;
        let vars_path = format!(
            "{}.vars",
            graph_path
                .strip_suffix(".excalidraw")
                .unwrap_or(&graph_path)
        );
        return Ok(vec![(graph_path, graph_content), (vars_path, vars_content)]);
    }
    let script_path = definition
        .script
        .clone()
        .ok_or_else(|| format!("script node '{}' has no script file", definition.name))?;
    let language = definition
        .language
        .clone()
        .unwrap_or_else(|| "python".into());
    let input = CreateBaseNodeInput {
        name: definition.script_function_name().to_string(),
        language: language.clone(),
        script_file: script_path.clone(),
        language_version: definition.language_version.clone().unwrap_or_else(|| {
            if language == "rust" {
                "1.85".into()
            } else {
                "3.14".into()
            }
        }),
        exec_in: contract.exec_in,
        exec_out: contract.exec_out,
        inputs: contract.inputs.clone(),
        outputs: contract.outputs.clone(),
        error_enabled: contract.error_enabled,
        error_name: contract.error_name.clone(),
        error_type: contract.error_type.clone(),
        is_abstract: true,
        comment: contract.comment.clone(),
        invocation: NodeInvocation::Stateless,
    };
    let content = generate_base_script_stub(&input);
    Ok(vec![(script_path, content)])
}

pub fn implementation_language(definition: &NodeDefinition) -> &str {
    if definition.kind == NodeKind::Graph {
        "graph"
    } else {
        definition.language.as_deref().unwrap_or("python")
    }
}

pub fn implementation_path(definition: &NodeDefinition) -> Option<&str> {
    if definition.kind == NodeKind::Graph {
        definition.graph.as_deref()
    } else {
        definition.script.as_deref()
    }
}

pub fn target_definition(
    definition: &NodeDefinition,
    target_language: &str,
    target_version: &str,
    target_file: &str,
) -> Result<NodeDefinition, String> {
    let language = target_language.trim();
    let target_file = target_file.trim();
    if matches!(definition.kind, NodeKind::Primitive | NodeKind::Builtin) {
        return Err(format!(
            "Node '{}' has a fixed contract and cannot be converted to an abstract node.",
            definition.name
        ));
    }
    let mut target = definition.clone();
    target.abstract_node = true;
    match language {
        "graph" => {
            target.kind = NodeKind::Graph;
            target.function = None;
            target.language = None;
            target.language_version = None;
            target.script = None;
            target.files.clear();
            target.graph = Some(normalize_relative_path(&resolve_relative(
                &definition.directory,
                target_file,
            )));
        }
        "python" | "rust" => {
            target.kind = NodeKind::Script;
            target.language = Some(language.to_string());
            target.language_version = Some(target_version.trim().to_string());
            target.graph = None;
            target.script = Some(normalize_relative_path(&resolve_relative(
                &definition.directory,
                target_file,
            )));
        }
        other => {
            return Err(format!(
                "Unsupported node language '{other}' (expected graph, python, or rust)."
            ));
        }
    }
    Ok(target)
}

pub fn validate_abstract_language_target(
    project: &crate::model::ProjectModel,
    definition: &NodeDefinition,
    target_language: &str,
    target_version: &str,
    target_file: &str,
    contract: &AbstractContract,
) -> Vec<String> {
    let mut errors = Vec::new();
    if matches!(definition.kind, NodeKind::Primitive | NodeKind::Builtin) {
        errors.push(format!(
            "Node '{}' has a fixed contract and cannot be converted to an abstract node.",
            definition.name
        ));
        return errors;
    }
    let target_language = target_language.trim();
    let target_file = target_file.trim();
    let extension = match target_language {
        "graph" => ".excalidraw",
        "python" => ".py",
        "rust" => ".rs",
        other => {
            errors.push(format!(
                "Unsupported node language '{other}' (expected graph, python, or rust)."
            ));
            ""
        }
    };
    if !target_language.is_empty() && target_language != "graph" && target_version.trim().is_empty()
    {
        errors.push("Language version is required.".into());
    }
    if target_file.is_empty() {
        errors.push("Implementation file name is required.".into());
    } else if is_absolute_path(target_file) {
        errors.push("Implementation file must be a relative path inside the project.".into());
    } else {
        if !extension.is_empty() && !target_file.ends_with(extension) {
            errors.push(format!(
                "Implementation file must end with '{extension}' for {target_language}."
            ));
        }
        let full_path =
            normalize_relative_path(&resolve_relative(&definition.directory, target_file));
        let target_dir = crate::catalog::parent_directory(&full_path);
        if full_path == ".." || full_path.starts_with("../") {
            errors.push("Implementation file must stay inside the project root.".into());
        } else if !target_dir.is_empty()
            && !project.entries.iter().any(|entry| {
                entry.kind == crate::model::FileKind::Dir && entry.relative_path == target_dir
            })
            && !project.entries.iter().any(|entry| {
                entry.kind == crate::model::FileKind::File && {
                    let parent = crate::catalog::parent_directory(&entry.relative_path);
                    parent == target_dir
                }
            })
        {
            errors.push(format!(
                "Target directory '{target_dir}' does not exist in the project."
            ));
        }
        let same_implementation = target_language == implementation_language(definition)
            && implementation_path(definition) == Some(full_path.as_str());
        if !same_implementation {
            if project.entries.iter().any(|entry| {
                entry.kind == crate::model::FileKind::File && entry.relative_path == full_path
            }) {
                errors.push(format!(
                    "Target file '{full_path}' already exists in the project."
                ));
            }
            if target_language == "graph" {
                let base = full_path
                    .strip_suffix(".excalidraw")
                    .unwrap_or(full_path.as_str());
                for suffix in [".vars", ".signals"] {
                    let sidecar = format!("{base}{suffix}");
                    if project.entries.iter().any(|entry| {
                        entry.kind == crate::model::FileKind::File && entry.relative_path == sidecar
                    }) {
                        errors.push(format!(
                            "Target graph sidecar '{sidecar}' already exists in the project."
                        ));
                    }
                }
            }
        }
    }
    if errors.is_empty() {
        if let Ok(target) =
            target_definition(definition, target_language, target_version, target_file)
        {
            errors.extend(validate_abstract_contract(&target, contract));
        }
    } else if let Ok(target) = target_definition(
        definition,
        target_language,
        target_version,
        if target_file.is_empty() {
            "placeholder"
        } else {
            target_file
        },
    ) {
        // Still surface pin/mock/language errors while the path is being fixed.
        errors.extend(validate_abstract_contract(&target, contract));
    }
    errors
}

/// Build updated catalog metadata for an abstract node, optionally switching
/// implementation kind/language and target file.
pub fn abstract_target_metadata(
    existing_metadata: &Value,
    definition: &NodeDefinition,
    target_language: &str,
    target_version: &str,
    target_file: &str,
    contract: &AbstractContract,
) -> Result<Value, String> {
    let target = target_definition(definition, target_language, target_version, target_file)?;
    if target.invocation == NodeInvocation::Persistent {
        return Err("Persistent invocation is not allowed on abstract nodes.".into());
    }
    let Some(existing) = existing_metadata.as_object() else {
        return Err("Existing catalog node entry must be an object.".into());
    };
    let mut metadata = existing.clone();
    metadata.remove("kind");
    metadata.remove("graph");
    metadata.remove("script");
    metadata.remove("language");
    metadata.remove("languageVersion");
    match target.kind {
        NodeKind::Graph => {
            metadata.remove("files");
            metadata.insert("kind".into(), json!("graph"));
            metadata.insert("graph".into(), json!(target_file.trim()));
        }
        NodeKind::Script => {
            metadata.insert("kind".into(), json!("script"));
            metadata.insert(
                "language".into(),
                json!(target.language.clone().unwrap_or_default()),
            );
            metadata.insert(
                "languageVersion".into(),
                json!(target.language_version.clone().unwrap_or_default()),
            );
            metadata.insert("script".into(), json!(target_file.trim()));
        }
        NodeKind::Builtin => return Err("Cannot convert a builtin into an abstract node.".into()),
        NodeKind::Primitive => {
            return Err("Cannot convert a primitive node into an abstract node.".into());
        }
    }
    apply_contract_to_metadata(&Value::Object(metadata), &target, contract)
}

/// Generate the implementation files for an abstract node target.
pub fn abstract_target_files(
    definition: &NodeDefinition,
    target_language: &str,
    target_version: &str,
    target_file: &str,
    contract: &AbstractContract,
) -> Result<Vec<(String, String)>, String> {
    let target = target_definition(definition, target_language, target_version, target_file)?;
    if target.invocation == NodeInvocation::Persistent {
        return Err("Persistent invocation is not allowed on abstract nodes.".into());
    }
    regenerate_abstract_stub_files(&target, contract)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::load_project_model;
    use crate::excalidraw::import_excalidraw_graph;
    use crate::graph_node::{GraphNodeInput, GraphNodeMode, prepare_new_graph_node};
    use crate::graph_vars::parse_graph_vars_detailed;
    use crate::model::{FileEntry, FileKind, ProjectModel, WorkspaceFiles};
    use crate::scaffold::{CreateBaseNodeInput, PinInput, prepare_base_node};

    fn project(entries: &[(&str, FileKind)]) -> ProjectModel {
        ProjectModel {
            root: "/project".into(),
            entries: entries
                .iter()
                .map(|(path, kind)| FileEntry {
                    relative_path: path.to_string(),
                    name: path.rsplit('/').next().unwrap_or(path).to_string(),
                    kind: *kind,
                })
                .collect(),
            ..ProjectModel::default()
        }
    }

    fn script_contract(language: &str) -> CreateBaseNodeInput {
        CreateBaseNodeInput {
            name: "placeholder".into(),
            language: language.into(),
            script_file: if language == "rust" {
                "placeholder.rs".into()
            } else {
                "placeholder.py".into()
            },
            language_version: if language == "rust" { "1.85" } else { "3.14" }.into(),
            exec_in: 1,
            exec_out: 1,
            inputs: vec![PinInput {
                name: "x".into(),
                data_type: "int".into(),
                mock: None,
                value_class: None,
            }],
            outputs: vec![PinInput {
                name: "result".into(),
                data_type: "int".into(),
                mock: Some(json!(42)),
                value_class: None,
            }],
            error_enabled: false,
            error_name: "error".into(),
            error_type: "Error".into(),
            is_abstract: true,
            comment: "TODO implement".into(),
            invocation: NodeInvocation::Stateless,
        }
    }

    #[test]
    fn abstract_script_stubs_return_mocks_and_preserve_metadata() {
        let model = project(&[("scripts", FileKind::Dir)]);
        for language in ["python", "rust"] {
            let contract = script_contract(language);
            let prepared = prepare_base_node(&model, "scripts", &contract, None, None).unwrap();
            let catalog: Value = serde_json::from_str(&prepared.catalog_content.unwrap()).unwrap();
            let entry = &catalog["nodes"]["placeholder"];
            assert_eq!(entry["abstract"], true);
            assert_eq!(entry["comment"], "TODO implement");
            assert_eq!(entry["outputs"][0]["mock"], 42);
            if language == "python" {
                assert!(
                    prepared
                        .script_content
                        .contains("def placeholder(x: int) -> int:")
                );
                assert!(prepared.script_content.contains("return 42"));
            } else {
                assert!(
                    prepared
                        .script_content
                        .contains("pub fn placeholder(x: i64) -> i64")
                );
                assert!(prepared.script_content.contains("42i64"));
            }
        }
    }

    #[test]
    fn abstract_graph_stub_is_runnable_shape_and_uses_vars_mocks() {
        let model = project(&[("graphs", FileKind::Dir), ("graphs/.saber", FileKind::File)]);
        let input = GraphNodeInput {
            name: "placeholder".into(),
            mode: GraphNodeMode::Control,
            inputs: vec![PinInput {
                name: "x".into(),
                data_type: "int".into(),
                mock: None,
                value_class: None,
            }],
            outputs: vec![PinInput {
                name: "result".into(),
                data_type: "int".into(),
                mock: Some(json!(7)),
                value_class: None,
            }],
            error_enabled: false,
            error_name: "error".into(),
            error_type: "Error".into(),
            is_abstract: true,
            comment: "TODO".into(),
        };
        let prepared =
            prepare_new_graph_node(&model, "graphs", "placeholder.excalidraw", &input, None)
                .unwrap();
        assert_eq!(
            prepared.vars_path.as_deref(),
            Some("graphs/placeholder.vars")
        );
        let vars = parse_graph_vars_detailed(prepared.vars_content.as_deref());
        assert!(vars.issues.is_empty());
        assert_eq!(vars.variables.len(), 1);
        assert_eq!(vars.variables[0].name, "result");
        assert_eq!(vars.variables[0].initial_value, Some(json!(7)));

        let catalog: Value = serde_json::from_str(&prepared.catalog_content).unwrap();
        let entry = &catalog["nodes"]["placeholder"];
        assert_eq!(entry["abstract"], true);
        assert_eq!(entry["outputs"][0]["mock"], 7);

        // Ensure the generated Excalidraw document imports with matching pins.
        let workspace = WorkspaceFiles {
            root: "/project".into(),
            entries: model.entries.clone(),
        };
        let catalog_text = serde_json::to_string(&catalog).unwrap();
        let project = load_project_model(&workspace, |path| match path {
            ".saber" => Ok(catalog_text.clone()),
            _ => Err("missing".into()),
        });
        let raw: Value = serde_json::from_str(&prepared.graph_content).unwrap();
        let imported = import_excalidraw_graph(&raw, Some(&project), &[], &vars.variables);
        assert!(
            imported.diagnostics.is_empty(),
            "{:?}",
            imported.diagnostics
        );
        assert_eq!(imported.graph.nodes.len(), 3);
        assert_eq!(imported.graph.wires.len(), 2);
    }

    #[test]
    fn catalog_preserves_abstract_comment_and_output_mock_and_rejects_invalid() {
        let catalog_text = r#"{
          "nodes": {
            "placeholder": {
              "language": "python",
              "languageVersion": "3.14",
              "script": "placeholder.py",
              "abstract": true,
              "comment": "  TODO  ",
              "exec": {"in": 1, "out": 1},
              "inputs": [{"name": "x", "type": "int"}],
              "outputs": [{"name": "result", "type": "int", "mock": 42}]
            }
          }
        }"#;
        let workspace = WorkspaceFiles {
            root: "/project".into(),
            entries: vec![
                FileEntry {
                    relative_path: ".saber".into(),
                    name: ".saber".into(),
                    kind: FileKind::File,
                },
                FileEntry {
                    relative_path: "placeholder.py".into(),
                    name: "placeholder.py".into(),
                    kind: FileKind::File,
                },
            ],
        };
        let model = load_project_model(&workspace, |_| Ok(catalog_text.to_string()));
        assert!(
            model.catalog_issues.is_empty(),
            "{:?}",
            model.catalog_issues
        );
        assert!(
            model.nodes[0].issues.is_empty(),
            "{:?}",
            model.nodes[0].issues
        );
        let definition = &model.nodes[0];
        assert!(definition.abstract_node);
        assert_eq!(definition.comment.as_deref(), Some("TODO"));
        assert_eq!(definition.outputs[0].mock, Some(json!(42)));

        let bad = catalog_text.replace("\"abstract\": true,", "");
        let model = load_project_model(&workspace, |_| Ok(bad.clone()));
        assert!(
            model.nodes[0].issues.iter().any(|issue| issue
                .message
                .contains("mocks are only allowed on abstract nodes")),
            "{:?}",
            model.nodes[0].issues
        );
    }

    #[test]
    fn metadata_contract_updates_and_regenerates_stub() {
        let model = project(&[("scripts", FileKind::Dir)]);
        let contract = script_contract("python");
        let prepared = prepare_base_node(&model, "scripts", &contract, None, None).unwrap();
        let catalog_text = prepared.catalog_content.unwrap();
        let parsed: Value = serde_json::from_str(&catalog_text).unwrap();
        let metadata = &parsed["nodes"]["placeholder"];
        let definition = NodeDefinition {
            name: "placeholder".into(),
            display_name: None,
            function: None,
            kind: NodeKind::Script,
            abstract_node: true,
            comment: Some("TODO implement".into()),
            language: Some("python".into()),
            language_version: Some("3.14".into()),
            script: Some("scripts/placeholder.py".into()),
            files: Vec::new(),
            graph: None,
            exec: crate::model::ExecSpec {
                exec_in: 1,
                exec_out: 1,
            },
            inputs: vec![crate::model::PinSpec::new("x", "int")],
            outputs: vec![crate::model::PinSpec {
                name: "result".into(),
                data_type: "int".into(),
                has_default: None,
                default: None,
                mock: Some(json!(42)),
                value_class: None,
            }],
            error: None,
            intrinsic: None,
            type_params: Vec::new(),
            effects: Vec::new(),
            invocation: crate::model::NodeInvocation::Stateless,
            type_constraints: std::collections::BTreeMap::new(),
            types: Vec::new(),
            catalog_path: Some("scripts/.saber".into()),
            fragment_path: None,
            directory: "scripts".into(),
            issues: Vec::new(),
        };
        let mut updated = contract_from_definition(&definition);
        updated.comment = "Updated".into();
        updated.outputs[0].mock = Some(json!(99));
        assert!(validate_abstract_contract(&definition, &updated).is_empty());
        let new_metadata = apply_contract_to_metadata(metadata, &definition, &updated).unwrap();
        assert_eq!(new_metadata["comment"], "Updated");
        assert_eq!(new_metadata["outputs"][0]["mock"], 99);
        let text = update_catalog_node_entry(&catalog_text, "placeholder", &new_metadata).unwrap();
        assert!(text.contains("\"mock\": 99"));
        let files = regenerate_abstract_stub_files(&definition, &updated).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].0, "scripts/placeholder.py");
        assert!(files[0].1.contains("return 99"));
    }

    #[test]
    fn renames_catalog_node_entry_preserving_metadata_and_order() {
        let original = r#"{
  "nodes": {
    "alpha": { "kind": "graph", "graph": "alpha.excalidraw" },
    "beta": { "kind": "script", "language": "python" }
  }
}"#;
        let renamed = rename_catalog_node_entry(original, "alpha", "gamma").unwrap();
        let parsed: Value = serde_json::from_str(&renamed).unwrap();
        let nodes = parsed["nodes"].as_object().unwrap();
        assert!(!nodes.contains_key("alpha"));
        assert_eq!(nodes["gamma"]["graph"], "alpha.excalidraw");
        assert_eq!(nodes["beta"]["language"], "python");
        assert!(rename_catalog_node_entry(original, "alpha", "beta").is_err());
        assert!(rename_catalog_node_entry(original, "missing", "gamma").is_err());
        assert!(rename_catalog_node_entry(original, "alpha", "  ").is_err());
    }
    #[test]
    fn switches_abstract_graph_to_script_and_script_language() {
        let model = project(&[
            ("graphs", FileKind::Dir),
            ("graphs/node_1.excalidraw", FileKind::File),
            ("graphs/node_1.vars", FileKind::File),
        ]);
        let graph_definition = NodeDefinition {
            name: "node_1".into(),
            display_name: None,
            function: None,
            kind: NodeKind::Graph,
            abstract_node: true,
            comment: Some("TODO".into()),
            language: None,
            language_version: None,
            script: None,
            files: Vec::new(),
            graph: Some("graphs/node_1.excalidraw".into()),
            exec: crate::model::ExecSpec {
                exec_in: 1,
                exec_out: 1,
            },
            inputs: vec![crate::model::PinSpec::new("x", "int")],
            outputs: vec![crate::model::PinSpec {
                name: "result".into(),
                data_type: "int".into(),
                has_default: None,
                default: None,
                mock: Some(json!(7)),
                value_class: None,
            }],
            error: None,
            intrinsic: None,
            type_params: Vec::new(),
            effects: Vec::new(),
            invocation: crate::model::NodeInvocation::Stateless,
            type_constraints: std::collections::BTreeMap::new(),
            types: Vec::new(),
            catalog_path: Some("graphs/.saber".into()),
            fragment_path: None,
            directory: "graphs".into(),
            issues: Vec::new(),
        };
        let contract = contract_from_definition(&graph_definition);
        let target = target_definition(&graph_definition, "python", "3.14", "node_1.py").unwrap();
        assert_eq!(target.kind, NodeKind::Script);
        assert_eq!(target.script.as_deref(), Some("graphs/node_1.py"));
        assert_eq!(
            validate_abstract_contract(&target, &contract),
            Vec::<String>::new()
        );
        assert!(
            validate_abstract_language_target(
                &model,
                &graph_definition,
                "python",
                "3.14",
                "node_1.py",
                &contract,
            )
            .is_empty()
        );
        // Existing target files are rejected.
        assert!(
            validate_abstract_language_target(
                &model,
                &graph_definition,
                "graph",
                "",
                "node_1.excalidraw",
                &contract,
            )
            .is_empty()
        );
        let existing_metadata = json!({
            "kind": "graph",
            "graph": "node_1.excalidraw",
            "exec": { "in": 1, "out": 1 },
            "inputs": [{ "name": "x", "type": "int" }],
            "outputs": [{ "name": "result", "type": "int", "mock": 7 }],
            "abstract": true,
            "comment": "TODO"
        });
        let metadata = abstract_target_metadata(
            &existing_metadata,
            &graph_definition,
            "python",
            "3.14",
            "node_1.py",
            &contract,
        )
        .unwrap();
        assert_eq!(metadata["kind"], "script");
        assert_eq!(metadata["language"], "python");
        assert_eq!(metadata["languageVersion"], "3.14");
        assert_eq!(metadata["script"], "node_1.py");
        assert_eq!(metadata["abstract"], true);
        assert_eq!(metadata["outputs"][0]["mock"], 7);
        assert!(metadata.get("graph").is_none());
        let files =
            abstract_target_files(&graph_definition, "python", "3.14", "node_1.py", &contract)
                .unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].0, "graphs/node_1.py");
        assert!(files[0].1.contains("def node_1(x: int) -> int:"));
        assert!(files[0].1.contains("return 7"));

        // The converted Python script can switch to Rust, creating a new file.
        let python_definition = NodeDefinition {
            kind: NodeKind::Script,
            language: Some("python".into()),
            language_version: Some("3.14".into()),
            script: Some("graphs/node_1.py".into()),
            graph: None,
            ..graph_definition.clone()
        };
        let rust_metadata = abstract_target_metadata(
            &metadata,
            &python_definition,
            "rust",
            "1.85",
            "node_1.rs",
            &contract,
        )
        .unwrap();
        assert_eq!(rust_metadata["language"], "rust");
        assert_eq!(rust_metadata["languageVersion"], "1.85");
        assert_eq!(rust_metadata["script"], "node_1.rs");
        assert_eq!(rust_metadata["outputs"][0]["mock"], 7);
        let rust_files =
            abstract_target_files(&python_definition, "rust", "1.85", "node_1.rs", &contract)
                .unwrap();
        assert_eq!(rust_files[0].0, "graphs/node_1.rs");
        assert!(rust_files[0].1.contains("pub fn node_1(x: i64) -> i64"));
        assert!(rust_files[0].1.contains("7i64"));

        // Existing unrelated target paths are rejected.
        let later = project(&[
            ("graphs", FileKind::Dir),
            ("graphs/node_1.excalidraw", FileKind::File),
            ("graphs/node_1.py", FileKind::File),
        ]);
        let errors = validate_abstract_language_target(
            &later,
            &graph_definition,
            "python",
            "3.14",
            "node_1.py",
            &contract,
        );
        assert!(errors.iter().any(|error| error.contains("already exists")));
    }

    #[test]
    fn abstract_error_type_normalization_and_persistent_rejection() {
        let model = project(&[("scripts", FileKind::Dir)]);
        let contract = script_contract("python");
        let prepared = prepare_base_node(&model, "scripts", &contract, None, None).unwrap();
        let catalog: Value = serde_json::from_str(&prepared.catalog_content.unwrap()).unwrap();
        let definition = NodeDefinition {
            name: "placeholder".into(),
            display_name: None,
            function: None,
            kind: NodeKind::Script,
            abstract_node: true,
            comment: Some("TODO implement".into()),
            language: Some("python".into()),
            language_version: Some("3.14".into()),
            script: Some("scripts/placeholder.py".into()),
            files: Vec::new(),
            graph: None,
            exec: crate::model::ExecSpec {
                exec_in: 1,
                exec_out: 1,
            },
            inputs: vec![crate::model::PinSpec::new("x", "int")],
            outputs: vec![crate::model::PinSpec {
                name: "result".into(),
                data_type: "int".into(),
                has_default: None,
                default: None,
                mock: Some(json!(42)),
                value_class: None,
            }],
            error: Some(crate::model::PinSpec::new("error", "string")),
            intrinsic: None,
            type_params: Vec::new(),
            effects: Vec::new(),
            invocation: crate::model::NodeInvocation::Stateless,
            type_constraints: std::collections::BTreeMap::new(),
            types: Vec::new(),
            catalog_path: Some("scripts/.saber".into()),
            fragment_path: None,
            directory: "scripts".into(),
            issues: Vec::new(),
        };
        let mut contract = contract_from_definition(&definition);
        assert_eq!(contract.error_type, "Error");
        contract.error_enabled = true;
        assert!(validate_abstract_contract(&definition, &contract).is_empty());
        let metadata = &catalog["nodes"]["placeholder"];
        let updated = apply_contract_to_metadata(metadata, &definition, &contract).unwrap();
        assert_eq!(updated["error"]["type"], "Error");

        contract.error_type = "int".into();
        let errors = validate_abstract_contract(&definition, &contract).join("\n");
        assert!(errors.contains("Error pin type"), "{errors}");
        assert!(apply_contract_to_metadata(metadata, &definition, &contract).is_err());
        contract.error_type = "string".into();
        let updated = apply_contract_to_metadata(metadata, &definition, &contract).unwrap();
        assert_eq!(updated["error"]["type"], "Error");

        let mut persistent = definition.clone();
        persistent.invocation = crate::model::NodeInvocation::Persistent;
        let errors = validate_abstract_contract(&persistent, &contract).join("\n");
        assert!(
            errors.contains("Invocation") && errors.contains("abstract"),
            "{errors}"
        );
    }

    #[test]
    fn primitive_nodes_cannot_be_converted_to_abstract_targets() {
        let model = project(&[
            ("scripts", FileKind::Dir),
            ("scripts/placeholder.py", FileKind::File),
        ]);
        let existing_metadata = json!({
            "kind": "primitive",
            "intrinsic": "int.add",
            "exec": { "in": 0, "out": 0 },
            "inputs": [{"name": "x", "type": "int"}, {"name": "y", "type": "int"}],
            "outputs": [{"name": "sum", "type": "int"}]
        });
        let mut primitive = NodeDefinition::builtin("add", 0, 0);
        primitive.kind = NodeKind::Primitive;
        primitive.intrinsic = Some("int.add".into());
        primitive.directory = "scripts".into();
        let contract = AbstractContract {
            comment: String::new(),
            exec_in: 0,
            exec_out: 0,
            inputs: vec![
                PinInput {
                    name: "x".into(),
                    data_type: "int".into(),
                    mock: None,
                    value_class: None,
                },
                PinInput {
                    name: "y".into(),
                    data_type: "int".into(),
                    mock: None,
                    value_class: None,
                },
            ],
            outputs: vec![PinInput {
                name: "sum".into(),
                data_type: "int".into(),
                mock: None,
                value_class: None,
            }],
            error_enabled: false,
            error_name: "error".into(),
            error_type: "Error".into(),
        };
        assert!(target_definition(&primitive, "python", "3.14", "placeholder.py").is_err());
        assert!(
            validate_abstract_language_target(
                &model,
                &primitive,
                "python",
                "3.14",
                "placeholder.py",
                &contract,
            )
            .join("\n")
            .contains("fixed contract")
        );
        assert!(
            abstract_target_metadata(
                &existing_metadata,
                &primitive,
                "python",
                "3.14",
                "placeholder.py",
                &contract,
            )
            .is_err()
        );
        assert!(
            abstract_target_files(&primitive, "python", "3.14", "placeholder.py", &contract)
                .is_err()
        );
        // Intrinsic metadata on the source remains untouched (no conversion).
        assert_eq!(existing_metadata["intrinsic"], "int.add");
    }
}
