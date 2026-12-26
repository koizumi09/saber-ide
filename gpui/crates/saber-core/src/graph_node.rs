//! Graph-node catalog entries: validation, interface extraction, creation,
//! registration, and removal, ported from `src/lib/graphNode.ts`.

use crate::canvas::CanvasGraph;
use crate::catalog::{basename, escapes_root, normalize_relative_path, parent_directory};
use crate::graph_file::{CreateGraphInput, prepare_new_graph, validate_new_graph_input};
use crate::model::{FileKind, NodeKind, ProjectModel};
use crate::scaffold::{PinInput, catalog_path_for_directory, update_catalog_json};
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
    pub catalog_path: String,
    pub metadata: Value,
    pub catalog_content: String,
}

fn normalize_pins(pins: &[PinInput]) -> Vec<PinInput> {
    pins.iter()
        .map(|pin| PinInput {
            name: pin.name.trim().to_string(),
            data_type: pin.data_type.trim().to_string(),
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
    } else if project.nodes.iter().any(|node| node.name == name) {
        errors.push(format!(
            "A node named '{name}' already exists in the project."
        ));
    }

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
            }
            if !error_name.is_empty() && output_names.contains(error_name) {
                errors.push(format!(
                    "Error pin name '{error_name}' conflicts with an output pin name."
                ));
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
    validate_common(project, &directory, input, &mut errors);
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
    validate_common(project, directory, input, &mut errors);
    errors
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
                .map(|pin| json!({"name": pin.name, "type": pin.data_type}))
                .collect::<Vec<_>>()
        ),
    );
    metadata.insert(
        "outputs".into(),
        json!(
            normalize_pins(&input.outputs)
                .iter()
                .map(|pin| json!({"name": pin.name, "type": pin.data_type}))
                .collect::<Vec<_>>()
        ),
    );
    if input.error_enabled && input.mode == GraphNodeMode::Control {
        metadata.insert(
            "error".into(),
            json!({
                "name": input.error_name.trim(),
                "type": input.error_type.trim(),
            }),
        );
    }
    Value::Object(metadata)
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
    let metadata = metadata_for_graph(graph_file, input);
    let catalog_path = catalog_path_for_directory(directory);
    let catalog_content = update_catalog_json(existing_catalog_text, &node_name, &metadata)?;
    Ok(PreparedNewGraphNode {
        node_name,
        directory: directory.to_string(),
        graph_path: prepared_graph.created.relative_path,
        graph_content: prepared_graph.content,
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
            }],
            outputs: vec![PinInput {
                name: "result".into(),
                data_type: "int".into(),
            }],
            error_enabled: false,
            error_name: "error".into(),
            error_type: "string".into(),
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
                    expose_reference: None,
                    callable_frozen: None,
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
                    expose_reference: None,
                    callable_frozen: None,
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
                data_type: "int".into()
            }]
        );
        assert_eq!(
            interface.outputs,
            vec![PinInput {
                name: "result".into(),
                data_type: "int".into()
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
            kind: NodeKind::Graph,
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
}
