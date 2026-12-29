//! Graph-node catalog entries: validation, interface extraction, creation,
//! registration, and removal, ported from `src/lib/graphNode.ts`.

use crate::canvas::{
    CanvasGraph, CanvasNode, CanvasNodeKind, CanvasPin, CanvasWire, PinKind, PinSide, WireStyle,
    measure_node,
};
use crate::catalog::{
    basename, builtin_nodes, escapes_root, normalize_error_pin_type, normalize_relative_path,
    parent_directory,
};
use crate::excalidraw::serialize_canvas_graph;
use crate::graph_file::{CreateGraphInput, prepare_new_graph, validate_new_graph_input};
use crate::graph_vars::serialize_graph_vars;
use crate::model::{FileKind, GraphVariableDef, NodeKind, ProjectModel};
use crate::scaffold::{
    PinInput, canonical_mock_type, catalog_path_for_directory, project_type_declarations,
    resolve_abstract_mock, update_catalog_json, validate_mock_value,
    validate_pin_type_for_node_context,
};
use serde_json::{Map, Value, json};

const RESERVED_NODE_NAMES: &[&str] = &["start", "branch", "return", "literal", "fork", "join"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GraphNodeMode {
    Pure,
    Control,
}

impl GraphNodeMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pure => "pure",
            Self::Control => "control",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Pure => "Pure (exec 0/0)",
            Self::Control => "Control (exec 1/1)",
        }
    }

    pub fn exec(self) -> (u8, u8) {
        match self {
            Self::Pure => (0, 0),
            Self::Control => (1, 1),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphNodeInput {
    pub name: String,
    pub mode: GraphNodeMode,
    pub inputs: Vec<PinInput>,
    pub outputs: Vec<PinInput>,
    pub error_enabled: bool,
    pub error_name: String,
    pub error_type: String,
    pub is_abstract: bool,
    pub comment: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphNodeInterface {
    pub inputs: Vec<PinInput>,
    pub outputs: Vec<PinInput>,
    pub has_start: bool,
    pub has_return: bool,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PreparedGraphNode {
    pub node_name: String,
    pub directory: String,
    pub graph_path: String,
    pub catalog_path: String,
    pub metadata: Value,
    pub catalog_content: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PreparedNewGraphNode {
    pub node_name: String,
    pub directory: String,
    pub graph_path: String,
    pub graph_content: String,
    pub vars_path: Option<String>,
    pub vars_content: Option<String>,
    pub catalog_path: String,
    pub metadata: Value,
    pub catalog_content: String,
}

fn normalize_pins(pins: &[PinInput]) -> Vec<PinInput> {
    pins.iter()
        .map(|pin| PinInput {
            name: pin.name.trim().to_string(),
            data_type: pin.data_type.trim().to_string(),
            mock: pin.mock.clone(),
            value_class: pin.value_class.clone(),
            emits_on: None,
        })
        .collect()
}

pub fn extract_graph_node_interface(graph: &CanvasGraph) -> GraphNodeInterface {
    let mut warnings = Vec::new();
    let starts: Vec<_> = graph
        .nodes
        .iter()
        .filter(|node| node.title == "start")
        .collect();
    let returns: Vec<_> = graph
        .nodes
        .iter()
        .filter(|node| node.title == "return")
        .collect();
    if starts.is_empty() {
        warnings.push("No start node found; inputs default to empty.".into());
    }
    if starts.len() > 1 {
        warnings.push("Multiple start nodes found; using the first.".into());
    }
    if returns.is_empty() {
        warnings.push("No return node found; outputs default to empty.".into());
    }
    if returns.len() > 1 {
        warnings.push("Multiple return nodes found; using the first.".into());
    }
    let inputs = starts
        .first()
        .map(|node| {
            let mut pins: Vec<_> = node
                .pins
                .iter()
                .filter(|pin| {
                    pin.kind == crate::canvas::PinKind::Data
                        && pin.side == crate::canvas::PinSide::Output
                })
                .collect();
            pins.sort_by_key(|pin| pin.ordinal);
            pins.into_iter()
                .map(|pin| PinInput {
                    name: pin.label.as_deref().unwrap_or("").trim().to_string(),
                    data_type: pin.data_type.as_deref().unwrap_or("").trim().to_string(),
                    mock: None,
                    value_class: None,
                    emits_on: None,
                })
                .collect()
        })
        .unwrap_or_default();
    let outputs = returns
        .first()
        .map(|node| {
            let mut pins: Vec<_> = node
                .pins
                .iter()
                .filter(|pin| {
                    pin.kind == crate::canvas::PinKind::Data
                        && pin.side == crate::canvas::PinSide::Input
                })
                .collect();
            pins.sort_by_key(|pin| pin.ordinal);
            pins.into_iter()
                .map(|pin| PinInput {
                    name: pin.label.as_deref().unwrap_or("").trim().to_string(),
                    data_type: pin.data_type.as_deref().unwrap_or("").trim().to_string(),
                    mock: None,
                    value_class: None,
                    emits_on: None,
                })
                .collect()
        })
        .unwrap_or_default();
    GraphNodeInterface {
        inputs,
        outputs,
        has_start: !starts.is_empty(),
        has_return: !returns.is_empty(),
        warnings,
    }
}

pub fn graph_node_catalog_directory(graph_path: &str) -> String {
    parent_directory(graph_path)
}

pub fn graph_node_for_path<'a>(
    project: &'a ProjectModel,
    graph_path: &str,
) -> Option<&'a crate::model::NodeDefinition> {
    let normalized = normalize_relative_path(graph_path);
    project.nodes.iter().find(|node| {
        node.kind == NodeKind::Graph
            && node
                .graph
                .as_deref()
                .map(normalize_relative_path)
                .as_deref()
                == Some(normalized.as_str())
    })
}

fn validate_common(
    project: &ProjectModel,
    directory: &str,
    input: &GraphNodeInput,
    exclude_name: Option<&str>,
    errors: &mut Vec<String>,
) {
    if !directory.is_empty()
        && !project
            .entries
            .iter()
            .any(|entry| entry.kind == FileKind::Dir && entry.relative_path == directory)
    {
        errors.push(
            "The selected directory no longer exists in the project. Reload the project.".into(),
        );
    }
    let name = input.name.trim();
    if name.is_empty() {
        errors.push("Node name is required.".into());
    } else if RESERVED_NODE_NAMES.contains(&name) {
        errors.push(format!(
            "Node name '{name}' is reserved for a built-in node."
        ));
    } else if exclude_name != Some(name) && project.nodes.iter().any(|node| node.name == name) {
        errors.push(format!(
            "A node named '{name}' already exists in the project."
        ));
    }

    let catalog_types = project_type_declarations(project);
    let mut input_names = std::collections::HashSet::new();
    for (index, pin) in input.inputs.iter().enumerate() {
        let pin_name = pin.name.trim();
        let pin_type = pin.data_type.trim();
        let prefix = format!("Input {}", index + 1);
        if pin_name.is_empty() {
            errors.push(format!("{prefix} name is required."));
        } else if !input_names.insert(pin_name.to_string()) {
            errors.push(format!("{prefix} name '{pin_name}' is duplicated."));
        }
        if pin_type.is_empty() {
            errors.push(format!("{prefix} type is required."));
        } else if let Some(error) = validate_pin_type_for_node_context(
            None,
            input.is_abstract,
            pin_type,
            &[],
            &catalog_types,
        ) {
            errors.push(format!("{prefix} type: {error}"));
        }
        if pin.mock.is_some() && crate::schema::type_system().is_dynamic_pin_type(pin_type) {
            errors.push(format!("{prefix}: dynamic pins cannot have mock values"));
        }
        if pin.value_class.is_some() && crate::schema::type_system().is_dynamic_pin_type(pin_type) {
            errors.push(format!(
                "{prefix} value class: dynamic pins have fixed valueClass 'immutable' and cannot declare valueClass"
            ));
        }
    }

    let mut output_names = std::collections::HashSet::new();
    for (index, pin) in input.outputs.iter().enumerate() {
        let pin_name = pin.name.trim();
        let pin_type = pin.data_type.trim();
        let prefix = format!("Output {}", index + 1);
        if pin_name.is_empty() {
            errors.push(format!("{prefix} name is required."));
        } else if !output_names.insert(pin_name.to_string()) {
            errors.push(format!("{prefix} name '{pin_name}' is duplicated."));
        }
        if pin_type.is_empty() {
            errors.push(format!("{prefix} type is required."));
        } else if let Some(error) = validate_pin_type_for_node_context(
            None,
            input.is_abstract,
            pin_type,
            &[],
            &catalog_types,
        ) {
            errors.push(format!("{prefix} type: {error}"));
        }
        if pin.mock.is_some() && crate::schema::type_system().is_dynamic_pin_type(pin_type) {
            errors.push(format!("{prefix}: dynamic pins cannot have mock values"));
        }
        if pin.value_class.is_some() && crate::schema::type_system().is_dynamic_pin_type(pin_type) {
            errors.push(format!(
                "{prefix} value class: dynamic pins have fixed valueClass 'immutable' and cannot declare valueClass"
            ));
        }
    }

    if input.mode == GraphNodeMode::Pure && input.outputs.is_empty() {
        errors.push("Pure graph nodes require at least one output.".into());
    }
    if input.error_enabled {
        if input.mode != GraphNodeMode::Control {
            errors.push("Error pins are only available for control graph nodes.".into());
        } else {
            let error_name = input.error_name.trim();
            let error_type = input.error_type.trim();
            if error_name.is_empty() {
                errors.push("Error pin name is required.".into());
            }
            if error_type.is_empty() {
                errors.push("Error pin type is required.".into());
            } else if let Err(message) = normalize_error_pin_type(error_type) {
                errors.push(format!("Error pin type: {message}"));
            }
            if !error_name.is_empty() && output_names.contains(error_name) {
                errors.push(format!(
                    "Error pin name '{error_name}' conflicts with an output pin name."
                ));
            }
        }
    }
    if input.is_abstract {
        for (index, pin) in input.outputs.iter().enumerate() {
            let prefix = format!("Output {}", index + 1);
            if let Some(mock) = &pin.mock {
                if let Err(error) = validate_mock_value(&pin.data_type, mock) {
                    errors.push(format!("{prefix}: {error}"));
                }
            } else if let Err(error) = resolve_abstract_mock(&pin.data_type, None) {
                errors.push(format!("{prefix} needs a mock value: {error}"));
            }
        }
    }
}

pub fn validate_graph_node_input(
    project: &ProjectModel,
    graph_path: &str,
    input: &GraphNodeInput,
) -> Vec<String> {
    let mut errors = Vec::new();
    let exists = project
        .entries
        .iter()
        .any(|entry| entry.kind == FileKind::File && entry.relative_path == graph_path);
    if !exists {
        errors.push(format!("Graph file '{graph_path}' is not in the project."));
    } else if !graph_path.ends_with(".excalidraw") {
        errors.push("Only '.excalidraw' files can be used as graph nodes.".into());
    }
    let directory = parent_directory(graph_path);
    validate_common(project, &directory, input, None, &mut errors);
    errors
}

/// Validate edits to an existing graph node contract, allowing the node to keep
/// its current name.
pub fn validate_graph_node_edit_input(
    project: &ProjectModel,
    definition: &crate::model::NodeDefinition,
    input: &GraphNodeInput,
) -> Vec<String> {
    let Some(graph_path) = definition.graph.as_deref() else {
        return vec!["Graph node has no graph file.".into()];
    };
    let mut errors = Vec::new();
    let exists = project
        .entries
        .iter()
        .any(|entry| entry.kind == FileKind::File && entry.relative_path == graph_path);
    if !exists {
        errors.push(format!("Graph file '{graph_path}' is not in the project."));
    } else if !graph_path.ends_with(".excalidraw") {
        errors.push("Only '.excalidraw' files can be used as graph nodes.".into());
    }
    let directory = parent_directory(graph_path);
    validate_common(
        project,
        &directory,
        input,
        Some(&definition.name),
        &mut errors,
    );
    errors
}

pub fn validate_new_graph_node_input(
    project: &ProjectModel,
    directory: &str,
    graph_file: &str,
    input: &GraphNodeInput,
) -> Vec<String> {
    let mut errors = Vec::new();
    let graph_file = graph_file.trim();
    let graph_validation = validate_new_graph_input(
        project,
        directory,
        &CreateGraphInput {
            name: if input.name.trim().is_empty() {
                "node".into()
            } else {
                input.name.trim().into()
            },
            file_name: graph_file.to_string(),
        },
    );
    for error in graph_validation.errors {
        if error != "Graph name is required." && !errors.contains(&error) {
            errors.push(error);
        }
    }
    validate_common(project, directory, input, None, &mut errors);
    errors
}

fn graph_pin_metadata(pin: &PinInput) -> Value {
    let mut object = Map::new();
    object.insert("name".into(), json!(pin.name));
    object.insert("type".into(), json!(pin.data_type));
    if let Some(mock) = &pin.mock {
        object.insert("mock".into(), mock.clone());
    }
    if let Some(value_class) = pin
        .value_class
        .as_deref()
        .map(str::trim)
        .filter(|class| !class.is_empty())
    {
        object.insert("valueClass".into(), json!(value_class));
    }
    Value::Object(object)
}

fn metadata_for_graph(graph_file: &str, input: &GraphNodeInput) -> Value {
    let (exec_in, exec_out) = input.mode.exec();
    let mut metadata = Map::new();
    metadata.insert("kind".into(), json!("graph"));
    metadata.insert("graph".into(), json!(graph_file));
    metadata.insert("exec".into(), json!({ "in": exec_in, "out": exec_out }));
    metadata.insert(
        "inputs".into(),
        json!(
            normalize_pins(&input.inputs)
                .iter()
                .map(graph_pin_metadata)
                .collect::<Vec<_>>()
        ),
    );
    metadata.insert(
        "outputs".into(),
        json!(
            normalize_pins(&input.outputs)
                .iter()
                .map(graph_pin_metadata)
                .collect::<Vec<_>>()
        ),
    );
    if input.error_enabled && input.mode == GraphNodeMode::Control {
        let error_type =
            normalize_error_pin_type(&input.error_type).unwrap_or_else(|_| "Error".to_string());
        metadata.insert(
            "error".into(),
            json!({
                "name": input.error_name.trim(),
                "type": error_type,
            }),
        );
    }
    if input.is_abstract {
        metadata.insert("abstract".into(), json!(true));
    }
    if !input.comment.trim().is_empty() {
        metadata.insert("comment".into(), json!(input.comment.trim()));
    }
    Value::Object(metadata)
}

fn stub_node(
    id: &str,
    title: &str,
    definition: crate::model::NodeDefinition,
    x: f32,
    y: f32,
    pins: Vec<CanvasPin>,
    variable_name: Option<String>,
) -> CanvasNode {
    let (width, height) = measure_node(&pins);
    CanvasNode {
        id: id.into(),
        title: title.into(),
        kind: CanvasNodeKind::Builtin,
        definition: Some(definition),
        pins,
        x,
        y,
        width,
        height,
        literal_value: None,
        event_name: None,
        signal_id: None,
        event_mode: None,
        variable_name,
    }
}

fn sanitized_variable_name(
    name: &str,
    index: usize,
    used: &mut std::collections::HashSet<String>,
) -> String {
    let mut base: String = name
        .trim()
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    if base.is_empty() {
        base = format!("out_{index}");
    }
    if base.chars().next().is_some_and(|ch| ch.is_ascii_digit()) {
        base = format!("_{base}");
    }
    let mut candidate = base.clone();
    let mut suffix = 2usize;
    while !used.insert(candidate.clone()) {
        candidate = format!("{base}_{suffix}");
        suffix += 1;
    }
    candidate
}

/// Build a runnable abstract graph stub: start -> return with output mocks
/// wired from `.vars` variable nodes.
pub fn generate_abstract_graph_stub(
    graph_path: &str,
    input: &GraphNodeInput,
) -> Result<(String, String), String> {
    let builtins = builtin_nodes();
    let builtin = |name: &str| {
        builtins
            .iter()
            .find(|definition| definition.name == name)
            .cloned()
            .expect("builtin definition")
    };
    let start_def = builtin("start");
    let return_def = builtin("return");
    let var_def = builtin("var");
    let normalized = normalize_pins(&input.outputs);
    let mut used = std::collections::HashSet::new();

    let mut start_pins = vec![CanvasPin {
        id: "start-exec".into(),
        kind: PinKind::Exec,
        side: PinSide::Output,
        label: None,
        data_type: None,
        is_error: false,
        ordinal: 0,
    }];
    for (index, pin) in normalize_pins(&input.inputs).iter().enumerate() {
        start_pins.push(CanvasPin {
            id: format!("start-in-{index}"),
            kind: PinKind::Data,
            side: PinSide::Output,
            label: Some(pin.name.clone()),
            data_type: Some(pin.data_type.clone()),
            is_error: false,
            ordinal: index,
        });
    }
    let mut return_pins = vec![CanvasPin {
        id: "return-exec".into(),
        kind: PinKind::Exec,
        side: PinSide::Input,
        label: None,
        data_type: None,
        is_error: false,
        ordinal: 0,
    }];
    for (index, pin) in normalized.iter().enumerate() {
        return_pins.push(CanvasPin {
            id: format!("return-out-{index}"),
            kind: PinKind::Data,
            side: PinSide::Input,
            label: Some(pin.name.clone()),
            data_type: Some(pin.data_type.clone()),
            is_error: false,
            ordinal: index,
        });
    }

    let start = stub_node("start", "start", start_def, 0.0, 0.0, start_pins, None);
    let ret = stub_node(
        "return",
        "return",
        return_def,
        760.0,
        0.0,
        return_pins,
        None,
    );
    let mut nodes = vec![start, ret];
    let mut wires = vec![CanvasWire {
        id: "wire-exec".into(),
        source_node_id: "start".into(),
        source_pin_id: "start-exec".into(),
        target_node_id: "return".into(),
        target_pin_id: "return-exec".into(),
        kind: PinKind::Exec,
        is_error: false,
        data_type: None,
        waypoints: Vec::new(),
        style: WireStyle::Curved,
    }];
    let mut variables: Vec<GraphVariableDef> = Vec::new();
    for (index, pin) in normalized.iter().enumerate() {
        let canonical = canonical_mock_type(&pin.data_type)?;
        let mock = resolve_abstract_mock(&pin.data_type, pin.mock.as_ref())?;
        let var_name = sanitized_variable_name(&pin.name, index, &mut used);
        let node_id = format!("var-{index}");
        let output_pin_id = format!("var-out-{index}");
        let var_pins = vec![CanvasPin {
            id: output_pin_id.clone(),
            kind: PinKind::Data,
            side: PinSide::Output,
            label: Some(var_name.clone()),
            data_type: Some(canonical.clone()),
            is_error: false,
            ordinal: 0,
        }];
        nodes.push(stub_node(
            &node_id,
            "var",
            var_def.clone(),
            360.0,
            170.0 + index as f32 * 150.0,
            var_pins,
            Some(var_name.clone()),
        ));
        variables.push(GraphVariableDef {
            id: Some(format!("var-stub-{index}")),
            name: var_name,
            data_type: canonical.clone(),
            scope: Some("agnostic".into()),
            language: None,
            declared_type: None,
            kind: Some("value".into()),
            capacity: Some(64),
            on_full: Some("error".into()),
            initial_value: Some(mock),
        });
        wires.push(CanvasWire {
            id: format!("wire-out-{index}"),
            source_node_id: node_id,
            source_pin_id: output_pin_id,
            target_node_id: "return".into(),
            target_pin_id: format!("return-out-{index}"),
            kind: PinKind::Data,
            is_error: false,
            data_type: Some(canonical),
            waypoints: Vec::new(),
            style: WireStyle::Curved,
        });
    }
    let graph = CanvasGraph {
        nodes,
        wires,
        comments: Vec::new(),
    };
    let graph_value = serialize_canvas_graph(&graph);
    let graph_content = format!(
        "{}\n",
        serde_json::to_string_pretty(&graph_value)
            .map_err(|error| format!("cannot serialize abstract graph stub: {error}"))?
    );
    let vars_content = serialize_graph_vars(&variables);
    let _ = graph_path;
    Ok((graph_content, vars_content))
}

pub fn prepare_graph_node(
    project: &ProjectModel,
    graph_path: &str,
    input: &GraphNodeInput,
    existing_catalog_text: Option<&str>,
) -> Result<PreparedGraphNode, String> {
    let errors = validate_graph_node_input(project, graph_path, input);
    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    let node_name = input.name.trim().to_string();
    let directory = graph_node_catalog_directory(graph_path);
    let catalog_path = catalog_path_for_directory(&directory);
    let graph_file = basename(graph_path);
    if graph_file.is_empty() || escapes_root(&graph_file) {
        return Err("Graph path must stay inside the project root.".into());
    }
    let metadata = metadata_for_graph(&graph_file, input);
    let catalog_content = update_catalog_json(existing_catalog_text, &node_name, &metadata)?;
    Ok(PreparedGraphNode {
        node_name,
        directory,
        graph_path: graph_path.to_string(),
        catalog_path,
        metadata,
        catalog_content,
    })
}

pub fn prepare_new_graph_node(
    project: &ProjectModel,
    directory: &str,
    graph_file: &str,
    input: &GraphNodeInput,
    existing_catalog_text: Option<&str>,
) -> Result<PreparedNewGraphNode, String> {
    let errors = validate_new_graph_node_input(project, directory, graph_file, input);
    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    let graph_file = graph_file.trim();
    let prepared_graph = prepare_new_graph(
        project,
        directory,
        &CreateGraphInput {
            name: if input.name.trim().is_empty() {
                "node".into()
            } else {
                input.name.trim().into()
            },
            file_name: graph_file.to_string(),
        },
    )?;
    let node_name = input.name.trim().to_string();
    let mut normalized_input = input.clone();
    if normalized_input.is_abstract {
        for pin in &mut normalized_input.outputs {
            if pin.mock.is_none() {
                pin.mock = Some(resolve_abstract_mock(&pin.data_type, None)?);
            }
        }
    }
    let metadata = metadata_for_graph(graph_file, &normalized_input);
    let catalog_path = catalog_path_for_directory(directory);
    let catalog_content = update_catalog_json(existing_catalog_text, &node_name, &metadata)?;
    let (graph_content, vars_path, vars_content) = if normalized_input.is_abstract {
        let (graph_content, vars_content) =
            generate_abstract_graph_stub(&prepared_graph.created.relative_path, &normalized_input)?;
        let vars_path = format!(
            "{}.vars",
            prepared_graph
                .created
                .relative_path
                .strip_suffix(".excalidraw")
                .unwrap_or(&prepared_graph.created.relative_path)
        );
        (graph_content, Some(vars_path), Some(vars_content))
    } else {
        (prepared_graph.content, None, None)
    };
    Ok(PreparedNewGraphNode {
        node_name,
        directory: directory.to_string(),
        graph_path: prepared_graph.created.relative_path,
        graph_content,
        vars_path,
        vars_content,
        catalog_path,
        metadata,
        catalog_content,
    })
}

pub fn remove_graph_node_from_catalog_text(
    existing_catalog_text: &str,
    node_name: &str,
) -> Result<String, String> {
    let parsed: Value = serde_json::from_str(existing_catalog_text)
        .map_err(|error| format!("Existing .saber is not valid JSON: {error}"))?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::{CanvasGraph, CanvasNode, CanvasNodeKind, CanvasPin};
    use crate::model::{FileEntry, FileKind, NodeDefinition};

    fn project() -> ProjectModel {
        ProjectModel {
            root: "/project".into(),
            entries: vec![
                FileEntry {
                    relative_path: "graphs".into(),
                    name: "graphs".into(),
                    kind: FileKind::Dir,
                },
                FileEntry {
                    relative_path: "graphs/flow.excalidraw".into(),
                    name: "flow.excalidraw".into(),
                    kind: FileKind::File,
                },
            ],
            ..ProjectModel::default()
        }
    }

    fn input(name: &str) -> GraphNodeInput {
        GraphNodeInput {
            name: name.into(),
            mode: GraphNodeMode::Control,
            inputs: vec![PinInput {
                name: "x".into(),
                data_type: "int".into(),
                mock: None,
                value_class: None,
                emits_on: None,
            }],
            outputs: vec![PinInput {
                name: "result".into(),
                data_type: "int".into(),
                mock: None,
                value_class: None,
                emits_on: None,
            }],
            error_enabled: false,
            error_name: "error".into(),
            error_type: "Error".into(),
            is_abstract: false,
            comment: String::new(),
        }
    }

    #[test]
    fn extracts_interface_from_start_and_return_pins() {
        let graph = CanvasGraph {
            nodes: vec![
                CanvasNode {
                    id: "start".into(),
                    title: "start".into(),
                    kind: CanvasNodeKind::Builtin,
                    definition: None,
                    pins: vec![CanvasPin {
                        id: "p1".into(),
                        kind: crate::canvas::PinKind::Data,
                        side: crate::canvas::PinSide::Output,
                        label: Some("x".into()),
                        data_type: Some("int".into()),
                        is_error: false,
                        ordinal: 0,
                    }],
                    x: 0.0,
                    y: 0.0,
                    width: 100.0,
                    height: 80.0,
                    literal_value: None,
                    event_name: None,
                    signal_id: None,
                    event_mode: None,
                    variable_name: None,
                },
                CanvasNode {
                    id: "return".into(),
                    title: "return".into(),
                    kind: CanvasNodeKind::Builtin,
                    definition: None,
                    pins: vec![CanvasPin {
                        id: "p2".into(),
                        kind: crate::canvas::PinKind::Data,
                        side: crate::canvas::PinSide::Input,
                        label: Some("result".into()),
                        data_type: Some("int".into()),
                        is_error: false,
                        ordinal: 0,
                    }],
                    x: 0.0,
                    y: 0.0,
                    width: 100.0,
                    height: 80.0,
                    literal_value: None,
                    event_name: None,
                    signal_id: None,
                    event_mode: None,
                    variable_name: None,
                },
            ],
            wires: vec![],
            comments: vec![],
        };
        let interface = extract_graph_node_interface(&graph);
        assert_eq!(
            interface.inputs,
            vec![PinInput {
                name: "x".into(),
                data_type: "int".into(),
                mock: None,
                value_class: None,
                emits_on: None,
            }]
        );
        assert_eq!(
            interface.outputs,
            vec![PinInput {
                name: "result".into(),
                data_type: "int".into(),
                mock: None,
                value_class: None,
                emits_on: None,
            }]
        );
        assert!(interface.warnings.is_empty());
    }

    #[test]
    fn validates_and_prepares_existing_and_new_graph_nodes() {
        let project = project();
        assert!(
            validate_graph_node_input(&project, "graphs/flow.excalidraw", &input("flow"))
                .is_empty()
        );
        let prepared =
            prepare_graph_node(&project, "graphs/flow.excalidraw", &input("flow"), None).unwrap();
        assert_eq!(prepared.catalog_path, "graphs/.saber");
        assert!(prepared.catalog_content.contains("\"kind\": \"graph\""));
        assert!(
            prepared
                .catalog_content
                .contains("\"graph\": \"flow.excalidraw\"")
        );

        let mut pure = input("flow_pure");
        pure.mode = GraphNodeMode::Pure;
        pure.outputs.clear();
        assert!(
            validate_graph_node_input(&project, "graphs/flow.excalidraw", &pure)
                .join(" ")
                .contains("at least one output")
        );

        let mut broken = input("flow");
        broken.inputs.push(PinInput {
            name: "x".into(),
            data_type: "int".into(),
            mock: None,
            value_class: None,
            emits_on: None,
        });
        broken.error_enabled = true;
        broken.error_name = "result".into();
        let errors =
            validate_graph_node_input(&project, "graphs/flow.excalidraw", &broken).join(" ");
        assert!(errors.contains("duplicated"));
        assert!(errors.contains("conflicts"));

        let new_node = prepare_new_graph_node(
            &project,
            "graphs",
            "new_flow.excalidraw",
            &input("new_flow"),
            None,
        )
        .unwrap();
        assert_eq!(new_node.graph_path, "graphs/new_flow.excalidraw");
        assert!(new_node.graph_content.contains("excalidraw"));
        assert!(new_node.catalog_content.contains("new_flow"));

        let existing = prepared.catalog_content;
        let removed = remove_graph_node_from_catalog_text(&existing, "flow").unwrap();
        let parsed: Value = serde_json::from_str(&removed).unwrap();
        assert!(parsed["nodes"].get("flow").is_none());
    }

    #[test]
    fn finds_graph_node_definition_for_path() {
        let mut project = project();
        project.nodes.push(NodeDefinition {
            name: "flow".into(),
            display_name: None,
            function: None,
            kind: NodeKind::Graph,
            abstract_node: false,
            comment: None,
            language: None,
            language_version: None,
            script: None,
            files: vec![],
            graph: Some("graphs/flow.excalidraw".into()),
            exec: crate::model::ExecSpec {
                exec_in: 1,
                exec_out: 1,
            },
            inputs: vec![],
            outputs: vec![],
            error: None,
            intrinsic: None,
            type_params: Vec::new(),
            effects: Vec::new(),
            exec_in_names: Vec::new(),
            exec_out_names: Vec::new(),
            type_constraints: std::collections::BTreeMap::new(),
            types: Vec::new(),
            catalog_path: Some("graphs/.saber".into()),
            fragment_path: None,
            directory: "graphs".into(),
            issues: vec![],
        });
        assert_eq!(
            graph_node_for_path(&project, "graphs/flow.excalidraw").map(|n| n.name.as_str()),
            Some("flow")
        );
    }

    #[test]
    fn normalizes_graph_error_pin_type_to_error() {
        let project = project();
        let mut legacy = input("flow");
        legacy.error_enabled = true;
        legacy.error_type = "string".into();
        assert!(validate_graph_node_input(&project, "graphs/flow.excalidraw", &legacy).is_empty());
        let prepared =
            prepare_graph_node(&project, "graphs/flow.excalidraw", &legacy, None).unwrap();
        assert_eq!(prepared.metadata["error"]["type"], "Error");

        let mut invalid = legacy.clone();
        invalid.error_type = "bool".into();
        let errors =
            validate_graph_node_input(&project, "graphs/flow.excalidraw", &invalid).join("\n");
        assert!(errors.contains("Error pin type"), "{errors}");
    }
}
